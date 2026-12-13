use super::{Effect, PermanentRef};
use crate::game::ability_loss::TemporaryKeyword;
use crate::game::{Game, ResolutionChoice, StackItem};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CombatKeyword {
    Vigilance,
    Lifelink,
    Indestructible,
}

impl Game<'_> {
    pub fn resolve_loyalty_combat_keyword(
        &mut self,
        choice: CombatKeyword,
    ) -> Result<(), &'static str> {
        if !matches!(self.stack.last(), Some(StackItem::Loyalty(p)) if p.effect == Effect::ChooseCombatKeyword)
        {
            return Err("expected a loyalty keyword choice");
        }
        self.resolve_top_choices(ResolutionChoice::LoyaltyCombatKeyword(choice), None)
    }

    pub(super) fn grant_combat_keyword(&mut self, r: PermanentRef, choice: ResolutionChoice) {
        use CombatKeyword::*;
        let chosen = match choice {
            ResolutionChoice::LoyaltyCombatKeyword(k) => k,
            _ => {
                let body = self.permanent_by_ref(r).unwrap();
                let threatened = self
                    .player(r.controller.opponent())
                    .battlefield
                    .iter()
                    .any(|b| !b.tapped && b.card.has_type("Creature"));
                if threatened && !body.has_indestructible() {
                    Indestructible
                } else {
                    let mut options = Vec::new();
                    if !body.has_vigilance() {
                        options.push(Vigilance);
                    }
                    if body.lifelink_instances() == 0 {
                        options.push(Lifelink);
                    }
                    if options.is_empty() {
                        options.extend([Vigilance, Lifelink, Indestructible]);
                    }
                    if options.len() == 1 {
                        options[0]
                    } else {
                        options[(self.rng.next() % options.len() as u64) as usize]
                    }
                }
            }
        };
        let stamp = self.next_effect_timestamp();
        let b = self
            .player_mut(r.controller)
            .battlefield
            .iter_mut()
            .find(|b| b.id == r.id)
            .unwrap();
        match chosen {
            Vigilance => b.grant_until_cleanup(TemporaryKeyword::Vigilance, stamp),
            Lifelink => b.grant_until_cleanup(TemporaryKeyword::Lifelink, stamp),
            Indestructible => b.grant_until_cleanup(TemporaryKeyword::Indestructible, stamp),
        }
    }
}
