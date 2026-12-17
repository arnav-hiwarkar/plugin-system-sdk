//! Optional host diagnostics. No callbacks, clocks, paths, package data or grant handles.
use crate::Review;
use serde::Serialize;
use std::{
    collections::VecDeque,
    sync::{Arc, Mutex, Weak},
};

const LIMIT: usize = 64;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Imported,
    ImportRefused,
    Retired,
    ReceiptChanged,
    ConsentRefused,
    Granted,
    Cancelled,
    Consumed,
}

/// Sequence numbers are local to one observer. A terminal event refers to its Granted sequence.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Event {
    pub sequence: u64,
    pub kind: Kind,
    pub grant: Option<u64>,
}

#[derive(Default, Debug)]
struct History {
    sequence: u64,
    rows: VecDeque<Event>,
}

/// Read-only view. Dropping the last observer discards the buffer and disables collection.
#[derive(Clone, Debug)]
pub struct Events(Arc<Mutex<History>>);

impl Events {
    /// Oldest first. A gap since the previous snapshot indicates eviction.
    pub fn snapshot(&self) -> Vec<Event> {
        self.0.lock().unwrap_or_else(|err| err.into_inner()).rows.iter().copied().collect()
    }
}

#[derive(Default, Clone, Debug)]
pub(crate) struct Publisher(Weak<Mutex<History>>);

impl Publisher {
    fn emit(&self, kind: Kind, grant: Option<u64>) -> Option<u64> {
        let history = self.0.upgrade()?;
        let mut history = history.lock().unwrap_or_else(|err| err.into_inner());
        let sequence = history.sequence.checked_add(1)?;
        history.sequence = sequence;
        if history.rows.len() == LIMIT {
            history.rows.pop_front();
        }
        history.rows.push_back(Event { sequence, kind, grant });
        Some(sequence)
    }

    pub fn record(&self, kind: Kind) {
        self.emit(kind, None);
    }

    pub fn granted(&self) -> Option<GrantEvent> {
        let number = self.emit(Kind::Granted, None)?;
        Some(GrantEvent { log: self.clone(), number })
    }
}

#[derive(Debug)]
pub(crate) struct GrantEvent {
    log: Publisher,
    number: u64,
}

impl GrantEvent {
    pub fn end(&self, kind: Kind) {
        self.log.emit(kind, Some(self.number));
    }
}

impl Review {
    /// Subscribe before import. Observing an existing review never replays prior activity.
    pub fn observe(&mut self) -> Events {
        if let Some(active) = self.2.0.upgrade() {
            return Events(active);
        }
        let events = Events(Arc::default());
        self.2 = Publisher(Arc::downgrade(&events.0));
        events
    }

    pub(crate) fn authorize<T>(&self, action: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
        action().inspect_err(|_| self.2.record(Kind::ConsentRefused))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Adapter, library::Host};
    const AUDIO: &[u8] = include_bytes!("../../../examples/tools/VoiceLift.craftplugin");
    const CARD: &[u8] = include_bytes!("../../../examples/cards/GuestCard.craftplugin");
    const GLOW: &[u8] = include_bytes!("../../../examples/recipes/Aureole.craftplugin");

    #[test]
    fn scoped_events_distinguish_consumption_from_cancellation() {
        let mut review = Review::default();
        let events = review.observe();
        review.import(AUDIO).unwrap();
        let offer = review.tool_offer(Host::FilmCraft).unwrap();
        let discarded = review.enable_tool(&offer, "private").unwrap();
        let grant = review.enable_tool(&offer, "private").unwrap();
        let ticket = grant.begin(&review, &"private").unwrap();
        discarded.cancel();
        drop(discarded);
        grant.finish(&review, &"private", &ticket).unwrap();
        review.clear();
        assert!(review.enable_tool(&offer, "private").is_err());
        assert!(review.import(&[]).is_err());
        let rows = events.snapshot();
        use Kind::*;
        assert_eq!(
            rows.iter().map(|e| e.kind).collect::<Vec<_>>(),
            [Imported, Granted, Granted, Cancelled, Consumed, Retired, ConsentRefused, ImportRefused]
        );
        assert_eq!(rows[3].grant, Some(rows[1].sequence));
        assert_eq!(rows[4].grant, Some(rows[2].sequence));
        let text = serde_json::to_string(&rows).unwrap();
        assert!(!text.contains("private") && !text.contains(&offer.status.digest));
    }

    #[test]
    fn replacing_an_import_revokes_workers_even_during_signal_registration() {
        let mut review = Review::default();
        let events = review.observe();
        review.import(CARD).unwrap();
        let card = review.enable_card(&review.card_offer().unwrap(), ()).unwrap();
        let linked = card.cancellation();
        let hold = review.0.as_ref().unwrap().identity.clone();
        review.import(GLOW).unwrap();
        assert!(linked.is_cancelled());
        drop(hold);
        drop(card);
        let offer = review.offer_for(Adapter::EffectLayerV17).unwrap();
        let grant = review.enable(&offer, ()).unwrap();
        review.compare("invalid").unwrap();
        assert!(grant.finish(&review, &()).is_err());
        assert!(review.enable(&offer, ()).is_err());
        let rows = events.snapshot();
        assert_eq!(rows.iter().filter(|e| e.kind == Kind::Cancelled).count(), 2);
        assert!(rows.iter().any(|e| e.kind == Kind::ReceiptChanged));
        assert_eq!(rows.last().unwrap().kind, Kind::ConsentRefused);
    }

    #[test]
    fn observing_shutdown_never_keeps_a_grant_alive() {
        let mut review = Review::default();
        let events = review.observe();
        review.import(CARD).unwrap();
        let grant = review.enable_card(&review.card_offer().unwrap(), ()).unwrap();
        drop(review);
        assert!(grant.cancellation().is_cancelled());
        assert_eq!(events.snapshot().last().unwrap().kind, Kind::Retired);
        drop(grant);
        assert_eq!(events.snapshot().last().unwrap().kind, Kind::Cancelled);
    }

    #[test]
    fn eviction_and_reattachment_never_resurrect_a_prior_buffer() {
        let mut review = Review::default();
        let events = review.observe();
        for _ in 0..=LIMIT {
            assert!(review.import(&[]).is_err());
        }
        let rows = events.snapshot();
        assert_eq!(rows.len(), LIMIT);
        assert_eq!(rows[0].sequence, 2);
        assert_eq!(review.observe().snapshot(), rows);
        drop(events);
        assert!(review.observe().snapshot().is_empty());
    }
}
