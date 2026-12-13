//! Trigger once for the total damage a permanent received in a single event.
use super::{
    Game, InPlay, Outcome, ResolutionChoice, Seat, StackItem, StatCounter, TokenCount, TokenEffect,
    control::Visit,
    damage::{DamageSource, Group},
    depths::PermanentRef,
    entry_damage,
};
use crate::{duel::Rng, state_evaluator};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Amount {
    Fixed(u16),
    Damage,
}

impl Amount {
    fn resolve(self, damage: u16) -> u16 {
        match self {
            Self::Fixed(amount) => amount,
            Self::Damage => damage,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Effect<'a> {
    Draw(Amount),
    Life {
        amount: Amount,
        gain: bool,
        opponents: bool,
    },
    PlusCounters {
        amount: Amount,
        other_creatures: bool,
    },
    Tokens(TokenEffect<'a>, Amount),
    DealDamage {
        amount: Amount,
        all_players: bool,
    },
    TargetedDamage {
        amount: Amount,
        targets: entry_damage::Targets,
        prevent_life_gain: bool,
    },
    Untap,
    PowerDamageUnlessSacrifice,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Rule<'a> {
    pub(crate) combat: Option<bool>,
    pub(crate) optional: bool,
    pub(crate) effect: Effect<'a>,
}

impl<'a> Rule<'a> {
    pub(super) fn token_effect(self) -> Option<TokenEffect<'a>> {
        match self.effect {
            Effect::Tokens(token, _) => Some(token),
            _ => None,
        }
    }
}

#[derive(Debug)]
pub(super) struct Hit {
    recipient: PermanentRef,
    amount: u16,
    combat: bool,
}

impl Hit {
    pub(super) fn record(
        hits: &mut Vec<Self>,
        controller: Seat,
        id: u64,
        amount: u16,
        combat: bool,
    ) {
        let recipient = PermanentRef { controller, id };
        if let Some(hit) = hits
            .iter_mut()
            .find(|h| h.recipient == recipient && h.combat == combat)
        {
            hit.amount = hit.amount.saturating_add(amount);
        } else {
            hits.push(Self {
                recipient,
                amount,
                combat,
            });
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Pending<'a> {
    controller: Seat,
    source: Visit,
    pub(super) damage_source: DamageSource,
    edition: &'a str,
    amount: u16,
    source_power: u16,
    rule: Rule<'a>,
}

impl Pending<'_> {
    pub(super) fn deals_damage(self) -> bool {
        matches!(
            self.rule.effect,
            Effect::DealDamage { .. } | Effect::PowerDamageUnlessSacrifice
        )
    }

    pub(super) fn threatens(self, game: &Game, seat: Seat) -> bool {
        match self.rule.effect {
            Effect::DealDamage {
                amount,
                all_players,
            } => (all_players || seat == self.controller) && amount.resolve(self.amount) > 0,
            Effect::PowerDamageUnlessSacrifice => {
                game.opponents(self.controller)
                    .any(|opponent| opponent == seat)
                    && self.source_at_resolution(game).1 > 0
            }
            _ => false,
        }
    }

    fn opponent(self, game: &Game, rng: &mut Rng) -> Option<Seat> {
        let mut opponents = game.opponents(self.controller);
        let count = opponents.clone().count();
        match count {
            0 | 1 => opponents.next(),
            _ => opponents.nth(rng.below(count as u64) as usize),
        }
    }

    fn source_at_resolution(self, game: &Game) -> (DamageSource, u16) {
        let Some((controller, body)) = self.source.last_known_with_controller(game) else {
            return (self.damage_source, self.source_power);
        };
        let power = body.power_toughness().map_or(0, |(power, _)| power);
        (DamageSource::permanent(controller, body), power)
    }
}

fn sacrifice_candidates<'p, 'a: 'p>(
    game: &'p Game<'a>,
    player: Seat,
) -> impl Iterator<Item = &'p InPlay<'a>> {
    game.player(player).battlefield.iter().filter(|body| {
        !body.card.is_token && body.power_toughness().is_some() && body.can_be_sacrificed()
    })
}

impl<'a> Game<'a> {
    pub(super) fn queue_damage_received(&mut self, hit: Hit) {
        let controller = hit.recipient.controller;
        let Some(body) = self.permanent_by_ref(hit.recipient) else {
            return;
        };
        let Some(source) = Visit::of(body) else {
            return;
        };
        let damage_source = DamageSource::permanent(controller, body);
        let edition = body.card.edition;
        let source_power = body.power_toughness().map_or(0, |(power, _)| power);
        let copies = self.source_trigger_modifiers(&[]).count(controller, body);
        let rules = body.card.damage_received.clone();
        self.pending_triggers[controller as usize].extend(
            rules
                .iter()
                .copied()
                .filter(|rule| rule.combat.is_none_or(|combat| combat == hit.combat))
                .flat_map(|rule| {
                    let item = if let Effect::TargetedDamage {
                        amount,
                        targets,
                        prevent_life_gain,
                    } = rule.effect
                    {
                        StackItem::EntryDamage(
                            entry_damage::Pending::fixed(
                                controller,
                                damage_source,
                                targets,
                                amount.resolve(hit.amount),
                            )
                            .with_optional_choice(rule.optional)
                            .with_life_gain_restriction(prevent_life_gain),
                        )
                    } else {
                        StackItem::DamageReceived(Pending {
                            controller,
                            source,
                            damage_source,
                            edition,
                            amount: hit.amount,
                            source_power,
                            rule,
                        })
                    };
                    std::iter::repeat_n(item, copies)
                }),
        );
    }

    /// Accept or decline an optional trigger from damage just as it resolves.
    pub fn resolve_optional_damage_trigger(&mut self, accept: bool) -> Result<(), &'static str> {
        if !matches!(self.stack.last(), Some(StackItem::DamageReceived(p)) if p.rule.optional) {
            return Err("expected an optional damage trigger");
        }
        self.resolve_top_choices(ResolutionChoice::OptionalPermanentTrigger(accept), None)
    }

    /// Let the randomly chosen opponent pay with one of their eligible creatures or decline.
    pub fn resolve_damage_sacrifice_with(
        &mut self,
        choose: impl FnOnce(Seat, &[u64]) -> Option<u64>,
    ) -> Result<(), &'static str> {
        if self.outcome != Outcome::InProgress {
            return Err("game over");
        }
        let pending = match self.stack.last() {
            Some(StackItem::DamageReceived(p))
                if p.rule.effect == Effect::PowerDamageUnlessSacrifice =>
            {
                p
            }
            _ => return Err("expected damage unless an opponent sacrifices"),
        };
        if self.stack.needs_priority_trigger_order() {
            return Err("simultaneous triggers must be ordered");
        }
        let mut rng = self.rng.clone();
        let choice = if let Some(opponent) = pending.opponent(self, &mut rng) {
            let candidates: Vec<_> = sacrifice_candidates(self, opponent)
                .map(|body| body.id)
                .collect();
            let choice = choose(opponent, &candidates);
            if choice.is_some_and(|id| !candidates.contains(&id)) {
                return Err("choose an eligible nontoken creature");
            }
            choice
        } else {
            None
        };
        self.resolve_top_choices(ResolutionChoice::DamageSacrifice(choice), None)
    }

    pub(super) fn resolve_damage_received(
        &mut self,
        pending: Pending<'a>,
        choice: ResolutionChoice<'_, '_>,
    ) -> Result<(), &'static str> {
        if pending.rule.optional
            && matches!(choice, ResolutionChoice::OptionalPermanentTrigger(false))
        {
            return Ok(());
        }
        let controller = pending.controller;
        let value = |amount: Amount| amount.resolve(pending.amount);
        match pending.rule.effect {
            Effect::Draw(amount) => self.draw_cards(controller, value(amount)),
            Effect::Life {
                amount,
                gain,
                opponents,
            } => {
                let delta = if gain {
                    i32::from(value(amount))
                } else {
                    -i32::from(value(amount))
                };
                if opponents {
                    let affected: Vec<_> = self.opponents(controller).collect();
                    for seat in affected {
                        self.change_life_from_ability(seat, delta, controller);
                    }
                } else {
                    self.change_life_from_ability(controller, delta, controller);
                }
            }
            Effect::PlusCounters {
                amount,
                other_creatures: false,
            } => {
                if let Some(source) = pending.source.find(self) {
                    self.place_stat_counters(
                        controller,
                        source.controller,
                        source.id,
                        StatCounter::Plus,
                        value(amount),
                    );
                }
            }
            Effect::PlusCounters {
                amount,
                other_creatures: true,
            } => {
                let source = pending.source.find(self);
                let mut placed: Vec<_> = self
                    .player(controller)
                    .battlefield
                    .iter()
                    .filter(|body| {
                        body.power_toughness().is_some()
                            && source.is_none_or(|r| r.controller != controller || r.id != body.id)
                    })
                    .map(|body| (body.id, value(amount)))
                    .collect();
                for (id, count) in &mut placed {
                    *count = self.apply_stat_counters(controller, *id, StatCounter::Plus, *count);
                }
                self.observe_placed_plus_counters(controller, controller, &placed);
            }
            Effect::Tokens(mut tokens, amount) => {
                tokens.count = TokenCount::Fixed(value(amount));
                self.make_tokens(controller, pending.edition, tokens, 0)?;
            }
            Effect::DealDamage {
                amount,
                all_players,
            } => {
                let (source, _) = pending.source_at_resolution(self);
                if all_players {
                    self.damage_group(value(amount), None, Group::Players, source);
                } else {
                    self.deal_damage(controller.into(), value(amount), true, source);
                }
            }
            Effect::TargetedDamage { .. } => {
                unreachable!("targeted damage uses the damage stack item")
            }
            Effect::Untap => {
                if let Some(target) = pending.source.find(self)
                    && let Some(body) = self.players[target.controller as usize]
                        .battlefield
                        .iter_mut()
                        .find(|b| b.id == target.id)
                {
                    body.set_tapped(false, &mut self.events);
                }
            }
            Effect::PowerDamageUnlessSacrifice => {
                self.resolve_power_damage_unless_sacrifice(pending, choice)
            }
        }
        Ok(())
    }

    fn resolve_power_damage_unless_sacrifice(
        &mut self,
        pending: Pending<'a>,
        choice: ResolutionChoice<'_, '_>,
    ) {
        let mut rng = self.rng.clone();
        let opponent = pending.opponent(self, &mut rng);
        self.rng = rng;
        let Some(opponent) = opponent else { return };
        let (source, power) = pending.source_at_resolution(self);
        let sacrifice = match choice {
            ResolutionChoice::DamageSacrifice(id) => id,
            _ => self.preferred_damage_sacrifice(opponent, power, source),
        };
        if !sacrifice.is_some_and(|id| self.sacrifice_permanent_id(opponent, id)) {
            self.deal_damage(opponent.into(), power, true, source);
        }
    }

    fn preferred_damage_sacrifice(
        &self,
        opponent: Seat,
        power: u16,
        source: DamageSource,
    ) -> Option<u64> {
        if self.player(opponent).life_total_frozen() || self.loss_prevented(opponent) {
            return None;
        }
        let damage = self.preview_damage_to(opponent.into(), power, source);
        let near_lethal = i64::from(self.player(opponent).life) * 2 < i64::from(damage) * 3;
        let defaults = crate::ai_profile::defaults();
        let low_cost = defaults["SACRIFICE_DEFAULT_PREF_MIN_CMC"]
            .parse::<u32>()
            .unwrap();
        let high_cost = defaults["SACRIFICE_DEFAULT_PREF_MAX_CMC"]
            .parse::<u32>()
            .unwrap();
        let max_value = defaults["SACRIFICE_DEFAULT_PREF_MAX_CREATURE_EVAL"]
            .parse::<i64>()
            .unwrap();
        let use_default = defaults["SACRIFICE_DEFAULT_PREF_ENABLE"] == "true";
        let options = sacrifice_candidates(self, opponent);
        if near_lethal {
            return state_evaluator::choose_fodder(options).map(|body| body.id);
        }
        options
            .filter(|body| {
                body.card.marked_for_sacrifice
                    || use_default
                        && (low_cost..=high_cost).contains(&body.card.printed_mana_value())
                        && state_evaluator::creature(body).is_some_and(|value| value <= max_value)
            })
            .min_by_key(|body| {
                (
                    !body.card.marked_for_sacrifice,
                    body.card.printed_mana_value(),
                )
            })
            .map(|body| body.id)
    }
}
