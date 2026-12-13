use super::{
    Game, InPlay, PlayerChoice, Seat, StackItem, TableAttack, control::Visit, depths::PermanentRef,
    protection::Source,
};

impl InPlay<'_> {
    pub fn can_be_sacrificed(&self) -> bool {
        self.sacrifice_forbidden_at <= self.ability_loss_timestamp()
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Pending {
    controller: Seat,
    source: Visit,
    protection_source: Source,
    counters: u16,
    opponent: Option<Seat>,
    creature: Option<Visit>,
}

impl Pending {
    pub(super) fn source_card(self) -> super::card_identity::CardId {
        self.source.card_id()
    }

    pub(super) fn creature(self) -> Option<Visit> {
        self.creature
    }

    fn protection_source(self, game: &Game) -> Source {
        self.source
            .last_known(game)
            .map_or(self.protection_source, |body| Source::permanent(&body.card))
    }

    fn legal_opponent(self, game: &Game, seat: Seat) -> bool {
        game.opponents(self.controller).any(|s| s == seat) && game.legal_discard_target(seat)
    }

    fn legal_creature(self, game: &Game, target: PermanentRef) -> bool {
        target.controller == self.controller
            && game.permanent_by_ref(target).is_some_and(|body| {
                body.power_toughness().is_some()
                    && body.permanent_targetable_by_source(
                        self.controller,
                        target.controller,
                        self.protection_source(game),
                    )
            })
    }

    pub(super) fn announce(&mut self, game: &Game) -> bool {
        let opponents: Vec<_> = game
            .opponents(self.controller)
            .filter(|&seat| self.legal_opponent(game, seat))
            .collect();
        let Some(opponent) = game.choose_player(self.controller, &opponents, PlayerChoice::Curse)
        else {
            return false;
        };
        self.opponent = Some(opponent);
        self.creature = game
            .player(self.controller)
            .battlefield
            .iter()
            .filter(|body| {
                let target = PermanentRef {
                    controller: self.controller,
                    id: body.id,
                };
                Visit::of(body) != Some(self.source) && self.legal_creature(game, target)
            })
            .min_by_key(|body| crate::state_evaluator::sacrifice_value(body))
            .and_then(Visit::of);
        true
    }

    pub(super) fn resolve(self, game: &mut Game) {
        let Some(visit) = self.creature else { return };
        let Some(before) = visit
            .find(game)
            .filter(|&target| self.legal_creature(game, target))
        else {
            return;
        };
        if let Some(opponent) = self
            .opponent
            .filter(|&seat| self.legal_opponent(game, seat))
        {
            game.gain_control(before, opponent, false);
        }
        let Some(target) = visit.find(game) else {
            return;
        };
        game.put_plus_counters(self.controller, target.controller, target.id, self.counters);
        let stamp = game.next_effect_timestamp();
        let body = game.players[target.controller as usize]
            .battlefield
            .iter_mut()
            .find(|body| body.id == target.id)
            .expect("the donated creature is still present");
        body.set_tapped(true, &mut game.events);
        body.goaded_by |= 1 << self.controller as usize;
        body.sacrifice_forbidden_at = stamp;
    }
}

impl Game<'_> {
    pub fn donation_targets(&self) -> Option<(Seat, Option<PermanentRef>)> {
        let StackItem::DonateCreature(pending) = self.stack.announced()? else {
            return None;
        };
        Some((
            pending.opponent?,
            pending.creature.and_then(|visit| visit.find(self)),
        ))
    }

    /// Choose the opponent and optionally the creature before responses to the trigger.
    pub fn choose_donation_targets(
        &mut self,
        opponent: Seat,
        creature: Option<PermanentRef>,
    ) -> Result<(), &'static str> {
        let Some(StackItem::DonateCreature(pending)) = self.stack.announced() else {
            return Err("expected an announced donation trigger");
        };
        if !pending.legal_opponent(self, opponent)
            || creature.is_some_and(|target| !pending.legal_creature(self, target))
        {
            return Err("illegal donation target");
        }
        let visit = creature
            .and_then(|target| self.permanent_by_ref(target))
            .and_then(Visit::of);
        self.stack.revise_targets(|item| {
            let StackItem::DonateCreature(pending) = item else {
                unreachable!()
            };
            pending.opponent = Some(opponent);
            pending.creature = visit;
        });
        Ok(())
    }

    pub(super) fn queue_donation_triggers(&mut self) {
        if !self
            .turn_players()
            .any(|seat| self.player(seat).seen_donation_rules)
        {
            return;
        }
        let modifiers = self.source_trigger_modifiers(&[]);
        for controller in self.turn_players() {
            for body in &self.players[controller as usize].battlefield {
                if let Some(counters) = body.card.end_step_donation
                    && let Some(source) = Visit::of(body)
                {
                    let pending = Pending {
                        controller,
                        source,
                        counters,
                        protection_source: Source::permanent(&body.card),
                        opponent: None,
                        creature: None,
                    };
                    self.pending_triggers[controller as usize].extend(std::iter::repeat_n(
                        StackItem::DonateCreature(pending),
                        modifiers.count(controller, body),
                    ));
                }
            }
        }
    }

    pub(super) fn queue_owned_opposing_attacks(&mut self, attacks: &[TableAttack]) {
        if !self.players.iter().any(|player| player.seen_donation_rules) {
            return;
        }
        let modifiers = self.source_trigger_modifiers(&[]);
        for &attack in attacks {
            let Some(owner) = self
                .permanent_by_ref(attack.attacker)
                .and_then(|b| b.card.owner)
                .filter(|&owner| {
                    owner != attack.attacker.controller && self.player(owner).seen_donation_rules
                })
            else {
                continue;
            };
            for host in &self.players[owner as usize].battlefield {
                let count = host.card.draw_owned_opposing_attacker;
                if count > 0 {
                    self.pending_triggers[owner as usize].extend(std::iter::repeat_n(
                        StackItem::Draw(owner, count),
                        modifiers.count(owner, host),
                    ));
                }
            }
        }
    }
}
