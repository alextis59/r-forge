//! Prohibitions are checked against the card in its source zone before moving it.
use super::{Card, Game};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EntryRestriction {
    Creatures,
    NonlandPermanents,
}

#[derive(Clone, Copy, Default)]
pub(super) struct EntryRestrictions {
    creatures: bool,
    nonland_permanents: bool,
}

impl EntryRestrictions {
    pub(super) fn allows(self, card: &Card) -> bool {
        !(self.creatures && card.has_type("Creature")
            || self.nonland_permanents && !card.is_land() && card.is_permanent_card())
    }

    pub(super) fn prevents_manifest(self) -> bool {
        self.creatures || self.nonland_permanents
    }
}

impl Game<'_> {
    pub(super) fn graveyard_and_library_entries(&self) -> EntryRestrictions {
        let mut restrictions = EntryRestrictions::default();
        for rule in self
            .players
            .iter()
            .flat_map(|p| &p.battlefield)
            .filter_map(|body| body.card.entry_restriction)
        {
            match rule {
                EntryRestriction::Creatures => restrictions.creatures = true,
                EntryRestriction::NonlandPermanents => restrictions.nonland_permanents = true,
            }
            if restrictions.creatures && restrictions.nonland_permanents {
                break;
            }
        }
        restrictions
    }
}
