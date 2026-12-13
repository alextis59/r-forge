//! Shield, stun and finality counters supply replacement effects distinct from a card's abilities.
use super::{
    Game, InPlay,
    counters::{Counters, Recipient},
    depths::PermanentRef,
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Amounts {
    pub shield: u16,
    pub stun: u16,
    pub finality: u16,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Kind {
    Shield,
    Stun,
    Finality,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Replacement {
    Damage,
    Destruction,
    Untap,
    Graveyard,
}

impl InPlay<'_> {
    pub fn has_rule_counter_replacement(&self, effect: Replacement) -> bool {
        match effect {
            Replacement::Damage | Replacement::Destruction => self.shield_counters > 0,
            Replacement::Untap => self.stun_counters > 0,
            Replacement::Graveyard => self.finality_counters > 0,
        }
    }

    pub fn rule_counter_replacements(&self) -> impl Iterator<Item = Replacement> + '_ {
        [
            Replacement::Damage,
            Replacement::Destruction,
            Replacement::Untap,
            Replacement::Graveyard,
        ]
        .into_iter()
        .filter(|&effect| self.has_rule_counter_replacement(effect))
    }

    fn rule_counter_mut(&mut self, kind: Kind) -> &mut u16 {
        match kind {
            Kind::Shield => &mut self.shield_counters,
            Kind::Stun => &mut self.stun_counters,
            Kind::Finality => &mut self.finality_counters,
        }
    }
}

impl Game<'_> {
    /// Add a counter directly during scenario setup, without a counter replacement event.
    pub fn add_scenario_rule_counter(
        &mut self,
        target: PermanentRef,
        kind: Kind,
    ) -> Result<(), &'static str> {
        let body = self
            .player_mut(target.controller)
            .battlefield
            .iter_mut()
            .find(|body| body.id == target.id)
            .ok_or("missing counter recipient")?;
        let count = body.rule_counter_mut(kind);
        *count = count.saturating_add(1);
        Ok(())
    }

    pub fn put_rule_counters(
        &mut self,
        target: PermanentRef,
        kind: Kind,
        count: u16,
    ) -> Result<u16, &'static str> {
        let board = &self.player(target.controller).battlefield;
        let index = board
            .iter()
            .position(|b| b.id == target.id)
            .ok_or("missing counter recipient")?;
        let mut counters = Counters::default();
        match kind {
            Kind::Shield => counters.shield = count,
            Kind::Stun => counters.stun = count,
            Kind::Finality => counters.finality = count,
        }
        let delta = self.replace_counters(
            target.controller,
            Recipient::Card(&board[index].card, Some(target.id)),
            counters,
            true,
        );
        let added = match kind {
            Kind::Shield => delta.shield,
            Kind::Stun => delta.stun,
            Kind::Finality => delta.finality,
        };
        let n = self.player_mut(target.controller).battlefield[index].rule_counter_mut(kind);
        let old = *n;
        *n = n.saturating_add(added);
        Ok(*n - old)
    }

    pub fn remove_rule_counters(
        &mut self,
        target: PermanentRef,
        kind: Kind,
        count: u16,
    ) -> Result<u16, &'static str> {
        let b = self
            .player_mut(target.controller)
            .battlefield
            .iter_mut()
            .find(|b| b.id == target.id)
            .ok_or("missing counter recipient")?;
        let n = b.rule_counter_mut(kind);
        let removed = count.min(*n);
        *n -= removed;
        Ok(removed)
    }
}
