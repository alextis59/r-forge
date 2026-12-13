//! Strategic terms used alongside the board evaluator on completed rollout positions.
use super::HoldKind;
use crate::game::{Card, Effect, Game, LibrarySelection, Permanent, Player, Seat};
use crate::state_evaluator::{creature, deploy_value};

fn hand_value(own: &Player, opp: &Player, lands: usize) -> i64 {
    let next_mana = lands + own.hand.iter().filter(|c| c.is_land()).count() + 1;
    let mut held_lands = 0;
    let mut score = -46 * opp.hand.len().min(7) as i64;
    for c in &own.hand {
        let value = if c.is_land() {
            let need = match lands + held_lands {
                0..3 => 45,
                3..5 => 30,
                5..7 => 18,
                _ => 8,
            };
            held_lands += 1;
            if held_lands > 1 {
                need - need / 3
            } else {
                need
            }
        } else {
            let value = deploy_value(c) * 60 / 100;
            if c.printed_mana_value() as usize > next_mana {
                value / 2
            } else {
                value
            }
        };
        score += value - 5;
    }
    score
}

fn answer_value(own: &Player, opp: &Player, lands: usize) -> i64 {
    let threat = opp
        .battlefield
        .iter()
        .filter_map(creature)
        .max()
        .unwrap_or(0);
    if threat < 130 {
        return 0;
    }
    let mana = own
        .conversion()
        .map_or(lands, |profile| lands.max(profile.mana as usize));
    let answers = own
        .hand
        .iter()
        .filter(|c| {
            !c.is_land()
                && c.printed_mana_value() as usize <= mana + 1
                && (c.hold.kind == HoldKind::Removal
                    || c.hold.kind == HoldKind::Counter && !opp.hand.is_empty())
        })
        .take(2)
        .count();
    let share = 60.min(threat / 4);
    match answers {
        0 => 0,
        1 => share,
        _ => share * 3 / 2,
    }
}

fn weak_body_value(own: &Player, opp: &Player) -> i64 {
    own.battlefield
        .iter()
        .filter_map(|b| {
            let value = creature(b)?;
            let c = &b.card;
            if value >= 150
                || c.keywords != Default::default()
                || c.script.lines().take_while(|l| *l != "ALTERNATE").any(|l| {
                    l.starts_with("K:")
                        || l.starts_with("T:")
                        || l.starts_with("S:")
                        || l.strip_prefix("A:")
                            .and_then(|a| crate::ability::field(a, "AB"))
                            .is_some_and(|op| !matches!(op, "Mana" | "ManaReflected"))
                })
            {
                return None;
            }
            let (power, toughness) = b.power_toughness()?;
            let outclassed = opp
                .battlefield
                .iter()
                .filter_map(|o| o.power_toughness())
                .any(|(p, t)| p >= toughness && t > power);
            Some(-value * if outclassed { 30 } else { 10 } / 100)
        })
        .sum()
}

impl Game<'_> {
    /// Forge's bounded combo progress term, before archetype and opponent threats.
    pub fn combo_progress(&self, seat: Seat) -> i64 {
        use crate::deck_plan::Combo;
        let p = self.player(seat);
        let plan = &p.deck_plan;
        if !plan.has_combo() {
            return 0;
        }
        let mut result = plan
            .engines
            .progress_against(p, self.player(seat.opponent()));
        for &(kind, _) in plan.combos.iter() {
            result += match kind {
                Combo::MassReanimation => self.mass_reanimation_progress(seat),
                Combo::Reanimator => self.reanimation_progress(seat),
                Combo::DarkDepths => i64::from(p.depths_progress()),
                Combo::CheatFatty => self.cheat_progress(seat),
                Combo::TutorStorm => self.storm_progress(seat),
                Combo::Replenish => plan.replenish.progress(p),
                Combo::Dredge => i64::from(self.dredge_plan(seat).graveyard_value(p)),
                Combo::Madness => self.madness_plan(seat).map_or(0, |m| m.progress(p)),
                Combo::LibraryOut => i64::from(self.library_out_plan(seat).score(p)),
                Combo::Doomsday => i64::from(self.doomsday_progress(seat)),
                Combo::LibraryCut => p.library_cut_progress(self.player(seat.opponent())),
                _ => 0,
            };
        }
        result.clamp(-300, 500)
    }
}
fn plan_value(game: &Game, seat: Seat) -> i64 {
    let catalog = crate::combo_catalog::Catalog::bundled();
    let mine = game.player(seat);
    let theirs = game.player(seat.opponent());
    let own_combo = mine.battlefield.iter().any(|b| b.card.combo_weight > 0)
        || mine.hand.iter().any(|c| c.combo_weight > 0);
    let visible_combo = theirs.battlefield.iter().any(|b| b.card.combo_weight > 0)
        || theirs.graveyard.iter().any(|c| c.combo_weight > 0)
        || game
            .stack_cards_of(seat.opponent())
            .any(|c| c.combo_weight > 0);
    let plan = if mine.deck_plan.enabled {
        mine.deck_plan.term(mine, theirs)
            + game.combo_progress(seat)
            + game
                .player(seat)
                .commander_plan
                .as_ref()
                .map_or(0, |p| i64::from(p.term(game, seat)))
    } else {
        0
    };
    plan + if own_combo {
        i64::from(catalog.term(game, seat))
    } else {
        0
    } - if visible_combo {
        i64::from(catalog.threat(game, seat))
    } else {
        0
    }
}

pub fn strategic_adjustment(game: &Game, seat: Seat, weight: u32) -> i64 {
    if weight == 0 {
        return 0;
    }
    let p = game.player(seat);
    let opp = game.player(seat.opponent());
    let lands = p.battlefield.iter().filter(|b| b.card.is_land()).count();
    let gifts = opp
        .battlefield
        .iter()
        .filter(|b| b.card.gifted_to(seat, seat.opponent()))
        .take(2)
        .count();
    let raw = hand_value(p, opp, lands)
        + answer_value(p, opp, lands)
        + weak_body_value(p, opp)
        + plan_value(game, seat)
        + 160 * gifts as i64;
    (raw * i64::from(weight) + 50).div_euclid(100)
}

pub fn selection_bonus(card: &Card, weight: u32) -> i64 {
    card.spell
        .iter()
        .map(|e| match e {
            Effect::LookForCard { .. }
            | Effect::SelectLibrary(
                LibrarySelection::Dig { .. } | LibrarySelection::DigByGraveyardTypes { .. },
            ) => 10,
            Effect::SelectLibrary(_) => 8,
            _ => 0,
        })
        .sum::<i64>()
        * i64::from(weight)
        / 100
}

fn play_kind(card: &Card) -> usize {
    if matches!(card.permanent, Permanent::Creature { .. }) {
        return 2;
    }
    for e in card.spell.iter() {
        match e {
            Effect::Draw(_)
            | Effect::DrawPlayer(_)
            | Effect::SelectLibrary(_)
            | Effect::LookForCard { .. }
            | Effect::GainLife(_) => return 0,
            Effect::Counter(..)
            | Effect::DestroyCreature
            | Effect::DestroyCreatureUpTo(_)
            | Effect::DestroyWithRevolt { .. }
            | Effect::DestroyMatchingPermanent { .. }
            | Effect::AffectNamedGroup(_)
            | Effect::DestroyNonblack
            | Effect::DestroyNonblackNoRegeneration { .. }
            | Effect::StripAndDestroyUpToX
            | Effect::DestroyAllCreatures { .. }
            | Effect::DestroyAllPermanents { .. }
            | Effect::DestroyDamageDealers
            | Effect::ExileDamageDealer
            | Effect::DamageCreature(_)
            | Effect::DamageCreatureWithFlying { .. }
            | Effect::DamageTarget(_)
            | Effect::DamagePlayerOrWalker(_)
            | Effect::EvenlyDividedX
            | Effect::DamageX
            | Effect::DamagePlayer(_)
            | Effect::DamageGroup { .. }
            | Effect::CountedPlayerDamage(_)
            | Effect::DamageAllX(_)
            | Effect::CreatureDealsPowerToOthers { .. }
            | Effect::MoveCreature(_)
            | Effect::ReturnSpellOrPermanent(_)
            | Effect::Reanimate(_) => return 1,
            _ => {}
        }
    }
    3
}

/// Forge offers pumps and non-counter interaction after blockers have been declared.
pub fn combat_trick_spell(card: &Card) -> bool {
    card.cost.x_symbols == 0
        && (card.combat_pump().is_some()
            || card.spell.iter().any(|e| {
                matches!(
                    e,
                    Effect::PumpControlledCreatures(..)
                        | Effect::GrantShroud
                        | Effect::GrantHexproof { .. }
                )
            })
            || play_kind(card) == 1 && !matches!(card.spell.first(), Some(Effect::Counter(..))))
}

/// Retain the first approved action and round-robin the other kinds in Forge's priority order.
pub fn diversify<'a, 'p, T: Copy>(
    plays: &[T],
    cap: usize,
    card: impl Fn(T) -> &'p Card<'a>,
) -> Vec<T>
where
    'a: 'p,
{
    if plays.len() <= cap {
        return plays.to_vec();
    }
    if cap == 0 {
        return Vec::new();
    }
    let mut out = vec![plays[0]];
    let mut kinds: [std::collections::VecDeque<T>; 4] = Default::default();
    for &play in &plays[1..] {
        kinds[play_kind(card(play))].push_back(play);
    }
    while out.len() < cap {
        for kind in &mut kinds {
            if let Some(play) = kind.pop_front() {
                out.push(play);
                if out.len() == cap {
                    break;
                }
            }
        }
    }
    out
}
