//! Two explicit roles on one existing native template instance.
use crate::{
    Cancellation, Review, ReviewedPackage, Status, carrier,
    glow::ReceiptComparison,
    invocation::{Scope, Signals},
};
use craft_ext_core::id::ExtensionId;
use serde::{Deserialize, Serialize};
use std::sync::{
    Arc, Weak,
    atomic::{AtomicBool, Ordering},
};

pub const SCHEMA_ID: &str = "craft.card.1";
pub const MAX_BYTES: usize = 8192;
pub const MAX_TEXT_BYTES: u16 = 512;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Card {
    pub schema: String,
    pub id: String,
    pub version: [u32; 3],
    pub title: String,
    pub headline: TextSlot,
    pub badge: BadgeSlot,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TextSlot {
    pub id: String,
    pub label: String,
    pub max_bytes: u16,
    pub default: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BadgeSlot {
    pub id: String,
    pub label: String,
    pub default: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Values {
    pub headline: String,
    pub badge: bool,
}

fn safe_text(s: &str, max: usize) -> bool {
    s.len() <= max && !s.trim().is_empty() && !s.chars().any(|c| c.is_control() || matches!(c,'\u{2028}'..='\u{202e}'|'\u{2066}'..='\u{2069}'))
}

pub(crate) fn validate_identity(id: &str, title: &str) -> Result<(), String> {
    if ExtensionId::new(id).map_err(|e| e.to_string())?.in_first_party_namespace() {
        return Err("Use a package ID outside the reserved Craft namespaces.".into());
    }
    if !safe_text(title, 96) {
        return Err("Choose a visible, single-line title up to 96 bytes.".into());
    }
    Ok(())
}

impl Card {
    pub fn guest() -> Self {
        Self {
            schema: SCHEMA_ID.into(),
            id: "studio.example.guest-card".into(),
            version: [1, 0, 0],
            title: "Guest Card".into(),
            headline: TextSlot { id: "guest".into(), label: "Guest name".into(), max_bytes: 160, default: "Ada Reyes".into() },
            badge: BadgeSlot { id: "badge".into(), label: "Show badge".into(), default: true },
        }
    }

    pub fn read(bytes: &[u8]) -> Result<Self, String> {
        if bytes.len() > MAX_BYTES {
            return Err("A card source can contain at most 8192 bytes.".into());
        }
        let card: Self = serde_json::from_slice(bytes).map_err(|e| format!("Invalid card. {e}"))?;
        card.validate()?;
        Ok(card)
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.schema != SCHEMA_ID {
            return Err("This editor supports craft.card.1.".into());
        }
        validate_identity(&self.id, &self.title)?;
        for id in [&self.headline.id, &self.badge.id] {
            if id.len() > 32
                || !id.as_bytes().first().is_some_and(u8::is_ascii_lowercase)
                || !id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'-' | b'_'))
            {
                return Err("Slot IDs need 1–32 lowercase letters, digits, underscores or dashes, starting with a letter.".into());
            }
        }
        if self.headline.id == self.badge.id {
            return Err("The two card slots need different IDs.".into());
        }
        if [&self.headline.label, &self.badge.label].iter().any(|v| !safe_text(v, 96)) {
            return Err("Use a visible single-line title and labels up to 96 bytes each.".into());
        }
        if !(1..=MAX_TEXT_BYTES).contains(&self.headline.max_bytes) {
            return Err("Set the headline limit between 1 and 512 UTF-8 bytes.".into());
        }
        self.validate_values(&self.defaults())
    }

    pub fn defaults(&self) -> Values {
        Values { headline: self.headline.default.clone(), badge: self.badge.default }
    }

    pub fn validate_values(&self, values: &Values) -> Result<(), String> {
        if !safe_text(&values.headline, usize::from(self.headline.max_bytes.min(MAX_TEXT_BYTES))) {
            return Err(format!("Enter visible single-line text up to {} UTF-8 bytes.", self.headline.max_bytes));
        }
        Ok(())
    }

    pub fn pack(&self) -> Result<Vec<u8>, String> {
        self.validate()?;
        let data = serde_json::to_vec(self).map_err(|e| e.to_string())?;
        Ok(carrier::wrap(&data))
    }
}

#[derive(Debug, Clone)]
pub struct CardOffer {
    pub status: Status,
    pub card: Card,
    import: Weak<Signals>,
}

#[derive(Debug)]
pub struct CardGrant<T> {
    scope: Scope<T>,
    card: Card,
    latest: std::sync::Mutex<Option<Latest>>,
}

#[derive(Debug)]
enum Latest {
    Synchronous(Values),
    Request(Weak<AtomicBool>),
}

impl Latest {
    fn retire(slot: &mut Option<Self>) {
        if let Some(Self::Request(previous)) = slot.take()
            && let Some(stop) = previous.upgrade()
        {
            stop.store(true, Ordering::Release);
        }
    }
}

/// Retain this opaque request with its rendered result. Only the originating grant can accept it.
#[derive(Debug)]
pub struct CardRequest {
    values: Values,
    stop: Arc<AtomicBool>,
    cancellation: Cancellation,
}

impl CardRequest {
    pub fn values(&self) -> &Values {
        &self.values
    }
    pub fn is_cancelled(&self) -> bool {
        self.cancellation.is_cancelled()
    }
}

impl CardOffer {
    /// Reimporting identical bytes still requires a fresh offer and consent.
    pub fn is_current(&self, review: &Review) -> bool {
        review.0.as_ref().is_some_and(|i| self.import.ptr_eq(&Arc::downgrade(&i.identity)))
    }
}

impl Review {
    pub fn card_offer(&self) -> Result<CardOffer, String> {
        let import = self.0.as_ref().ok_or("Import a card first.")?;
        let ReviewedPackage::Card { card, .. } = &import.package else {
            return Err("Choose a template card package with text and badge slots.".into());
        };
        Ok(CardOffer { card: card.as_ref().clone(), status: import.status(), import: Arc::downgrade(&import.identity) })
    }

    /// Call only on a native consent gesture for the two displayed destinations.
    pub fn enable_card<T: PartialEq>(&self, offer: &CardOffer, target: T) -> Result<CardGrant<T>, String> {
        self.authorize(|| {
            let current = self.card_offer()?;
            if !current.import.ptr_eq(&offer.import) || current.card != offer.card || current.status != offer.status {
                return Err("The card changed. Review the current file and bindings again.".into());
            }
            if matches!(current.status.comparison, Some(ReceiptComparison::Invalid | ReceiptComparison::Mismatch)) {
                return Err("Receipt did not match. Review the file again.".into());
            }
            self.verify_source()?;
            Ok(CardGrant { scope: Scope::new(self, current.import, target), card: current.card, latest: Default::default() })
        })
    }
}

impl<T: PartialEq> CardGrant<T> {
    pub fn check(&self, review: &Review, current: &T) -> Result<(), String> {
        self.scope.check(review, current)
    }
    pub fn cancel(&self) {
        self.scope.cancellation.cancel()
    }
    pub fn cancellation(&self) -> Cancellation {
        self.scope.cancellation.clone()
    }

    /// Retire the previous preview before resolving a new native target, even if resolution fails.
    pub fn invalidate_preview(&self) {
        Latest::retire(&mut self.latest.lock().unwrap_or_else(|e| e.into_inner()));
    }

    pub fn begin_preview(&self, review: &Review, current: &T, values: &Values) -> Result<CardRequest, String> {
        let mut latest = self.latest.lock().map_err(|_| "Card review interrupted. Enable again.")?;
        Latest::retire(&mut latest);
        self.check(review, current)?;
        self.card.validate_values(values)?;
        let stop = Arc::new(AtomicBool::new(false));
        let cancellation = self.scope.cancellation.for_request(stop.clone())?;
        *latest = Some(Latest::Request(Arc::downgrade(&stop)));
        Ok(CardRequest { values: values.clone(), stop, cancellation })
    }

    pub fn finish_request(self, review: &Review, current: &T, request: &CardRequest) -> Result<(), String> {
        if !matches!(self.latest.lock().map_err(|_| "Card review interrupted.")?.as_ref(),
            Some(Latest::Request(latest)) if latest.ptr_eq(&Arc::downgrade(&request.stop)))
        {
            return Err("Preview the current card again.".into());
        }
        self.scope.finish_request(review, current, Some(&request.stop))
    }

    /// Value-only compatibility path for synchronous hosts. Use begin_preview for queued work.
    pub fn propose(&self, review: &Review, current: &T, values: &Values) -> Result<Values, String> {
        self.check(review, current)?;
        let mut latest = self.latest.lock().map_err(|_| "Card review interrupted. Enable again.")?;
        Latest::retire(&mut latest);
        self.card.validate_values(values)?;
        *latest = Some(Latest::Synchronous(values.clone()));
        Ok(values.clone())
    }

    /// Consume the grant only for the values used to construct the current private preview.
    pub fn finish_preview(self, review: &Review, current: &T, previewed: &Values) -> Result<(), String> {
        if !matches!(self.latest.lock().map_err(|_| "Card review interrupted.")?.as_ref(), Some(Latest::Synchronous(v)) if v == previewed) {
            return Err("The card preview changed. Preview the current values before applying.".into());
        }
        self.scope.finish(review, current)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn published_card_examples_bind_two_roles_without_enabling_a_recipe() {
        macro_rules! example {
            ($name:literal) => {{
                let source = include_bytes!(concat!("../../../examples/cards/", $name, ".json"));
                let packed = include_bytes!(concat!("../../../examples/cards/", $name, ".craftplugin"));
                let mut review = Review::default();
                let card = Card::read(source).unwrap();
                assert_eq!(card.pack().unwrap().as_slice(), packed);
                let status = review.import(packed).unwrap();
                assert!(!status.enabled);
                assert_eq!(review.card_offer().unwrap().card, card);
                assert!(review.operation().is_none());
                assert!(review.offer_for(crate::Adapter::EffectLayerV17).is_err());
                card
            }};
        }
        assert_eq!(example!("GuestCard"), Card::guest());
        assert_ne!(example!("SpeakerBadge").headline.id, example!("LeagueScore").headline.id);
    }

    #[test]
    fn stale_identical_and_modified_offers_cannot_enable() {
        let mut r = Review::default();
        let b = Card::guest().pack().unwrap();
        r.import(&b).unwrap();
        let previous = r.card_offer().unwrap();
        r.import(&b).unwrap();
        assert!(r.enable_card(&previous, 1).is_err());
        let mut forged = r.card_offer().unwrap();
        forged.card.badge.default = false;
        assert!(r.enable_card(&forged, 1).is_err());
        let _ = r.compare("wrong").unwrap();
        assert!(r.enable_card(&r.card_offer().unwrap(), 1).is_err());
    }

    #[test]
    fn stale_target_and_failed_replacement_cancel_native_requests() {
        let mut r = Review::default();
        for replace in [false, true] {
            r.import(&Card::guest().pack().unwrap()).unwrap();
            let grant = r.enable_card(&r.card_offer().unwrap(), 1).unwrap();
            let stop = Arc::new(AtomicBool::new(false));
            let request = grant.cancellation().for_request(stop.clone()).unwrap();
            if replace {
                assert!(r.import(&[0]).is_err());
            } else {
                assert!(grant.check(&r, &2).is_err());
            }
            assert!(request.is_cancelled());
            assert!(stop.load(Ordering::Acquire));
            assert!(grant.check(&r, &1).is_err());
        }
    }

    #[test]
    fn identical_requests_require_the_latest_result_from_the_same_grant() {
        let mut review = Review::default();
        review.import(&Card::guest().pack().unwrap()).unwrap();
        let offer = review.card_offer().unwrap();
        let values = offer.card.defaults();
        let enable = || review.enable_card(&offer, ()).unwrap();
        let grant = enable();
        let first = grant.begin_preview(&review, &(), &values).unwrap();
        let latest = grant.begin_preview(&review, &(), &values).unwrap();
        assert!(first.is_cancelled());
        assert!(enable().finish_request(&review, &(), &latest).is_err());
        assert!(!latest.is_cancelled());
        grant.finish_request(&review, &(), &latest).unwrap();

        let grant = enable();
        let previous = grant.begin_preview(&review, &(), &values).unwrap();
        assert!(grant.begin_preview(&review, &(), &Values { headline: String::new(), badge: false }).is_err());
        assert!(previous.is_cancelled());
        assert!(grant.finish_request(&review, &(), &previous).is_err());

        let grant = enable();
        let queued = grant.begin_preview(&review, &(), &values).unwrap();
        assert!(grant.finish_preview(&review, &(), queued.values()).is_err());
    }

    #[test]
    fn failed_or_superseded_preview_cannot_be_adopted() {
        let mut r = Review::default();
        r.import(&Card::guest().pack().unwrap()).unwrap();
        let offer = r.card_offer().unwrap();
        let original = offer.card.defaults();
        for headline in ["", "new", "line\nbreak"] {
            let grant = r.enable_card(&offer, 1).unwrap();
            let request = grant.cancellation();
            grant.propose(&r, &1, &original).unwrap();
            let changed = Values { headline: headline.into(), badge: false };
            assert_eq!(grant.propose(&r, &1, &changed).is_ok(), headline == "new");
            assert!(grant.finish_preview(&r, &1, &original).is_err());
            assert!(request.is_cancelled());
        }
    }

    #[test]
    fn slot_identity_limits_and_utf8_are_checked_independently_of_labels() {
        let mut c = Card::guest();
        c.headline.label = c.badge.label.clone();
        c.headline.max_bytes = 4;
        c.headline.default = "山a".into();
        assert!(c.pack().is_ok());
        c.headline.default.push('x');
        assert!(c.pack().is_err());
        c.headline.default.pop();
        c.headline.id = c.badge.id.clone();
        assert!(c.pack().is_err());
        assert!(Card::read(&[0xff]).is_err());
        assert!(Card::read(&vec![b' '; MAX_BYTES + 1]).is_err());
    }
}
