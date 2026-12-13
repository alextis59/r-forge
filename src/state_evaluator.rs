//! Terminal component of Forge's simulation AI score.
mod position;
use crate::game::{Card, Controller, Game, InPlay, Permanent, Player, PlayerResult, Seat};
use crate::mana::PermanentMana;
pub(crate) use position::ManaDemand;
pub use position::game_position;
pub use position::land_value;
const TURN_PENALTY: i32 = 1000;
const TURN_CAP: u32 = 1_000_000;
pub fn is_winning(score: i32) -> bool {
    score > i32::MAX - TURN_CAP as i32 * TURN_PENALTY
}
pub fn terminal(game: &Game, perspective: Seat) -> Option<i32> {
    let discount = game.turn.min(TURN_CAP) as i32 * TURN_PENALTY;
    match game.player_result(perspective)? {
        PlayerResult::Playing => None,
        PlayerResult::Won => Some(i32::MAX - discount),
        PlayerResult::Lost | PlayerResult::Draw => Some(i32::MIN + 1 + discount),
    }
}

/// CreatureEvaluator's score for the characteristics and abilities implemented by the native engine.
pub fn creature(body: &crate::game::InPlay) -> Option<i64> {
    creature_score(&body.card, Some(body))
}
pub(crate) fn creature_score(c: &Card, body: Option<&InPlay>) -> Option<i64> {
    let Permanent::Creature {
        lifelink,
        deathtouch,
        power,
        toughness,
    } = c.permanent
    else {
        return None;
    };
    let (power, toughness) = body
        .and_then(InPlay::power_toughness)
        .or_else(|| c.sticker_stats())
        .unwrap_or((power, toughness));
    let (p, t) = (i64::from(power), i64::from(toughness));
    let k = body.map_or(c.keywords, InPlay::keywords);
    let mut value =
        80 + i64::from(!c.is_token) * 20 + p * 15 + t * 10 + i64::from(c.printed_mana_value()) * 5;
    value += (i64::from(k.flanking) + i64::from(k.exalted)) * 15;
    value += i64::from(k.prowess) * 5;
    value += i64::from(c.outlast_cost.is_some()) * 10;
    value += (i64::from(k.flying) + i64::from(k.horsemanship)) * p * 10;
    value += if k.unblockable {
        p * 10
    } else {
        p * (6 * (i64::from(k.fear) + i64::from(k.intimidate))
            + 4 * i64::from(k.menace)
            + 3 * i64::from(k.skulk))
    };
    if p > 0 {
        if k.double_strike {
            value += 10 + p * 15;
        } else if k.first_strike {
            value += 10 + p * 5;
        }
        let deathtouch = body.map_or(deathtouch || k.deathtouch, InPlay::has_deathtouch);
        let lifelink = body.map_or(lifelink || k.lifelink, |b| b.lifelink_instances() > 0);
        value += i64::from(deathtouch) * 25 + i64::from(lifelink) * p * 10;
        if k.infect {
            value += p * 15;
        } else if k.wither {
            value += p * 10;
        }
        value += i64::from(k.toxic) * 5;
        value += i64::from(c.afflict_magnitude()) * 5;
        value += i64::from(k.trample) * (p - 1) * 5;
        value += i64::from(k.vigilance) * (p + t) * 5;
    }
    value += i64::from(k.protection_colors != 0 || k.protection_qualities != 0) * 20;
    value += i64::from(k.reach && !k.flying) * 5 + i64::from(k.indestructible) * 70;
    value += if body.map_or(k.hexproof, InPlay::has_hexproof) {
        35
    } else {
        i64::from(body.map_or(k.shroud, |b| !b.targetable_creature())) * 30
    };
    value += i64::from(active_return(c, body)) * 30;
    if k.defender {
        value -= p * 9 + 40;
    } else if body.map_or(c.must_attack, InPlay::must_attack) {
        value -= 10;
    }
    value += i64::from(body.is_none_or(|b| !b.tapped));
    for has_ability in [
        c.tap_tokens.is_some(),
        c.self_pump.is_some(),
        c.discard_pump.is_some(),
        c.draw_ability.is_some_and(|a| !a.sacrifice),
        c.tap_damage.is_some(),
        c.counter_damage.is_some(),
        c.tap_prevent.is_some(),
        c.sacrifice_counters.is_some(),
        c.proliferate_cost.is_some(),
        c.black_x_sweep,
        c.mana_ability
            .is_some_and(|a| a.sacrifice == crate::mana::SacrificeCost::None),
        c.cycling.is_some(),
    ] {
        value += i64::from(has_ability) * 10;
    }
    // A creature land's Play land special action is an Ability in Forge's evaluator.
    value += 10 * i64::from(c.is_land());
    value += 10 * c.board_abilities.len() as i64;
    value -= i64::from(
        c.sacrifice_damage_x.is_some()
            || c.draw_ability.is_some_and(|a| a.sacrifice)
            || c.mana_ability
                .is_some_and(|a| a.sacrifice != crate::mana::SacrificeCost::None),
    ) * 10;
    value += i64::from(c.mana_ability.is_some()) * 10;
    if k.phasing {
        value -= (value / 2).max(20);
    }
    let trigger_score = if body.is_some_and(InPlay::has_end_step_cast_trigger) {
        -50
    } else {
        c.creature_trigger_score
    };
    Some(value + i64::from(trigger_score))
}

fn active_return(card: &Card, body: Option<&InPlay>) -> bool {
    !card.is_token
        && (card.keywords.persist && body.is_none_or(|b| b.minus_one_counters == 0)
            || body.map_or(card.keywords.undying, InPlay::has_undying)
                && body.is_none_or(|b| b.plus_one_counters == 0))
}

/// Cost of losing a controlled permanent, in the same points as the creature evaluator.
pub fn sacrifice_value(body: &crate::game::InPlay) -> i64 {
    if body.card.marked_for_sacrifice || body.persist_sacrifice_preferred {
        return 0;
    }
    let mut value = if let Some(creature) = creature(body) {
        let ready = !body.summoning_sick || body.has_haste();
        (creature as f64)
            * if active_return(&body.card, Some(body)) {
                0.25
            } else {
                1.0
            }
            * if ready { 1.0 } else { 0.8 }
    } else {
        f64::from(40 + 25 * body.card.printed_mana_value())
    };
    if body.card.is_token {
        value *= 0.5;
    }
    value.round() as i64
}

pub fn choose_fodder<'p, 'a: 'p>(
    candidates: impl IntoIterator<Item = &'p InPlay<'a>>,
) -> Option<&'p InPlay<'a>> {
    candidates
        .into_iter()
        .filter(|b| b.can_be_sacrificed())
        .min_by_key(|b| sacrifice_value(b))
}
pub fn is_sacrifice_mana(ability: Option<PermanentMana>) -> bool {
    ability.is_some_and(|a| a.sacrifice.chooses_permanent())
}

pub fn deploy_value(c: &Card) -> i64 {
    creature_score(c, None).unwrap_or_else(|| {
        let mv = i64::from(c.printed_mana_value());
        if c.has_type("Instant") || c.has_type("Sorcery") {
            40 + 12 * mv
        } else {
            50 + 30 * mv
        }
    })
}

pub enum PaymentFor<'p, 'a> {
    Spell(&'p Card<'a>),
    Ability(&'p Card<'a>),
    Mana,
}

impl Player<'_> {
    /// Forge evaluates the benefit of an activation separately from the material it consumes.
    pub fn payment_worth(&self, purpose: PaymentFor) -> i64 {
        let (c, worth) = match purpose {
            PaymentFor::Spell(c) => (c, deploy_value(c)),
            PaymentFor::Ability(c) => (c, 40),
            PaymentFor::Mana => return 40,
        };
        let key = c.commander.is_some()
            || self
                .commander_plan
                .as_ref()
                .is_some_and(|p| p.key_card(c.name));
        worth + i64::from(key) * 150
    }
    pub(crate) fn sacrifice_ceiling(&self, purpose: PaymentFor) -> Option<i64> {
        (self.controller == Controller::Ai && !matches!(purpose, PaymentFor::Mana))
            .then(|| 25.max(self.payment_worth(purpose) - 60))
    }
    pub fn worth_sacrifice_mana(
        &self,
        ability: Option<PermanentMana>,
        purpose: PaymentFor,
    ) -> bool {
        let Some(ability) = ability.filter(|a| a.sacrifice.chooses_permanent()) else {
            return true;
        };
        self.sacrifice_ceiling(purpose).is_none_or(|limit| {
            self.battlefield
                .iter()
                .filter(|b| ability.sacrifice.accepts(b))
                .map(sacrifice_value)
                .min()
                .is_none_or(|v| v <= limit)
        })
    }
    pub fn has_expendable_fodder(&self, ability: PermanentMana) -> bool {
        !ability.sacrifice.chooses_permanent()
            || self.controller == Controller::Human
            || self
                .battlefield
                .iter()
                .any(|b| ability.sacrifice.accepts(b) && sacrifice_value(b) <= 25)
    }
}
