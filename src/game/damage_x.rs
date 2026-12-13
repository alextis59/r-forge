//! Activated X damage paid with mana, tapping the source, and sacrificing it.
use super::{Game, Outcome, PaymentPlan, Seat, StackItem, Target};
use crate::mana::ManaCost;

impl Game<'_> {
    fn damage_x_sources(&self, seat: Seat, source: u64) -> Option<(ManaCost, usize)> {
        if self.outcome != Outcome::InProgress {
            return None;
        }
        let p = self.player(seat);
        let (i, host) = p
            .battlefield
            .iter()
            .enumerate()
            .find(|(_, b)| b.id == source && self.nonmana_activation_allowed(&b.card))?;
        if !host.can_be_sacrificed() || host.tapped || host.summoning_sick && !host.has_haste() {
            return None;
        }
        Some((host.card.sacrifice_damage_x?, i))
    }
    pub fn damage_x_plan(&self, seat: Seat, source: u64) -> Option<(u16, Target)> {
        let (cost, index) = self.damage_x_sources(seat, source)?;
        let p = self.player(seat);
        let excludes = [index];
        let limits = super::Restrictions::exclude(&excludes);
        p.pay_source_ability(source, cost, 0, limits)?;
        let max = p.max_payable_x(|x| {
            p.pay_source_ability(
                source,
                cost,
                u32::from(x) * u32::from(cost.x_symbols),
                limits,
            )
            .is_some()
        });
        let max = usize::from(max);
        let opp = seat.opponent();
        let opponent = self.player(opp);
        if let Ok(life) = u16::try_from(opponent.life)
            && life > 0
            && usize::from(life) <= max
        {
            return Some((life, Target::Player(opp)));
        }
        opponent
            .battlefield
            .iter()
            .filter(|b| {
                b.targetable_from(seat, opp, p.battlefield[index].card.colors)
                    && !b.has_indestructible()
            })
            .filter_map(|b| {
                let (_, toughness) = b.power_toughness()?;
                let need = u32::from(toughness).saturating_sub(b.marked_damage()) as u16;
                let value = crate::state_evaluator::creature(b)?;
                (need > 0 && usize::from(need) <= max).then_some((value, need, b.id))
            })
            .max_by_key(|&(value, _, id)| (value, std::cmp::Reverse(id)))
            .map(|(_, need, id)| {
                (
                    need,
                    Target::Creature {
                        controller: opp,
                        id,
                    },
                )
            })
    }
    pub fn discover_damage_x(&self, seat: Seat, source: u64) -> Option<(u16, Target)> {
        let (x, target) = self.damage_x_plan(seat, source)?;
        let host = self
            .player(seat)
            .battlefield
            .iter()
            .find(|b| b.id == source)?;
        let cost = host.card.sacrifice_damage_x?;
        self.spares_mana(
            seat,
            cost.remaining() + u32::from(x) * u32::from(cost.x_symbols),
        )
        .then_some((x, target))
    }
    pub(crate) fn damage_x_plays(
        &self,
        seat: Seat,
    ) -> impl Iterator<Item = (u64, u16, Target)> + '_ {
        self.player(seat)
            .battlefield
            .iter()
            .filter(|b| b.card.sacrifice_damage_x.is_some())
            .filter_map(move |b| {
                self.discover_damage_x(seat, b.id)
                    .map(|(x, t)| (b.id, x, t))
            })
    }
    pub fn activate_damage_x(
        &mut self,
        seat: Seat,
        source: u64,
        x: u16,
        target: Target,
    ) -> Result<(), &'static str> {
        let (cost, index) = self
            .damage_x_sources(seat, source)
            .ok_or("unavailable damage source")?;
        let colors = self.player(seat).battlefield[index].card.colors;
        if !self.damage_target_legal(seat, target, colors) {
            return Err("invalid damage target");
        }
        let mana = self
            .player(seat)
            .pay_source_ability(
                source,
                cost,
                u32::from(x) * u32::from(cost.x_symbols),
                super::Restrictions::exclude(&[index]),
            )
            .ok_or("cannot pay damage ability")?;
        self.spend_mana_sources(seat, mana);
        let p = self.player_mut(seat);
        let i = p.battlefield.iter().position(|b| b.id == source).unwrap();
        let body = p.battlefield.remove(i);
        let damage = super::damage::DamageSource::permanent(seat, &body);
        self.leave_battlefield(seat, body, super::Destination::Graveyard);
        self.stack
            .activate(seat, StackItem::Damage(target, x, damage));
        self.check_losses();
        Ok(())
    }
}

impl Game<'_> {
    pub(super) fn damage_targets(
        &self,
        seat: Seat,
        colors: u8,
    ) -> impl Iterator<Item = Target> + '_ {
        self.seat_order_from(seat)
            .skip(1)
            .chain(std::iter::once(seat))
            .filter(|&controller| {
                self.player_result(controller) == Some(super::PlayerResult::Playing)
            })
            .flat_map(move |controller| {
                std::iter::once(Target::Player(controller)).chain(
                    self.player(controller)
                        .battlefield
                        .iter()
                        .map(move |b| Target::Creature {
                            controller,
                            id: b.id,
                        }),
                )
            })
            .filter(move |&target| self.damage_target_legal(seat, target, colors))
    }

    pub fn activate_counter_damage(
        &mut self,
        seat: Seat,
        source: u64,
        target: Target,
    ) -> Result<(), &'static str> {
        if self.outcome != Outcome::InProgress {
            return Err("game over");
        }
        let (i, body) = self
            .player(seat)
            .battlefield
            .iter()
            .enumerate()
            .find(|(_, b)| b.id == source && self.nonmana_activation_allowed(&b.card))
            .ok_or("missing damage source")?;
        let amount = body
            .card
            .counter_damage
            .ok_or("no counter damage ability")?;
        if body.plus_one_counters == 0 || !self.damage_target_legal(seat, target, body.card.colors)
        {
            return Err("unavailable counter or damage target");
        }
        let damage = super::damage::DamageSource::permanent(seat, body);
        let payment = self
            .counter_damage_payment(seat, i)
            .ok_or("cannot pay counter damage surcharge")?;
        self.spend_mana_sources(seat, payment);
        self.player_mut(seat)
            .battlefield
            .iter_mut()
            .find(|b| b.id == source)
            .expect("reserved damage source")
            .plus_one_counters -= 1;
        self.stack
            .activate(seat, StackItem::Damage(target, amount, damage));
        self.check_losses();
        Ok(())
    }

    fn counter_damage_payment(&self, seat: Seat, index: usize) -> Option<PaymentPlan> {
        self.player(seat).pay_activation_surcharge(
            index,
            super::Restrictions {
                no_sacrifice: &[index],
                reserved_counters: Some((index, super::StatCounter::Plus, 1)),
                ..Default::default()
            },
        )
    }

    pub(crate) fn counter_damage_plays(
        &self,
        seat: Seat,
    ) -> impl Iterator<Item = (u64, super::card_identity::CardId, Target)> + '_ {
        self.player(seat)
            .battlefield
            .iter()
            .enumerate()
            .filter(move |(index, b)| {
                self.nonmana_activation_allowed(&b.card)
                    && b.plus_one_counters > 0
                    && b.card.counter_damage.is_some()
                    && self.counter_damage_payment(seat, *index).is_some()
            })
            .filter_map(|(_, b)| Some((b, b.card.game_id?)))
            .flat_map(move |(b, id)| {
                self.damage_targets(seat, b.card.colors)
                    .map(move |t| (b.id, id, t))
            })
    }

    fn lethal_counter_damage(&self, seat: Seat) -> Option<(u64, Target)> {
        let opponent = seat.opponent();
        let target = Target::Player(opponent);
        let shooters = self.player(seat).battlefield.iter().filter(|b| {
            self.nonmana_activation_allowed(&b.card)
                && b.plus_one_counters > 0
                && b.card.counter_damage.is_some()
                && self.damage_target_legal(seat, target, b.card.colors)
        });
        let available: u64 = shooters
            .clone()
            .map(|b| u64::from(b.plus_one_counters) * u64::from(b.card.counter_damage.unwrap()))
            .sum();
        let life = self.player(opponent).life;
        if life <= 0 || available < life as u64 || self.loss_prevented(opponent) {
            return None;
        }
        // Prevention, redirection or the death of a shooter can interrupt a seemingly lethal sequence.
        let mut trial = self.clone();
        let mut first = None;
        for body in shooters {
            for _ in 0..body.plus_one_counters {
                let depth = trial.stack_size();
                if trial
                    .activate_counter_damage(seat, body.id, target)
                    .is_err()
                {
                    break;
                }
                first.get_or_insert((body.id, target));
                while trial.outcome == Outcome::InProgress && trial.stack_size() > depth {
                    trial.resolve_top().ok()?;
                }
                if trial.outcome != Outcome::InProgress {
                    return first.filter(|_| trial.outcome == Outcome::Win(seat));
                }
            }
        }
        None
    }

    pub fn heliod_ballista_play(&self, seat: Seat) -> Option<crate::duel::PriorityPlay> {
        use super::{
            board_ability::{Effect, Targets},
            depths::PermanentRef,
        };
        use crate::duel::PriorityPlay;
        if !self.player(seat).seen_conditional_characteristics
            || self.active != seat
            || !self.main_with_priority()
            || self.player(seat.opponent()).life <= 0
        {
            return None;
        }
        let board = &self.player(seat).battlefield;
        let ballista = board.iter().find(|b| b.card.name == "Walking Ballista")?;
        if ballista.plus_one_counters == 0 {
            return None;
        }
        let heliod = board
            .iter()
            .find(|b| b.card.name == "Heliod, Sun-Crowned")?;
        let shooter = PermanentRef {
            controller: seat,
            id: ballista.id,
        };
        let (host, effect, targets) = if ballista.plus_one_counters == 1 {
            (
                ballista,
                Effect::Counters(super::StatCounter::Plus, 1),
                Targets::All,
            )
        } else if ballista.lifelink_instances() == 0 {
            (heliod, Effect::GrantLifelink, Targets::One(shooter))
        } else {
            let key = super::runaway::Activation::from_script(
                ballista.card.name,
                ballista.card.script,
                "DealDamage",
            )?;
            let target = Target::Player(seat.opponent());
            return (ballista.card.counter_damage.is_some()
                && self.damage_target_legal(seat, target, ballista.card.colors)
                && !self.prevent_runaway_activation(seat, key))
            .then_some(PriorityPlay::CounterDamage {
                source: ballista.id,
                target,
            });
        };
        self.board_plays(seat)
            .into_iter()
            .find(|play| {
                play.source.id == host.id
                    && play.targets == targets
                    && host.card.board_abilities[play.ability].effect == effect
            })
            .map(PriorityPlay::BoardAbility)
    }

    pub fn undying_counter_damage(&self, seat: Seat) -> Option<(u64, Target)> {
        if self.active != seat
            || !self.main_with_priority()
            || self.player(seat.opponent()).life <= 0
        {
            return None;
        }
        let board = &self.player(seat).battlefield;
        if !board
            .iter()
            .any(|b| b.card.name == "Mikaeus, the Unhallowed")
        {
            return None;
        }
        let shooter = board.iter().find(|b| b.card.name == "Triskelion")?;
        if shooter.plus_one_counters == 0
            || !shooter.has_undying()
            || shooter.card.counter_damage.is_none()
        {
            return None;
        }
        let key = super::runaway::Activation::from_script(
            shooter.card.name,
            shooter.card.script,
            "DealDamage",
        )?;
        if self.ai_activation_limit_reached(seat, key, 300) {
            return None;
        }
        let target = if shooter.plus_one_counters > 2
            || shooter
                .marked_damage()
                .saturating_add(u32::from(shooter.plus_one_counters))
                < 2
        {
            Target::Player(seat.opponent())
        } else {
            Target::Creature {
                controller: seat,
                id: shooter.id,
            }
        };
        self.damage_target_legal(seat, target, shooter.card.colors)
            .then_some((shooter.id, target))
    }

    pub(crate) fn ai_counter_damage(
        &mut self,
        seat: Seat,
        source: u64,
        target: Target,
    ) -> Result<(), &'static str> {
        let card = &self
            .player(seat)
            .battlefield
            .iter()
            .find(|b| b.id == source)
            .ok_or("missing damage source")?
            .card;
        let key = super::runaway::Activation::from_script(card.name, card.script, "DealDamage");
        self.activate_counter_damage(seat, source, target)?;
        if let Some(key) = key {
            self.note_ai_activation(seat, key);
        }
        Ok(())
    }

    pub(crate) fn preferred_counter_damage(&self, seat: Seat) -> Option<(u64, Target)> {
        let mut plays = self.counter_damage_plays(seat).peekable();
        plays.peek()?;
        if let Some(next) = self.undying_counter_damage(seat) {
            return Some(next);
        }
        if let Some(lethal) = self.lethal_counter_damage(seat) {
            return Some(lethal);
        }
        let mut best = crate::state_evaluator::game_position(self, seat).strategic;
        let mut choice = None;
        for (source, _, target) in plays {
            if let Ok(score) =
                self.score_one_play(seat, |g| g.activate_counter_damage(seat, source, target))
                && score.strategic > best
            {
                best = score.strategic;
                choice = Some((source, target));
            }
        }
        choice
    }

    pub fn tap_damage_plays(&self, seat: Seat) -> impl Iterator<Item = (u64, Target)> + '_ {
        self.player(seat)
            .battlefield
            .iter()
            .filter(|b| {
                self.nonmana_activation_allowed(&b.card)
                    && b.card.tap_damage.is_some()
                    && b.can_pay_tap_cost()
            })
            .flat_map(move |b| {
                self.damage_targets(seat, b.card.colors)
                    .map(move |target| (b.id, target))
            })
    }
    pub(crate) fn preferred_tap_damage(&self, seat: Seat) -> Option<(u64, Target)> {
        let mut plays = self.tap_damage_plays(seat).peekable();
        plays.peek()?;
        let mut best = crate::state_evaluator::game_position(self, seat).strategic;
        let mut choice = None;
        for (source, target) in plays {
            if let Ok(score) =
                self.score_one_play(seat, |g| g.activate_damage(seat, source, target))
                && score.strategic > best
            {
                best = score.strategic;
                choice = Some((source, target));
            }
        }
        choice
    }

    /// Pay by sacrificing a creature. The damage ability and any death triggers
    /// retain their own stack entries even when the source itself was sacrificed.
    pub fn sacrifice_for_damage(
        &mut self,
        seat: Seat,
        source: u64,
        creature: u64,
        target: Target,
    ) -> Result<(), &'static str> {
        if self.outcome != Outcome::InProgress {
            return Err("game over");
        }
        let board = &self.player(seat).battlefield;
        let host = board
            .iter()
            .find(|b| b.id == source && self.nonmana_activation_allowed(&b.card))
            .ok_or("missing damage source")?;
        let amount = host
            .card
            .sacrifice_creature_damage
            .ok_or("no sacrifice damage ability")?;
        let payment = board
            .iter()
            .position(|b| {
                b.id == creature && b.power_toughness().is_some() && b.can_be_sacrificed()
            })
            .ok_or("not a controlled creature")?;
        if !self.damage_target_legal(seat, target, host.card.colors) {
            return Err("invalid damage target");
        }
        let damage = super::damage::DamageSource::permanent(seat, host);
        self.stack
            .activate(seat, StackItem::Damage(target, amount, damage));
        let body = self.player_mut(seat).battlefield.remove(payment);
        self.leave_battlefield(seat, body, super::Destination::Graveyard);
        self.check_losses();
        self.stack_pending_triggers();
        Ok(())
    }

    /// Forge's rollout guard refuses an outlet whose only legal fodder is valuable.
    pub fn sacrifice_damage_problem(&self, seat: Seat, source: u64) -> Option<&'static str> {
        let board = &self.player(seat).battlefield;
        let host = board.iter().find(|b| b.id == source)?;
        host.card.sacrifice_creature_damage?;
        let mut creatures = board
            .iter()
            .filter(|b| b.power_toughness().is_some() && b.can_be_sacrificed())
            .peekable();
        creatures.peek()?;
        creatures
            .all(super::InPlay::valuable_sacrifice)
            .then_some("valuable-sacrifice")
    }

    pub(crate) fn sacrifice_damage_plays(
        &self,
        seat: Seat,
    ) -> Vec<(super::card_identity::CardId, u64, u64, Target)> {
        let board = &self.player(seat).battlefield;
        let mut plays = Vec::new();
        for host in board.iter().filter(|b| {
            b.card.sacrifice_creature_damage.is_some() && self.nonmana_activation_allowed(&b.card)
        }) {
            let Some(card) = host.card.game_id else {
                continue;
            };
            let targets: Vec<_> = self.damage_targets(seat, host.card.colors).collect();
            for body in board
                .iter()
                .filter(|b| b.power_toughness().is_some() && b.can_be_sacrificed())
            {
                plays.extend(targets.iter().map(|&t| (card, host.id, body.id, t)));
            }
        }
        plays
    }

    pub(crate) fn preferred_sacrifice_damage(&self, seat: Seat) -> Option<(u64, u64, Target)> {
        let plays = self.sacrifice_damage_plays(seat);
        if plays.is_empty() {
            return None;
        }
        let mut best = if self.stack_size() == 0 {
            crate::state_evaluator::game_position(self, seat).strategic
        } else {
            crate::state_evaluator::game_position(&self.simulate_play(true, |_| Ok(())).ok()?, seat)
                .strategic
        };
        let mut pick = None;
        for (_, source, body, target) in plays {
            if let Ok(after) =
                self.simulate_play(true, |g| g.sacrifice_for_damage(seat, source, body, target))
            {
                let score = crate::state_evaluator::game_position(&after, seat).strategic;
                if score > best {
                    best = score;
                    pick = Some((source, body, target));
                }
            }
        }
        pick
    }
}
