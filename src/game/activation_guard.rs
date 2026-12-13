//! AI evaluation of activated effects on their current battlefield source.
use super::{Game, Seat, card_identity::CardId, depths::PermanentRef};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Spell,
    Mana,
    Board(usize),
    TapDamage,
    SacrificeCounters,
    Loyalty(usize),
}

#[derive(Clone, Copy, Debug)]
pub struct Reference {
    pub card: CardId,
    pub kind: Kind,
}

impl Game<'_> {
    fn guarded_source(&self, reference: Option<Reference>) -> Option<(PermanentRef, Kind)> {
        let r = reference?;
        if matches!(r.kind, Kind::Spell | Kind::Mana) {
            return None;
        }
        for controller in [Seat::One, Seat::Two] {
            if let Some(b) = self
                .player(controller)
                .battlefield
                .iter()
                .find(|b| b.card.game_id == Some(r.card))
            {
                let present = match r.kind {
                    Kind::Board(i) => i < b.card.board_abilities.len(),
                    Kind::SacrificeCounters => b.card.sacrifice_counters.is_some(),
                    Kind::TapDamage => b.card.tap_damage.is_some(),
                    Kind::Loyalty(i) => i < b.card.loyalty_abilities.len(),
                    _ => false,
                };
                return present.then_some((
                    PermanentRef {
                        controller,
                        id: b.id,
                    },
                    r.kind,
                ));
            }
        }
        None
    }

    pub fn is_guarded_activation(&self, reference: Option<Reference>) -> bool {
        self.guarded_source(reference).is_some()
    }

    pub fn activation_problem(
        &self,
        ai: Option<Seat>,
        reference: Option<Reference>,
    ) -> Option<&'static str> {
        let ai = ai?;
        let (source, kind) = self.guarded_source(reference)?;
        if !self.nonmana_activation_allowed(&self.permanent_by_ref(source)?.card) {
            return Some("activation-prohibited");
        }
        match kind {
            Kind::SacrificeCounters => self.sacrifice_counter_problem(ai, source.id),
            Kind::Board(i) => self.board_activation_problem(ai, source, i),
            Kind::TapDamage => {
                let colors = self.permanent_by_ref(source)?.card.colors;
                self.damage_targets(ai, colors)
                    .next()
                    .is_none()
                    .then_some("no-valid-targets")
            }
            Kind::Loyalty(i) => self.loyalty_activation_problem(ai, source.id, i),
            Kind::Mana | Kind::Spell => None,
        }
    }

    /// The combo picker handles valuable sacrifices according to the deck's plan.
    pub fn combo_activation_problem(&self, ai: Seat, reference: Reference) -> Option<&'static str> {
        self.activation_problem(Some(ai), Some(reference))
            .filter(|&reason| reason != "valuable-sacrifice")
    }
}
