//! An immediate exile and return is one resolution, but creates a new battlefield object.
use super::{
    Destination, EntryAction, Game, InPlay, Seat, StackItem, Target, control::Visit,
    counters::EntryOrigin, depths::PermanentRef,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Restriction {
    OtherPermanent,
    NonAngelCreature,
    Creature,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Rule {
    pub(crate) restriction: Restriction,
    pub(crate) bounce_once: bool,
    pub(crate) optional: bool,
    pub(crate) return_under_owner: bool,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) struct Return<'a> {
    pub(crate) under_caster: bool,
    pub(crate) tapped: bool,
    pub(crate) entry_counters: u16,
    pub(crate) follow_up: FollowUp<'a>,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) enum FollowUp<'a> {
    #[default]
    None,
    ConditionalCounters {
        valid: &'a str,
        amount: u16,
    },
    FirstStrike,
    DrawIfReturned {
        valid: &'a str,
        amount: u16,
    },
    CountersOrTap(u16),
}

#[derive(PartialEq, Clone, Debug, Default)]
pub(super) struct History {
    turn: u32,
    targets: std::collections::HashSet<(Seat, super::card_identity::CardId)>,
}
impl History {
    pub(super) fn announce(&mut self, turn: u32, trigger: Pending) {
        if trigger.accept
            && trigger.remember
            && let Some(target) = trigger.target
        {
            if self.turn != turn {
                self.targets.clear();
                self.turn = turn;
            }
            self.targets.insert((trigger.actor, target.card_id()));
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Pending {
    actor: Seat,
    source: Visit,
    colors: u8,
    rule: Rule,
    guardian: bool,
    accept: bool,
    remember: bool,
    target: Option<Visit>,
}

impl Pending {
    pub(super) fn targets(self, visit: Visit) -> bool {
        self.target == Some(visit)
    }
    fn new(actor: Seat, host: &InPlay, rule: Rule) -> Option<Self> {
        Some(Self {
            actor,
            source: Visit::of(host)?,
            colors: host.card.colors,
            rule,
            guardian: host.card.name == "Felidar Guardian",
            accept: false,
            remember: false,
            target: None,
        })
    }

    pub(super) fn combat(actor: Seat, host: &InPlay) -> Option<Self> {
        Self::new(
            actor,
            host,
            Rule {
                restriction: Restriction::Creature,
                bounce_once: false,
                optional: false,
                return_under_owner: true,
            },
        )
    }

    fn legal(self, game: &Game, target: PermanentRef) -> bool {
        let Some(body) = game.permanent_by_ref(target) else {
            return false;
        };
        let colors = self.source.source_colors(game, self.colors);
        target.controller == self.actor
            && body.permanent_targetable_from(self.actor, target.controller, colors)
            && match self.rule.restriction {
                Restriction::OtherPermanent => Visit::of(body) != Some(self.source),
                Restriction::NonAngelCreature => {
                    body.card.has_type("Creature") && !body.card.has_type("Angel")
                }
                Restriction::Creature => body.card.has_type("Creature"),
            }
    }

    pub(super) fn announce(&mut self, game: &Game) -> bool {
        if self.target.is_some() {
            return true;
        }
        let target = game
            .player(self.actor)
            .battlefield
            .iter()
            .filter(|b| {
                self.legal(
                    game,
                    PermanentRef {
                        controller: self.actor,
                        id: b.id,
                    },
                )
            })
            .max_by_key(|b| game.blink_value(*self, b).0);
        let Some((target, visit)) = target.and_then(|b| Some((b, Visit::of(b)?))) else {
            return false;
        };
        let (score, remember) = game.blink_value(*self, target);
        self.target = Some(visit);
        self.accept = !self.rule.optional
            || score > 0
                && !(self.rule.bounce_once
                    && game.blink_history.turn == game.turn
                    && game
                        .blink_history
                        .targets
                        .contains(&(self.actor, visit.card_id())));
        self.remember = remember;
        true
    }
}

impl Game<'_> {
    fn blink_value(&self, effect: Pending, body: &InPlay) -> (i64, bool) {
        if body.card.is_token {
            return (-1, false);
        }
        if effect.rule.return_under_owner
            && body.card.owner.is_some_and(|owner| owner != effect.actor)
        {
            return (-2, false);
        }
        let p = self.player(effect.actor);
        if effect.guardian && body.card.name == "Saheeli Rai" {
            let enemy = self.player(effect.actor.opponent());
            let blockers = enemy
                .battlefield
                .iter()
                .filter(|b| b.card.has_type("Creature"))
                .count();
            let cap = blockers
                .saturating_add(enemy.life.max(0) as usize)
                .saturating_add(10);
            let guardians = p
                .battlefield
                .iter()
                .filter(|b| b.card.name == "Felidar Guardian")
                .count();
            return (1000, guardians >= cap);
        }
        let target = Target::Creature {
            controller: effect.actor,
            id: body.id,
        };
        if self
            .threatened_permanent(effect.actor)
            .is_some_and(|(r, _, _)| r == target)
        {
            return (500, true);
        }
        if body.tapped
            && body.card.board_abilities.iter().any(|a| {
                a.tap_cost == super::board_ability::TapCost::Tap
                    && a.effect
                        == super::board_ability::Effect::CopyToken(
                            super::copy_tokens::CopyEffect::CopiableHasteSacrifice,
                        )
            })
        {
            return (400, true);
        }
        if body
            .card
            .entry_triggers()
            .any(|t| !matches!(t.action, EntryAction::Blink(_)))
        {
            return (
                100 + crate::state_evaluator::deploy_value(&body.card),
                false,
            );
        }
        if body.minus_one_counters > 0 || body.keywords().undying && body.plus_one_counters > 0 {
            return (crate::state_evaluator::creature(body).unwrap_or(1), true);
        }
        (0, false)
    }

    pub(super) fn blink_trigger(&self, actor: Seat, host: &InPlay, rule: Rule) -> Option<Pending> {
        let mut effect = Pending::new(actor, host, rule)?;
        effect.announce(self).then_some(effect)
    }

    pub fn choose_blink_target(&mut self, target: PermanentRef) -> Result<(), &'static str> {
        let Some(&StackItem::Blink(mut effect)) = self.stack.last() else {
            return Err("expected a blink trigger");
        };
        if !effect.legal(self, target) {
            return Err("invalid blink target");
        }
        effect.target = Some(
            Visit::of(self.permanent_by_ref(target).unwrap()).ok_or("missing target identity")?,
        );
        effect.accept = true;
        *self.stack.iter_mut().last().unwrap() = StackItem::Blink(effect);
        Ok(())
    }

    pub fn resolve_blink(&mut self, accept: bool) -> Result<(), &'static str> {
        let Some(&StackItem::Blink(effect)) = self.stack.last() else {
            return Err("expected a blink trigger");
        };
        if !accept && !effect.rule.optional {
            return Err("mandatory blink");
        }
        self.stack.pop();
        self.apply_blink(effect, Some(accept));
        self.check_state_effects();
        Ok(())
    }

    pub(super) fn apply_blink(&mut self, effect: Pending, accept: Option<bool>) {
        let Some(visit) = effect.target else {
            return;
        };
        let Some(target) = visit.find(self).filter(|&r| effect.legal(self, r)) else {
            return;
        };
        if !accept.unwrap_or(effect.accept) {
            return;
        }
        self.blink_permanents(
            effect.actor,
            [target],
            Return {
                under_caster: !effect.rule.return_under_owner,
                ..Default::default()
            },
        );
    }

    pub(super) fn blink_permanents(
        &mut self,
        caster: Seat,
        targets: impl IntoIterator<Item = PermanentRef>,
        rule: Return<'_>,
    ) {
        let targets: Vec<_> = targets.into_iter().collect();
        if targets.is_empty() {
            return;
        }
        let first = self.player_slots().map(|p| p.map_or(0, |p| p.next_exile));
        let ids: Vec<_> = targets
            .iter()
            .filter_map(|&target| self.permanent_by_ref(target))
            .flat_map(|body| {
                Visit::of(body)
                    .map(Visit::card_id)
                    .into_iter()
                    .chain(body.merged_cards().iter().filter_map(|c| c.game_id))
            })
            .collect();
        self.move_targeted_permanents(targets, Destination::Exile);
        let mut returning: [Vec<_>; Seat::MAX] = Default::default();
        for owner in self.turn_order() {
            let controller = if rule.under_caster { caster } else { owner };
            let mut i = 0;
            while i < self.player(owner).exile.len() {
                let card = &self.player(owner).exile[i];
                if card.game_id.is_some_and(|id| ids.contains(&id))
                    && card.exile_id.is_some_and(|n| n >= first[owner as usize])
                    && self.can_enter_attached(controller, card)
                {
                    returning[controller as usize].push(self.player_mut(owner).exile.remove(i));
                } else {
                    i += 1;
                }
            }
        }
        let origin = if rule.entry_counters == 0 {
            EntryOrigin::Exile
        } else {
            EntryOrigin::ExileWithCounters(rule.entry_counters)
        };
        if returning.iter().map(Vec::len).sum::<usize>() == 1 {
            let (controller, card) = Seat::ALL
                .into_iter()
                .zip(returning)
                .find_map(|(seat, mut cards)| Some((seat, cards.pop()?)))
                .expect("one card returns");
            self.enter_permanents(controller, card, rule.tapped, 1, origin);
        } else {
            self.enter_simultaneously(returning, [origin; Seat::MAX], rule.tapped);
        }
        if rule.follow_up == FollowUp::None {
            return;
        }
        let returned: Vec<_> = self
            .seats()
            .iter()
            .flat_map(|&controller| {
                self.player(controller)
                    .battlefield
                    .iter()
                    .filter(|b| b.card.game_id.is_some_and(|id| ids.contains(&id)))
                    .map(move |b| PermanentRef {
                        controller,
                        id: b.id,
                    })
            })
            .collect();
        let matches = |game: &Game, target: PermanentRef, valid| {
            game.permanent_by_ref(target).is_some_and(|b| {
                super::validity::battlefield_matches_in_game(
                    game,
                    b,
                    valid,
                    target.controller,
                    caster,
                    None,
                )
            })
        };
        if let FollowUp::DrawIfReturned { valid, amount } = rule.follow_up {
            if returned.iter().any(|&r| matches(self, r, valid)) {
                self.draw_cards(caster, amount);
            }
            return;
        }
        for r in returned {
            match rule.follow_up {
                FollowUp::ConditionalCounters { valid, amount } if matches(self, r, valid) => {
                    self.put_plus_counters(caster, r.controller, r.id, amount);
                }
                FollowUp::CountersOrTap(amount) if matches(self, r, "Creature.YouCtrl") => {
                    self.put_plus_counters(caster, r.controller, r.id, amount);
                }
                FollowUp::CountersOrTap(_) => {
                    let body = self.players[r.controller as usize]
                        .battlefield
                        .iter_mut()
                        .find(|b| b.id == r.id)
                        .expect("returned permanent");
                    body.set_tapped_by_effect(true, &mut self.events);
                }
                FollowUp::FirstStrike => {
                    let timestamp = self.next_effect_timestamp();
                    let body = self
                        .player_mut(r.controller)
                        .battlefield
                        .iter_mut()
                        .find(|b| b.id == r.id)
                        .expect("returned permanent");
                    body.grant_until_cleanup(
                        super::ability_loss::TemporaryKeyword::FirstStrike,
                        timestamp,
                    );
                }
                _ => {}
            }
        }
    }
}
