//! Forge evaluates the targeting AI of the root ability, then checks each subability's drawback.
use super::ModeChoice;
use crate::game::{Card, Game, Phase, Seat, Target, depths::PermanentRef};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum DamageChoice {
    Power(i32),
    Fight { setup: FightSetup, recheck: bool },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum FightSetup {
    EvaluateFight { power: i32, toughness: i32 },
    CombatPump { power: i32, toughness: i32 },
    PutCounter,
}

impl DamageChoice {
    pub(super) fn worthwhile(
        self,
        game: &Game,
        seat: Seat,
        card: &Card,
        choices: &[ModeChoice],
    ) -> bool {
        let target = |index: usize| choices.get(index)?.targets.first().map(|&(t, _)| t);
        let (Some(first), Some(second)) = (target(0), target(1)) else {
            // FightAi checks for an opponent even when the rules allow zero fight targets.
            return false;
        };
        let (setup, recheck) = match self {
            Self::Power(power) => return game.can_kill_with_power(first, second, power),
            Self::Fight { setup, recheck } => (setup, recheck),
        };
        let (
            Target::Creature { controller, id },
            Target::Creature {
                controller: victim,
                id: other,
            },
        ) = (first, second)
        else {
            return false;
        };
        if controller != seat || victim == seat {
            return false;
        }
        // FightAi.chkDrawback assesses unmodified creatures before the parent pump resolves.
        // AILogic$ Always keeps the targets chosen by the parent and skips that second assessment.
        if recheck
            && (!game.can_kill_with_power(first, second, 0)
                || game.can_kill_with_power(second, first, 0))
        {
            return false;
        }
        match setup {
            FightSetup::EvaluateFight { power, toughness } => {
                if !game.can_kill_with_power(first, second, power) {
                    return false;
                }
                if !game.can_kill_with_power(second, first, -toughness) {
                    return true;
                }
                let (Some(mine), Some(theirs)) = (
                    game.permanent_by_ref(PermanentRef { controller, id }),
                    game.permanent_by_ref(PermanentRef {
                        controller: victim,
                        id: other,
                    }),
                ) else {
                    return false;
                };
                let gain = theirs
                    .card
                    .printed_mana_value()
                    .saturating_sub(mine.card.printed_mana_value());
                game.rng.clone().next() % 20 < u64::from(gain)
            }
            FightSetup::CombatPump { power, toughness } => match game.phase {
                _ if game.stack_size() != 0 => true,
                Phase::Main1 if game.active == seat && !card.has_type("Instant") => {
                    game.wants_precombat_pump(seat, id, power, toughness)
                }
                Phase::Combat => true,
                _ => false,
            },
            FightSetup::PutCounter => true,
        }
    }
}

impl Game<'_> {
    fn wants_precombat_pump(&self, seat: Seat, id: u64, power: i32, toughness: i32) -> bool {
        let Some(index) = self
            .player(seat)
            .battlefield
            .iter()
            .position(|b| b.id == id && b.can_declare_attack())
        else {
            return false;
        };
        if crate::duel::choose_attackers(self, seat).contains(&index) {
            return power > 0;
        }
        let mut pumped = self.clone();
        let body = &mut pumped.player_mut(seat).battlefield[index];
        body.until_end_power = body.until_end_power.saturating_add(power);
        body.until_end_toughness = body.until_end_toughness.saturating_add(toughness);
        if !crate::duel::choose_attackers(&pumped, seat).contains(&index) {
            return false;
        }
        // ComputerUtilCard.shouldPumpCard weights a newly viable attacker by the damage it
        // could deal relative to the defender's life, twice as heavily with no legal blocker.
        let damage = crate::duel::precombat_pump_threat(&pumped, seat, index);
        let life = self.player(seat.opponent()).life;
        life > 0 && self.rng.clone().next_fraction() < damage as f32 / life as f32
    }
}
