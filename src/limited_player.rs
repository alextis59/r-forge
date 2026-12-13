//! A Limited player's card pool and the exchanges offered by a face-up Deal Broker.
use crate::recognizer::Section;
use std::collections::BTreeMap;

const BROKER: &str = "Immediately after the draft, you may reveal a card in your card pool. Each other player may offer you one card in their card pool in exchange. You may accept any one offer.";

#[derive(Debug)]
pub struct LimitedPlayer<C> {
    pub sections: BTreeMap<Section, Vec<C>>,
    pub notes: BTreeMap<String, Vec<String>>,
    pub brokers: usize,
}
impl<C> Default for LimitedPlayer<C> {
    fn default() -> Self {
        Self {
            sections: BTreeMap::new(),
            notes: BTreeMap::new(),
            brokers: 0,
        }
    }
}
impl<C: Clone + Eq + AsRef<str>> LimitedPlayer<C> {
    pub fn draft_card(&mut self, card: C, rules: &str, section: Section) {
        let mut actions = rules.lines().filter_map(|s| s.strip_prefix("Draft:"));
        if actions.clone().any(|s| s == "Draft CARDNAME face up.") && actions.any(|s| s == BROKER) {
            self.brokers += 1;
        }
        self.sections.entry(section).or_default().push(card);
    }
    pub fn choose_exchange_card(
        &self,
        offer: Option<&C>,
        choose: impl FnOnce(Option<&C>, &[&C]) -> Option<usize>,
    ) -> Option<C> {
        let cards: Vec<_> = self.sections.values().flatten().collect();
        choose(offer, &cards)
            .and_then(|i| cards.get(i))
            .map(|c| (*c).clone())
    }
    fn find_by_name(&self, card: &C) -> Option<(Section, usize)> {
        self.sections.iter().find_map(|(&section, cards)| {
            cards
                .iter()
                .position(|c| c.as_ref().eq_ignore_ascii_case(card.as_ref()))
                .map(|i| (section, i))
        })
    }
    pub fn exchange(
        &mut self,
        given: &C,
        peer: &mut Self,
        offered: &C,
    ) -> Result<(), &'static str> {
        let (from, index) = self
            .find_by_name(given)
            .ok_or("offered card left the owner's pool")?;
        let (other_from, other_index) = peer
            .find_by_name(offered)
            .ok_or("offered card left the peer's pool")?;
        peer.sections
            .get_mut(&other_from)
            .unwrap()
            .remove(other_index);
        peer.sections
            .entry(Section::Sideboard)
            .or_default()
            .push(given.clone());
        self.sections.get_mut(&from).unwrap().remove(index);
        self.sections
            .entry(Section::Sideboard)
            .or_default()
            .push(offered.clone());
        if let Some(notes) = peer.notes.get(offered.as_ref()) {
            self.notes
                .entry(offered.as_ref().to_owned())
                .or_default()
                .extend(notes.iter().cloned());
        }
        if let Some(notes) = self.notes.get(given.as_ref()) {
            peer.notes
                .entry(given.as_ref().to_owned())
                .or_default()
                .extend(notes.iter().cloned());
        }
        Ok(())
    }

    /// Each Broker gives the owner one chance to reveal a card. Each other player may respond.
    pub fn activate_brokers(
        players: &mut [Self],
        seat: usize,
        mut offer: impl FnMut(usize, Option<&C>, &[&C]) -> Option<usize>,
        mut accept: impl FnMut(&C, &[(usize, C)]) -> Option<usize>,
    ) -> Result<(), &'static str> {
        if seat >= players.len() {
            return Err("unknown draft seat");
        }
        while players[seat].brokers > 0 {
            players[seat].brokers -= 1;
            let Some(revealed) =
                players[seat].choose_exchange_card(None, |c, pool| offer(seat, c, pool))
            else {
                continue;
            };
            let mut offered = Vec::new();
            for (other, player) in players.iter().enumerate().filter(|(i, _)| *i != seat) {
                if let Some(card) =
                    player.choose_exchange_card(Some(&revealed), |c, pool| offer(other, c, pool))
                {
                    // Forge keys this choice by printing. The last player offering it gets the trade.
                    if let Some(existing) = offered.iter_mut().find(|(_, c)| *c == card) {
                        *existing = (other, card);
                    } else {
                        offered.push((other, card));
                    }
                }
            }
            if let Some(index) = accept(&revealed, &offered) {
                let (other, card) = offered.get(index).ok_or("trade offer is unavailable")?;
                let [owner, peer] = players
                    .get_disjoint_mut([seat, *other])
                    .map_err(|_| "invalid trading partner")?;
                owner.exchange(&revealed, peer, card)?;
            }
        }
        Ok(())
    }
}
