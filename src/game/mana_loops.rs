//! Deliberate mana loops that build only as much mana as the current payoff needs.
use super::{
    CastFrom, Game, Phase, Restrictions, Seat, StackItem, Target, board_ability,
    depths::PermanentRef, runaway::Activation,
};
use crate::{
    duel::PriorityPlay,
    mana::{Color, DynamicMana, ManaCost, ManaOutput, PermanentMana},
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Play {
    TapIsland { source: u64, color: Color },
    TapCreature { source: u64, color: Color },
    TapMonolith { source: u64 },
    TapArtifactReveal { source: u64 },
    StaffDraw { source: u64 },
    CastBallista { hand: usize, x: u16 },
    Produce { source: u64, ability: usize },
    CreateSliver { source: u64 },
    Untap(board_ability::Play),
}

const ISLANDS_NEEDED: usize = 5;
const SLIVER_ACTIVATIONS_PER_TURN: u32 = 40;
const MONOLITHS: [&str; 2] = ["Basalt Monolith", "Grim Monolith"];

impl<'a> super::Player<'a> {
    fn untapped_islands(&self) -> impl Iterator<Item = &super::InPlay<'a>> {
        self.battlefield
            .iter()
            .filter(|b| !b.tapped && b.card.has_type("Island"))
    }
}
impl Game<'_> {
    pub(crate) fn architect_pili_play(&self, seat: Seat) -> Option<PriorityPlay> {
        if !self.main_with_priority_for(seat) {
            return None;
        }
        let player = self.player(seat);
        let architect = player
            .battlefield
            .iter()
            .find(|b| b.card.name == "Grand Architect" && player.mana_ability_allowed(&b.card))?;
        let pili = player.battlefield.iter().find(|b| {
            b.card.name == "Pili-Pala"
                && b.can_use_tap_symbol()
                && player.mana_ability_allowed(&b.card)
        })?;
        let hand = player
            .hand
            .iter()
            .position(|card| card.name == "Walking Ballista")?;
        let from = CastFrom::Hand(hand);
        if self.ai_failed_to_cast(from) {
            return None;
        }
        let x = self
            .opponents(seat)
            .filter(|&other| {
                !self.loss_prevented(other)
                    && self.damage_target_legal(seat, Target::Player(other), 0)
            })
            .filter_map(|other| u16::try_from(self.player(other).life).ok())
            .filter(|&life| (1..=80).contains(&life))
            .min()?;
        if self.can_pay_ai_spell(seat, from, Target::None, x) {
            return Some(PriorityPlay::ManaLoop(Play::CastBallista { hand, x }));
        }
        let blue = 1 << Color::Blue as u8;
        if pili.card.colors & blue != 0
            || !pili.permanent_targetable_from(seat, seat, architect.card.colors)
        {
            return None;
        }
        let (ability, rule) = architect
            .card
            .board_abilities
            .iter()
            .enumerate()
            .find(|(_, rule)| rule.effect == board_ability::Effect::SetColor(blue))?;
        let source = PermanentRef {
            controller: seat,
            id: architect.id,
        };
        if self.prevent_runaway_activation(
            seat,
            Activation {
                card: architect.card.name,
                description: rule.description,
            },
        ) {
            return None;
        }
        self.board_payment(source, ability)?;
        Some(PriorityPlay::BoardAbility(board_ability::Play {
            source,
            ability,
            targets: board_ability::Targets::One(PermanentRef {
                controller: seat,
                id: pili.id,
            }),
        }))
    }

    pub(crate) fn metalworker_staff_play(&self, seat: Seat) -> Option<PriorityPlay> {
        if !self.main_with_priority_for(seat) {
            return None;
        }
        let player = self.player(seat);
        let staff = player.battlefield.iter().find(|b| {
            b.card.name == "Staff of Domination" && self.nonmana_activation_allowed(&b.card)
        })?;
        let worker = player
            .battlefield
            .iter()
            .filter(|b| {
                b.card.dynamic_mana == Some(DynamicMana::RevealHandArtifacts)
                    && player.mana_ability_allowed(&b.card)
                    && (!b.summoning_sick || b.has_haste())
            })
            .min_by_key(|b| b.tapped)?;
        let draw = staff.card.draw_ability?;
        let reference = |id| PermanentRef {
            controller: seat,
            id,
        };
        let source = reference(staff.id);
        let activation = |ability| Activation {
            card: staff.card.name,
            description: ability,
        };
        let untap = |target: Option<PermanentRef>| {
            let (index, rule) =
                staff
                    .card
                    .board_abilities
                    .iter()
                    .enumerate()
                    .find(|(_, rule)| {
                        if target.is_some() {
                            rule.effect == board_ability::Effect::Untap
                                && rule.target_count == 1
                                && rule.filter.kind == "Creature"
                        } else {
                            rule.untaps_its_source()
                        }
                    })?;
            if self.prevent_runaway_activation(seat, activation(rule.description)) {
                return None;
            }
            let target = match target {
                Some(target) => {
                    let body = self.permanent_by_ref(target)?;
                    if !body.permanent_targetable_from(seat, target.controller, staff.card.colors) {
                        return None;
                    }
                    board_ability::Targets::One(target)
                }
                None => board_ability::Targets::All,
            };
            self.board_payment(source, index)?;
            Some(PriorityPlay::BoardAbility(board_ability::Play {
                source,
                ability: index,
                targets: target,
            }))
        };
        let output = player.artifact_reveal_mana(None).amount;
        if output < 6
            || (staff.card.has_type("Creature") && staff.summoning_sick && !staff.has_haste())
        {
            return None;
        }
        let ballista = player
            .hand
            .iter()
            .position(|c| c.name == "Walking Ballista")
            .and_then(|index| {
                let from = CastFrom::Hand(index);
                if self.ai_failed_to_cast(from) {
                    return None;
                }
                let life = self
                    .opponents(seat)
                    .filter(|&other| {
                        !self.loss_prevented(other)
                            && self.damage_target_legal(seat, Target::Player(other), 0)
                    })
                    .filter_map(|other| u16::try_from(self.player(other).life).ok())
                    .filter(|&life| (1..=80).contains(&life))
                    .min()?;
                Some((from, life))
            });
        if let Some((from, life)) = ballista
            && self.can_pay_ai_spell(seat, from, Target::None, life)
        {
            return Some(PriorityPlay::Cast(from, Target::None));
        }
        let draw_key = Activation::from_script(staff.card.name, staff.card.script, "Draw")?;
        let should_draw = self.can_draw(seat)
            && player.library.len() > 1
            && player.hand.len() < 7
            && !self.prevent_runaway_activation(seat, draw_key);
        if ballista.is_none() && !should_draw {
            return None;
        }
        // Keep enough in the pool to untap both permanents after a draw.
        if !staff.tapped
            && should_draw
            && player.mana_pool.len() >= draw.cost.remaining() as usize + 4
        {
            return Some(PriorityPlay::ManaLoop(Play::StaffDraw { source: staff.id }));
        }
        if !worker.tapped {
            let key = Activation::from_script(worker.card.name, worker.card.script, "Reveal")?;
            return (!self.ai_activation_limit_reached(seat, key, 100)).then_some(
                PriorityPlay::ManaLoop(Play::TapArtifactReveal { source: worker.id }),
            );
        }
        if staff.tapped {
            untap(None)
        } else {
            untap(Some(reference(worker.id)))
        }
    }

    pub(crate) fn monolith_mana_play(&self, seat: Seat) -> Option<PriorityPlay> {
        if !self.is_player_turn(seat) || !matches!(self.phase, Phase::Main1 | Phase::Main2) {
            return None;
        }
        let player = self.player(seat);
        let hand = player
            .hand
            .iter()
            .position(|card| card.name == "Walking Ballista")?;
        let opponent = self.opponents(seat).find(|&who| {
            !self.loss_prevented(who) && self.damage_target_legal(seat, Target::Player(who), 0)
        })?;
        let life = u16::try_from(self.player(opponent).life)
            .ok()
            .filter(|n| (1..=100).contains(n))?;
        let from = CastFrom::Hand(hand);
        if self.ai_failed_to_cast(from) {
            return None;
        }
        player
            .battlefield
            .iter()
            .filter(|rock| {
                MONOLITHS.contains(&rock.card.name)
                    && player.mana_ability_allowed(&rock.card)
                    && !rock.card.intrinsic_abilities_removed
            })
            .find_map(|rock| {
                let source = PermanentRef {
                    controller: seat,
                    id: rock.id,
                };
                let tap = PriorityPlay::ManaLoop(Play::TapMonolith { source: rock.id });
                if let Some(item) = self.stack.last() {
                    return (rock.can_pay_tap_cost()
                        && matches!(item, StackItem::BoardAbility(p) if p.untaps(source)))
                    .then_some(tap);
                }
                let (ability, rule) = rock
                    .card
                    .board_abilities
                    .iter()
                    .enumerate()
                    .find(|(_, rule)| rule.untaps_its_source())?;
                let cost = rock.adjusted_activation_mana(rule.mana, 0).0;
                let untap = cost.generic_component();
                if u32::from(untap) != cost.remaining() {
                    return None;
                }
                let seed = if untap < 3 {
                    untap
                } else {
                    let copy = player
                        .battlefield
                        .iter()
                        .filter(|b| !b.card.intrinsic_abilities_removed)
                        .filter_map(|b| b.card.copy_activation.as_deref())
                        .filter(|cost| u32::from(cost.generic_component()) == cost.remaining())
                        .map(|cost| cost.generic_component())
                        .min()?;
                    let total = untap.saturating_add(copy);
                    if total >= 6 {
                        return None;
                    }
                    total
                };
                if self.ai_x_for(seat, from, Target::None) >= life {
                    return Some(PriorityPlay::Cast(from, Target::None));
                }
                let key = Activation {
                    card: rock.card.name,
                    description: rule.description,
                };
                if self.ai_activation_limit_reached(seat, key, 220)
                    || player
                        .pay_ability(ManaCost::generic(seed), 0, Restrictions::default())
                        .is_none()
                {
                    return None;
                }
                if rock.tapped {
                    self.board_payment(source, ability)?;
                    Some(PriorityPlay::ManaLoop(Play::Untap(board_ability::Play {
                        source,
                        ability,
                        targets: board_ability::Targets::All,
                    })))
                } else {
                    rock.can_pay_tap_cost().then_some(tap)
                }
            })
    }

    pub(crate) fn sliver_echoes_play(&self, seat: Seat) -> Option<PriorityPlay> {
        if !self.main_with_priority_for(seat) && !self.end_step_before_untap(seat) {
            return None;
        }
        let board = &self.player(seat).battlefield;
        let queen = board
            .iter()
            .find(|b| b.card.name == "Sliver Queen" && b.card.tap_tokens.is_some())?;
        if !board.iter().any(|b| {
            b.card.entry_triggers().any(|trigger| {
                matches!(
                    trigger.action,
                    super::EntryAction::ManaForSharedCreatureTypes
                )
            })
        }) {
            return None;
        }
        let target = self
            .opponents(seat)
            .map(|opponent| {
                let defender = self.player(opponent);
                let blockers = defender
                    .battlefield
                    .iter()
                    .filter(|b| b.card.has_type("Creature") && !b.tapped)
                    .count();
                usize::try_from(defender.life)
                    .unwrap_or_default()
                    .saturating_add(blockers)
            })
            .max()?
            .clamp(1, SLIVER_ACTIVATIONS_PER_TURN as usize);
        let tokens = board
            .iter()
            .filter(|b| b.card.is_token && b.card.has_type("Sliver"))
            .count();
        let key = Activation::from_script(queen.card.name, queen.card.script, "Token")?;
        (tokens < target
            && !self.ai_activation_limit_reached(seat, key, SLIVER_ACTIVATIONS_PER_TURN)
            && self.can_activate_tokens(seat, queen.id))
        .then_some(PriorityPlay::ManaLoop(Play::CreateSliver {
            source: queen.id,
        }))
    }

    fn high_tide_active(&self) -> bool {
        self.players.iter().any(|p| {
            p.command_zone.iter().any(|c| {
                matches!(
                    c.player_effect,
                    Some(super::player_effect::PlayerEffect::BonusLandMana(_))
                ) && c.effect_source.is_some_and(|(name, _)| name == "High Tide")
            })
        })
    }
    pub fn holds_high_tide_piece(&self, seat: Seat, source: CastFrom) -> bool {
        let p = self.player(seat);
        let CastFrom::Hand(index) = source else {
            return false;
        };
        if !p
            .hand
            .get(index)
            .is_some_and(|c| matches!(c.name, "High Tide" | "Stroke of Genius"))
            || self.high_tide_active()
        {
            return false;
        }
        let in_hand = |name| p.hand.iter().any(|c| c.name == name);
        in_hand("High Tide")
            && in_hand("Stroke of Genius")
            && (in_hand("Palinchron") || p.battlefield.iter().any(|b| b.card.name == "Palinchron"))
            && p.untapped_islands().count() < ISLANDS_NEEDED
    }

    pub fn high_tide_play(&self, seat: Seat) -> Option<PriorityPlay> {
        let p = self.player(seat);
        if self.active != seat || !self.main_with_priority() {
            return None;
        }
        let hand = |name| {
            p.hand
                .iter()
                .position(|c| c.name == name)
                .map(CastFrom::Hand)
        };
        let stroke = hand("Stroke of Genius")?;
        let recast = hand("Palinchron");
        let body = p.battlefield.iter().find(|b| b.card.name == "Palinchron");
        let opponent = seat.opponent();
        let other = self.player(opponent);
        let target = Target::Player(opponent);
        if body.is_none() && recast.is_none()
            || other.life <= 0
            || other.library.is_empty()
            || !self.can_draw(opponent)
            || self.loss_prevented(opponent)
            || other
                .battlefield
                .iter()
                .any(|b| b.card.name == "Laboratory Maniac")
            || !self.valid_target(seat, stroke.card_in(self, seat)?, target)
        {
            return None;
        }
        let cast = |source, target| {
            (!self.ai_failed_to_cast(source) && self.payment_from(source, target).is_ok())
                .then_some(PriorityPlay::Cast(source, target))
        };
        if !self.high_tide_active() {
            if p.untapped_islands().count() < ISLANDS_NEEDED {
                return None;
            }
            return cast(hand("High Tide")?, Target::None);
        }
        if p.mana_pool.len() >= other.library.len().saturating_add(3)
            && usize::from(self.ai_x(stroke, target)) >= other.library.len()
            && let Some(play) = cast(stroke, target)
        {
            return Some(play);
        }
        for b in p.untapped_islands().filter(|b| b.can_pay_tap_cost()) {
            let colors = p
                .effective_abilities(&b.card)
                .filter(|a| {
                    a.taps
                        && a.sacrifice == crate::mana::SacrificeCost::None
                        && a.can_pay_counters(b)
                })
                .fold(0, |mask, a| mask | a.colors);
            if let Some(color) = [
                Color::White,
                Color::Blue,
                Color::Black,
                Color::Red,
                Color::Green,
                Color::Colorless,
            ]
            .into_iter()
            .find(|&c| {
                colors & (1 << c as u8) != 0
                    && !self.ai_activation_limit_reached(
                        seat,
                        island_activation(b.card.name, c),
                        300,
                    )
            }) {
                return Some(PriorityPlay::ManaLoop(Play::TapIsland {
                    source: b.id,
                    color,
                }));
            }
        }
        if let Some(b) = body {
            let ability = b.card.board_abilities.iter().position(|a| {
                a.effect == board_ability::Effect::ReturnToHand && a.filter.self_only
            })?;
            let source = PermanentRef {
                controller: seat,
                id: b.id,
            };
            let key = Activation {
                card: b.card.name,
                description: b.card.board_abilities[ability].description,
            };
            if p.mana_pool.len() < 9 || self.prevent_runaway_activation(seat, key) {
                return None;
            }
            let (_, payment) = self.board_payment(source, ability)?;
            return self
                .approves_ability_payment(seat, &b.card, &payment)
                .then_some(PriorityPlay::BoardAbility(board_ability::Play {
                    source,
                    ability,
                    targets: board_ability::Targets::All,
                }));
        }
        if p.mana_pool.len() < 5 {
            return None;
        }
        cast(recast?, Target::None)
    }

    pub fn freed_tender_play(&self, seat: Seat) -> Option<PriorityPlay> {
        let player = self.player(seat);
        if !player.has_auras || !self.main_with_priority() || self.active != seat {
            return None;
        }
        let life = self.player(seat.opponent()).life;
        if life <= 0 {
            return None;
        }
        let named = |name| player.battlefield.iter().find(|b| b.card.name == name);
        let freed = named("Freed from the Real")?;
        let tender = named("Bloom Tender")?;
        if freed.enchanted
            != Some(PermanentRef {
                controller: seat,
                id: tender.id,
            })
        {
            return None;
        }
        if let Some(b) = named("Walking Ballista")
            && b.plus_one_counters > 0
        {
            let target = Target::Player(seat.opponent());
            let key = Activation::from_script(b.card.name, b.card.script, "DealDamage")?;
            return (b.card.counter_damage.is_some()
                && self.damage_target_legal(seat, target, b.card.colors)
                && !self.ai_activation_limit_reached(seat, key, 300))
            .then_some(PriorityPlay::CounterDamage {
                source: b.id,
                target,
            });
        }
        let hand = player
            .hand
            .iter()
            .position(|c| c.name == "Walking Ballista")?;
        let needed = life.saturating_mul(2).saturating_add(2).min(80) as usize;
        if player.mana_pool.len() >= needed {
            let from = CastFrom::Hand(hand);
            return (self.ai_x(from, Target::None) > 0)
                .then_some(PriorityPlay::Cast(from, Target::None));
        }
        let action = if tender.tapped {
            let ability =
                freed.card.board_abilities.iter().position(|a| {
                    a.effect == board_ability::Effect::TapEnchanted { tapped: false }
                })?;
            let source = PermanentRef {
                controller: seat,
                id: freed.id,
            };
            let key = Activation {
                card: freed.card.name,
                description: freed.card.board_abilities[ability].description,
            };
            let (_, payment) = self.board_payment(source, ability)?;
            if self.ai_activation_limit_reached(seat, key, 300)
                || !self.approves_ability_payment(seat, &freed.card, &payment)
            {
                return None;
            }
            Play::Untap(board_ability::Play {
                source,
                ability,
                targets: board_ability::Targets::All,
            })
        } else {
            let key = Activation::from_script(tender.card.name, tender.card.script, "Mana")?;
            if !tender.can_pay_tap_cost() || self.ai_activation_limit_reached(seat, key, 300) {
                return None;
            }
            let ability = tender
                .card
                .mana_filters
                .iter()
                .position(|f| matches!(f.output, ManaOutput::EachControlledColor(_)))?;
            Play::Produce {
                source: tender.id,
                ability,
            }
        };
        Some(PriorityPlay::ManaLoop(action))
    }

    pub(crate) fn counter_untap_mana_play(&self, seat: Seat) -> Option<PriorityPlay> {
        if !self.main_with_priority_for(seat) {
            return None;
        }
        let player = self.player(seat);
        let hand = player
            .hand
            .iter()
            .position(|c| c.name == "Walking Ballista");
        let ballista = player
            .battlefield
            .iter()
            .find(|b| b.card.name == "Walking Ballista" && b.card.counter_damage.is_some());
        if hand.is_none() && ballista.is_none() {
            return None;
        }
        let opponent = self.opponents(seat).find(|&opponent| {
            self.player(opponent).life > 0
                && !self.loss_prevented(opponent)
                && self.damage_target_legal(seat, Target::Player(opponent), 0)
        })?;
        let life = u16::try_from(self.player(opponent).life).ok()?;
        if let Some(b) = ballista.filter(|b| b.plus_one_counters >= life) {
            let key = Activation::from_script(b.card.name, b.card.script, "DealDamage")?;
            return (self.damage_target_legal(seat, Target::Player(opponent), b.card.colors)
                && !self.ai_activation_limit_reached(seat, key, 300))
            .then_some(PriorityPlay::CounterDamage {
                source: b.id,
                target: Target::Player(opponent),
            });
        }
        let from = CastFrom::Hand(hand?);
        if self.ai_failed_to_cast(from) || life > 150 {
            return None;
        }
        for b in &player.battlefield {
            let Some(color) = tap_creature_color(player, b) else {
                continue;
            };
            let Some((ability, rule, kind, count)) = b
                .card
                .board_abilities
                .iter()
                .enumerate()
                .find_map(|(i, rule)| {
                    let (kind, count) = rule.counter_cost_to_untap()?;
                    Some((i, rule, kind, count))
                })
            else {
                continue;
            };
            if !self.can_place_counter_cost(seat, b, kind)
                || self.stat_counter_delta(seat, b, kind, count, false) != 0
                || !b.can_use_tap_symbol()
            {
                continue;
            }
            if player.mana_pool.len() >= usize::from(life) * 2
                && self.ai_x_for(seat, from, Target::None) >= life
            {
                return Some(PriorityPlay::Cast(from, Target::None));
            }
            let source = PermanentRef {
                controller: seat,
                id: b.id,
            };
            if b.tapped {
                let key = Activation {
                    card: b.card.name,
                    description: rule.description,
                };
                if self.ai_activation_limit_reached(seat, key, 300)
                    || self.board_payment(source, ability).is_none()
                {
                    continue;
                }
                return Some(PriorityPlay::ManaLoop(Play::Untap(board_ability::Play {
                    source,
                    ability,
                    targets: board_ability::Targets::All,
                })));
            }
            let key = Activation::from_script(b.card.name, b.card.script, "Mana")?;
            if !self.ai_activation_limit_reached(seat, key, 300) {
                return Some(PriorityPlay::ManaLoop(Play::TapCreature {
                    source: b.id,
                    color,
                }));
            }
        }
        None
    }

    pub(crate) fn apply_mana_loop(&mut self, seat: Seat, play: Play) -> Result<(), &'static str> {
        let key = match play {
            Play::CastBallista { hand, x } => {
                return self.cast_with_priority(seat, CastFrom::Hand(hand), Target::None, x);
            }
            Play::CreateSliver { source } => {
                let host = self
                    .player(seat)
                    .battlefield
                    .iter()
                    .find(|body| body.id == source && body.card.name == "Sliver Queen")
                    .ok_or("missing Sliver Queen")?;
                let key = Activation::from_script(host.card.name, host.card.script, "Token")
                    .ok_or("missing token ability")?;
                if self.ai_activation_limit_reached(seat, key, SLIVER_ACTIVATIONS_PER_TURN) {
                    return Err("AI activation limit reached");
                }
                self.activate_tokens(seat, source)?;
                key
            }
            Play::TapIsland { source, color } => {
                let b = self
                    .player(seat)
                    .battlefield
                    .iter()
                    .find(|b| b.id == source && b.card.has_type("Island") && b.can_pay_tap_cost())
                    .ok_or("unavailable Island")?;
                let key = island_activation(b.card.name, color);
                if self.ai_activation_limit_reached(seat, key, 300) {
                    return Err("AI activation limit reached");
                }
                self.activate_mana(seat, source, color, None)?;
                key
            }
            Play::TapCreature { source, color } => {
                let player = self.player(seat);
                let host = player
                    .battlefield
                    .iter()
                    .find(|b| b.id == source)
                    .ok_or("missing mana creature")?;
                let key = Activation::from_script(host.card.name, host.card.script, "Mana")
                    .ok_or("missing mana ability")?;
                if tap_creature_color(player, host) != Some(color)
                    || self.ai_activation_limit_reached(seat, key, 300)
                {
                    return Err("unavailable mana activation");
                }
                self.activate_mana(seat, source, color, None)?;
                key
            }
            Play::TapMonolith { source } => {
                let host = self
                    .player(seat)
                    .battlefield
                    .iter()
                    .find(|b| b.id == source && MONOLITHS.contains(&b.card.name))
                    .ok_or("missing Monolith")?;
                let key = Activation::from_script(host.card.name, host.card.script, "Mana")
                    .ok_or("missing mana ability")?;
                if self.ai_activation_limit_reached(seat, key, 300) {
                    return Err("AI activation limit reached");
                }
                self.activate_mana(seat, source, Color::Colorless, None)?;
                key
            }
            Play::TapArtifactReveal { source } => {
                let host = self
                    .permanent_by_ref(PermanentRef {
                        controller: seat,
                        id: source,
                    })
                    .filter(|b| b.card.dynamic_mana == Some(DynamicMana::RevealHandArtifacts))
                    .ok_or("missing artifact reveal mana ability")?;
                let key = Activation::from_script(host.card.name, host.card.script, "Reveal")
                    .ok_or("missing artifact reveal mana ability")?;
                if self.ai_activation_limit_reached(seat, key, 100) {
                    return Err("AI activation limit reached");
                }
                self.activate_mana(seat, source, Color::Colorless, None)?;
                key
            }
            Play::StaffDraw { source } => {
                let host = self
                    .permanent_by_ref(PermanentRef {
                        controller: seat,
                        id: source,
                    })
                    .filter(|b| b.card.name == "Staff of Domination")
                    .ok_or("missing Staff of Domination")?;
                let key = Activation::from_script(host.card.name, host.card.script, "Draw")
                    .ok_or("missing Staff draw ability")?;
                if self.prevent_runaway_activation(seat, key) {
                    return Err("AI activation limit reached");
                }
                self.activate_draw(seat, source)?;
                key
            }
            Play::Untap(p) => {
                let host = self
                    .permanent_by_ref(p.source)
                    .ok_or("missing untap source")?;
                let ability = host
                    .card
                    .board_abilities
                    .get(p.ability)
                    .ok_or("missing untap ability")?;
                if p.source.controller != seat
                    || ability.effect != (board_ability::Effect::TapEnchanted { tapped: false })
                        && ability.counter_cost_to_untap().is_none()
                        && !(MONOLITHS.contains(&host.card.name) && ability.untaps_its_source())
                {
                    return Err("invalid source for the mana loop's untap");
                }
                let key = Activation {
                    card: host.card.name,
                    description: ability.description,
                };
                if self.ai_activation_limit_reached(seat, key, 300) {
                    return Err("AI activation limit reached");
                }
                self.activate_board_ability(p)?;
                key
            }
            Play::Produce { source, ability } => {
                let p = self.player(seat);
                let host = p
                    .battlefield
                    .iter()
                    .find(|b| b.id == source)
                    .ok_or("missing mana source")?;
                let filter = host
                    .card
                    .mana_filters
                    .get(ability)
                    .ok_or("missing mana ability")?;
                let key = Activation::from_script(host.card.name, host.card.script, "Mana")
                    .ok_or("missing mana ability")?;
                if !matches!(filter.output, ManaOutput::EachControlledColor(_))
                    || self.ai_activation_limit_reached(seat, key, 300)
                {
                    return Err("unavailable mana activation");
                }
                let mask = p.permanent_colors();
                let colors: Vec<_> = [
                    Color::White,
                    Color::Blue,
                    Color::Black,
                    Color::Red,
                    Color::Green,
                ]
                .into_iter()
                .filter(|&c| mask & (1 << c as u8) != 0)
                .collect();
                self.activate_mana_filter(seat, source, ability, &colors)?;
                key
            }
        };
        self.note_ai_activation(seat, key);
        Ok(())
    }
}

fn tap_creature_color(player: &super::Player, body: &super::InPlay) -> Option<Color> {
    if !body.card.has_type("Creature") || !player.mana_ability_allowed(&body.card) {
        return None;
    }
    let mask = player
        .effective_abilities(&body.card)
        .find(|&ability| ability == PermanentMana::tap(ability.colors))?
        .colors;
    [
        Color::White,
        Color::Blue,
        Color::Black,
        Color::Red,
        Color::Green,
        Color::Colorless,
    ]
    .into_iter()
    .find(|&color| mask & (1 << color as u8) != 0)
}

fn island_activation(name: &str, color: Color) -> Activation<'_> {
    let description = [
        "Add {W}.", "Add {U}.", "Add {B}.", "Add {R}.", "Add {G}.", "Add {C}.",
    ];
    Activation {
        card: name,
        description: description[color as usize],
    }
}
