use crate::Review;

impl Review {
    /// Read once for the entire process. A dialog cannot override a recovery launch.
    pub fn safe_start() -> bool {
        static SAFE: std::sync::LazyLock<bool> =
            std::sync::LazyLock::new(|| std::env::var_os("CRAFT_PLUGIN_SAFE_MODE").is_some_and(|value| value == "1"));
        *SAFE
    }

    pub fn is_inspection_only(&self) -> bool {
        self.1 || Self::safe_start()
    }

    /// Hosts can also opt a particular review into inspection-only mode.
    /// Crossing either boundary discards the old import and its grants.
    pub fn set_inspection_only(&mut self, enabled: bool) {
        if self.1 != enabled {
            self.clear();
            self.1 = enabled;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Adapter, library::Host};

    #[test]
    fn inspection_accepts_descriptions_but_never_resolves_a_target() {
        let mut review = Review::default();
        review.set_inspection_only(true);
        review.import(include_bytes!("../../../examples/recipes/Aureole.craftplugin")).unwrap();
        let offer = review.offer_for(Adapter::EffectLayerV17).unwrap();
        assert!(review.enable_with(&offer, || -> Result<(), String> { panic!("target read") }).is_err());
        review.import(include_bytes!("../../../examples/cards/GuestCard.craftplugin")).unwrap();
        let card = review.card_offer().unwrap();
        assert!(review.enable_card(&card, ()).is_err());
        review.import(include_bytes!("../../../examples/tools/VoiceLift.craftplugin")).unwrap();
        let audio = review.tool_offer(Host::FilmCraft).unwrap();
        assert!(review.enable_tool(&audio, ()).is_err());
        assert!(!review.descriptor().unwrap().status.enabled);
    }

    #[test]
    fn returning_to_normal_requires_a_new_review() {
        let bytes = include_bytes!("../../../examples/tools/MintIslands.craftplugin");
        let mut review = Review::default();
        review.import(bytes).unwrap();
        let offer = review.tool_offer(Host::PhotoCraft).unwrap();
        let grant = review.enable_tool(&offer, ()).unwrap();
        let pending = grant.cancellation();
        review.set_inspection_only(true);
        assert!(pending.is_cancelled());
        review.import(bytes).unwrap();
        let off = review.tool_offer(Host::PhotoCraft).unwrap();
        review.set_inspection_only(false);
        assert!(!review.has_package());
        review.import(bytes).unwrap();
        assert!(review.enable_tool(&off, ()).is_err());
        assert!(review.enable_tool(&offer, ()).is_err());
        assert!(review.enable_tool(&review.tool_offer(Host::PhotoCraft).unwrap(), ()).is_ok());
    }
}
