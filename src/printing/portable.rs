//! A printing exchanged between installations carries identity and reattaches local rules by name.
use super::Paper;
use crate::{catalog::Catalog, deck::Printed, duel::parse_card, game::Card};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PortablePrinting {
    pub name: String,
    pub edition: String,
    pub rarity: char,
    pub art: usize,
    pub collector: String,
    pub foil: bool,
}
impl From<Paper<'_>> for PortablePrinting {
    fn from(p: Paper<'_>) -> Self {
        Self {
            name: p.print.name.clone(),
            edition: p.edition.code.clone(),
            rarity: p.print.rarity,
            art: p.print.art,
            collector: p.print.collector.clone(),
            foil: p.foil,
        }
    }
}
impl PortablePrinting {
    pub fn rules<'a>(&self, db: &'a Catalog) -> Result<Printed<'a>, String> {
        Printed::read(
            db.get(&self.name)
                .ok_or_else(|| format!("missing rules for {}", self.name))?,
        )
    }
    pub fn compile<'a>(&'a self, db: &'a Catalog) -> Result<Card<'a>, String> {
        let mut card = parse_card(self.rules(db)?.script)?;
        card.edition = &self.edition;
        card.collector = &self.collector;
        Ok(card)
    }
}
