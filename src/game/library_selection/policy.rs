//! How the AI chooses and orders the cards it sees in its library or hand.
use super::{LibraryChoice, LibrarySelection};
use crate::game::{Card, Game, Permanent, Player, Seat};
use crate::state_evaluator::{creature, creature_score};
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ScrySettings {
    pub seek_land_below: usize,
    pub leave_land_from: usize,
    pub excess_creatures: usize,
    pub developed_creatures: usize,
    pub weak_creature_score: usize,
    pub low_mana_value: usize,
    pub reject_uncastable: bool,
    pub uncastable_gap: usize,
    pub surveil_min_library: usize,
}
impl Default for ScrySettings {
    fn default() -> Self {
        Self {
            seek_land_below: 4,
            leave_land_from: 7,
            excess_creatures: 4,
            developed_creatures: 3,
            weak_creature_score: 160,
            low_mana_value: 3,
            reject_uncastable: true,
            uncastable_gap: 1,
            surveil_min_library: 10,
        }
    }
}

fn produces(card: &Card) -> bool {
    card.mana_production().is_some()
        || !card.additional_mana.is_empty()
        || card.dynamic_mana.is_some()
        || !card.mana_filters.is_empty()
}

const BASIC_TYPES: [&str; 5] = ["Plains", "Island", "Swamp", "Mountain", "Forest"];

impl Game<'_> {
    pub fn scry_to_bottom(&self, seat: Seat, card: &Card) -> bool {
        let p = self.player(seat);
        let cfg = p.scry_settings;
        let land =
            |c: &Card| c.is_land() && (produces(c) || BASIC_TYPES.iter().any(|t| c.has_type(t)));
        let lands = p.battlefield.iter().filter(|b| land(&b.card)).count();
        let held = p.hand.iter().filter(|c| land(c)).count();
        let mox = matches!(
            card.name,
            "Mox Pearl" | "Mox Sapphire" | "Mox Jet" | "Mox Ruby" | "Mox Emerald"
        );
        if lands < cfg.seek_land_below && held == 0 && !(land(card) || mox && produces(card)) {
            return true;
        }
        if card.is_land() {
            return lands >= cfg.leave_land_from
                || held >= 2.max(p.hand.len() / 2)
                || card.has_type("Basic")
                    && lands > 5
                    && p.battlefield
                        .iter()
                        .filter(|b| b.card.name == card.name)
                        .count()
                        >= 2;
        }
        let mv = card.printed_mana_value() as usize;
        if cfg.reject_uncastable
            && mv as i64 - (p.mana_estimate(false) + held) as i64 >= cfg.uncastable_gap as i64
        {
            return true;
        }
        let Some(value) = creature_score(card, None) else {
            return false;
        };
        let bodies = p
            .battlefield
            .iter()
            .filter(|b| b.power_toughness().is_some());
        let count = bodies.clone().count();
        if !(count > cfg.excess_creatures
            || count > cfg.developed_creatures
                && mv <= cfg.low_mana_value
                && value <= cfg.weak_creature_score as i64
                && bodies
                    .clone()
                    .any(|b| b.card.printed_mana_value() as usize > cfg.low_mana_value))
        {
            return false;
        }
        let off_board = p
            .library
            .iter()
            .chain(&p.hand)
            .chain(&p.graveyard)
            .chain(&p.exile)
            .chain(&p.command_zone)
            .filter(|c| c.owner.unwrap_or(seat) == seat)
            .filter_map(|c| creature_score(c, None));
        let on_board = self.seat_order_from(seat).flat_map(|controller| {
            self.player(controller)
                .battlefield
                .iter()
                .filter(move |b| b.card.owner.unwrap_or(controller) == seat)
                .filter_map(creature)
        });
        let (total, count) = off_board
            .chain(on_board)
            .fold((0, 0), |(sum, n), score| (sum + score, n + 1));
        count > 0 && value < total / count
    }

    pub(in crate::game) fn choose_hand_returns(&mut self, seat: Seat, count: usize) -> Vec<usize> {
        let mut available: Vec<_> = (0..self.player(seat).hand.len()).collect();
        let mut selected = Vec::with_capacity(count);
        for _ in 0..count {
            self.rng.shuffle(&mut available);
            let hand = &self.player(seat).hand;
            let lands = available.iter().copied().filter(|&i| hand[i].is_land());
            let held_lands = lands.clone().count();
            let chosen = if held_lands > 6 || held_lands == available.len() {
                lands.max_by_key(|&i| {
                    (
                        i32::from(hand[i].has_type("Basic"))
                            - 4 * i32::from(hand[i].has_type("Creature")),
                        available
                            .iter()
                            .filter(|&&j| hand[j].name == hand[i].name)
                            .count(),
                    )
                })
            } else {
                let cheapest = |i: &usize| hand[*i].printed_mana_value();
                available
                    .iter()
                    .copied()
                    .rev()
                    .filter(|&i| {
                        (hand[i].has_type("Artifact") || hand[i].has_type("Enchantment"))
                            && !hand[i]
                                .script
                                .lines()
                                .any(|l| l.starts_with("SVar:DoNotDiscardIfAble:"))
                    })
                    .min_by_key(cheapest)
                    .or_else(|| {
                        available
                            .iter()
                            .copied()
                            .filter_map(|i| creature_score(&hand[i], None).map(|score| (i, score)))
                            .min_by_key(|(_, v)| *v)
                            .map(|(i, _)| i)
                    })
                    .or_else(|| available.iter().copied().rev().min_by_key(cheapest))
            }
            .expect("a card remains until the requested count");
            selected.push(chosen);
            available.retain(|&i| i != chosen);
        }
        selected
    }
    pub(super) fn dig_pick(
        &self,
        seat: Seat,
        depths: &[usize],
        rng: &mut crate::duel::Rng,
    ) -> usize {
        let p = self.player(seat);
        self.madness_tutor_picks(
            seat,
            depths.iter().map(|d| &p.library[p.library.len() - 1 - d]),
            1,
        )
        .map(|picks| picks[0])
        .unwrap_or_else(|| best_dig(p, depths, rng))
    }

    pub(super) fn automatic_choice(
        &mut self,
        seat: Seat,
        rule: LibrarySelection,
        count: usize,
    ) -> LibraryChoice {
        let p = self.player(seat);
        if let LibrarySelection::Dig {
            take, graveyard, ..
        } = rule
        {
            let mut rng = self.rng.clone();
            let mut choice = LibraryChoice {
                keep: Vec::new(),
                rest: (0..count).collect(),
            };
            for _ in 0..usize::from(take).min(count) {
                let index = self.dig_pick(seat, &choice.rest, &mut rng);
                // Only land ties consume randomness in the ordinary dig chooser.
                choice.keep.push(choice.rest.remove(index));
            }
            self.rng = rng;
            if graveyard {
                // The controller returns move order. The card moved last is on top of the graveyard.
                choice.rest.reverse();
            }
            return choice;
        }
        let keep_all = matches!(rule, LibrarySelection::Surveil(_))
            && p.library.len() <= p.scry_settings.surveil_min_library;
        let (mut keep, mut rest): (Vec<_>, Vec<_>) = (0..count).partition(|&i| {
            keep_all || !self.scry_to_bottom(seat, &p.library[p.library.len() - 1 - i])
        });
        if matches!(rule, LibrarySelection::Surveil(_)) {
            rest.reverse();
        }
        self.rng.shuffle(&mut keep);
        LibraryChoice { keep, rest }
    }

    /// Forge asks the controller to order the remainder after the chosen cards enter the hand.
    pub(super) fn put_dig_remainder_on_bottom(&mut self, seat: Seat, n: usize) {
        let order = self.preferred_top_order(seat, n);
        let lib = &mut self.player_mut(seat).library;
        let mut cards: Vec<_> = lib.drain(lib.len() - n..).rev().map(Some).collect();
        lib.splice(0..0, order.into_iter().map(|i| cards[i].take().unwrap()));
    }
    /// PlayerControllerAi puts needed lands first, then playable spells, surplus lands and scry rejects.
    pub(super) fn preferred_top_order(&self, seat: Seat, n: usize) -> Vec<usize> {
        let p = self.player(seat);
        let mut land_slots = if p
            .battlefield
            .iter()
            .filter(|b| b.card.is_land() && produces(&b.card))
            .count()
            <= 2
        {
            n
        } else {
            1
        };
        let mut order: Vec<_> = p
            .library
            .iter()
            .rev()
            .take(n)
            .enumerate()
            .map(|(i, c)| {
                let bucket = if self.scry_to_bottom(seat, c) {
                    3
                } else if !c.is_land() {
                    1
                } else if land_slots > 0 {
                    land_slots -= 1;
                    0
                } else {
                    2
                };
                (bucket, i)
            })
            .collect();
        order.sort_by_key(|&(bucket, _)| bucket);
        order.into_iter().map(|(_, i)| i).collect()
    }
}

fn best_dig(p: &Player, depths: &[usize], rng: &mut crate::duel::Rng) -> usize {
    let card = |i: usize| &p.library[p.library.len() - 1 - depths[i]];
    let held = |name: &str| {
        p.hand.iter().any(|c| c.name == name) || p.battlefield.iter().any(|b| b.card.name == name)
    };
    let choices = 0..depths.len();
    if let Some(i) = choices.clone().find(|&i| {
        !card(i).is_land()
            && p.commander_plan
                .as_ref()
                .is_some_and(|plan| plan.key_card(card(i).name))
            && !held(card(i).name)
    }) {
        return i;
    }
    if p.deck_plan.archetype == crate::opening_hand::Archetype::Ramp {
        let sources = p
            .battlefield
            .iter()
            .filter(|b| b.card.is_land() || produces(&b.card))
            .count() as i64;
        let stuck_at = p
            .hand
            .iter()
            .filter(|c| !c.is_land())
            .map(|c| c.printed_mana_value())
            .max()
            .unwrap_or(0);
        let best = choices
            .clone()
            .filter_map(|i| {
                let c = card(i);
                if c.is_land() {
                    return None;
                }
                let mv = i64::from(c.printed_mana_value());
                let mut value = if produces(c) && sources < 7 && mv <= sources + 1 {
                    100 - 10 * mv + 50 * i64::from(i64::from(stuck_at) > sources + 1)
                } else if !produces(c) && sources >= 4 && mv <= sources + 2 {
                    60 + 8 * mv + creature_score(c, None).unwrap_or(0) / 20
                } else {
                    0
                };
                if held(c.name) {
                    value -= 60;
                }
                (value > 0).then_some((value, std::cmp::Reverse(i)))
            })
            .max();
        if let Some((_, std::cmp::Reverse(i))) = best {
            return i;
        }
    }
    if choices
        .clone()
        .all(|i| matches!(card(i).permanent, Permanent::Creature { .. }))
    {
        return choices
            .max_by_key(|&i| (creature_score(card(i), None), std::cmp::Reverse(i)))
            .unwrap();
    }
    if choices.clone().all(|i| card(i).is_land()) {
        for name in ["Urza's Mine", "Urza's Tower", "Urza's Power Plant"] {
            if !held(name)
                && let Some(i) = choices.clone().find(|&i| card(i).name == name)
            {
                return i;
            }
        }
        let nonbasic: Vec<_> = choices
            .clone()
            .filter(|&i| !card(i).has_type("Basic"))
            .collect();
        if !nonbasic.is_empty() {
            return nonbasic[(rng.next() % nonbasic.len() as u64) as usize];
        }
        let rarest = BASIC_TYPES
            .into_iter()
            .map(|ty| {
                (
                    ty,
                    choices.clone().filter(|&i| card(i).has_type(ty)).count(),
                )
            })
            .filter(|(_, count)| *count > 0)
            .min_by_key(|(_, count)| *count);
        return rarest
            .and_then(|(ty, _)| choices.clone().find(|&i| card(i).has_type(ty)))
            .unwrap_or(0);
    }
    choices
        .max_by_key(|&i| card(i).printed_mana_value())
        .unwrap()
}
