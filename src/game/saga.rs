use super::{
    Card, Destination, Game, InPlay, Phase, Reanimation, ResolutionChoice, Seat, StackItem,
    TokenEffect,
    cauldron::GraveyardCard,
    control::Visit,
    counters::{Counters, EntryOrigin, Recipient},
};

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Chapter<'a> {
    Tokens(TokenEffect<'a>),
    Draw(u16),
    GainLife(u16),
    OpponentSacrifice(&'a str),
    OpponentDiscard(u16),
    Reanimate(Reanimation),
    PumpControlled {
        kind: &'a str,
        power: i32,
        toughness: i32,
    },
    DiscardUpToAndDraw(u16),
    GrantAbility(super::board_ability::GrantedAbility<'a>),
    FindCheapArtifact,
    ReturnTransformed,
}

#[derive(Clone, Debug)]
pub(super) struct Pending<'a> {
    pub controller: Seat,
    pub effect: Chapter<'a>,
    source: Visit,
    edition: &'a str,
    pub(super) graveyard_target: Option<GraveyardCard>,
}

impl<'a> Pending<'a> {
    pub(super) fn announce(&mut self, game: &Game) -> bool {
        if let Chapter::Reanimate(rule) = self.effect {
            self.graveyard_target = rule.choose_required_target(game, self.controller);
            return self.graveyard_target.is_some();
        }
        true
    }

    fn sacrifice(&self, active: Seat, valid: &'a str) -> super::phase_sacrifice::Pending<'a> {
        super::phase_sacrifice::Pending::opponents(self.controller, active, self.source, valid)
    }
}

pub(super) fn queue_chapters<'a>(
    pending: &mut Vec<StackItem<'a>>,
    controller: Seat,
    body: &InPlay<'a>,
    before: u16,
) {
    let end = usize::from(body.lore_counters).min(body.card.chapters.len());
    if usize::from(before) >= end {
        return;
    }
    let source = Visit::of(body).expect("Saga has a battlefield visit");
    for effect in &body.card.chapters[usize::from(before)..end] {
        pending.push(StackItem::Chapter(Pending {
            controller,
            source,
            effect: effect.clone(),
            edition: body.card.edition,
            graveyard_target: None,
        }));
    }
}

impl<'a> Game<'a> {
    fn saga_artifact(card: &Card) -> bool {
        card.has_type("Artifact")
            && !card.no_mana_cost
            && (card.cost == crate::mana::ManaCost::ZERO
                || card.cost == crate::mana::ManaCost::generic(1))
    }

    /// Choose a card by its depth from the top, or fail to find an eligible card.
    pub fn resolve_saga_artifact_search(
        &mut self,
        depth: Option<usize>,
    ) -> Result<(), &'static str> {
        let Some(StackItem::Chapter(Pending {
            controller,
            effect: Chapter::FindCheapArtifact,
            ..
        })) = self.stack.last()
        else {
            return Err("expected a Saga artifact search");
        };
        if depth.is_some_and(|depth| {
            self.player(*controller)
                .library
                .iter()
                .rev()
                .nth(depth)
                .is_none_or(|card| !Self::saga_artifact(card))
        }) {
            return Err("choose an artifact with mana cost zero or one generic mana");
        }
        self.resolve_top_choices(ResolutionChoice::SagaArtifact(depth), None)
    }

    fn find_saga_artifact(&mut self, seat: Seat, choice: ResolutionChoice) {
        let selected = match choice {
            ResolutionChoice::SagaArtifact(depth) => depth,
            _ => {
                let eligible: Vec<_> = self
                    .player(seat)
                    .library
                    .iter()
                    .rev()
                    .enumerate()
                    .filter(|(_, card)| {
                        Self::saga_artifact(card)
                            && self.graveyard_and_library_entries().allows(card)
                    })
                    .collect();
                let cards: Vec<_> = eligible.iter().map(|(_, card)| *card).collect();
                self.planned_tutor_cards(self.library_search_controller(seat), Some(&cards), 1)
                    .and_then(|indices| indices.first().map(|&index| eligible[index].0))
                    .or_else(|| {
                        eligible
                            .into_iter()
                            .max_by_key(|(_, card)| crate::state_evaluator::deploy_value(card))
                            .map(|(depth, _)| depth)
                    })
            }
        };
        self.enter_library_choices(seat, selected.as_slice(), false);
        self.shuffle_library(seat);
    }
    pub(super) fn begin_precombat_main(
        &mut self,
        ignore: Option<&super::dice::IgnoreChooser<'_>>,
    ) -> Result<(), &'static str> {
        self.phase = Phase::Main1;
        let mut has_saga = false;
        for seat in self.turn_players() {
            if !self.player(seat).seen_saga {
                continue;
            }
            has_saga = true;
            for i in 0..self.player(seat).battlefield.len() {
                let body = &self.player(seat).battlefield[i];
                if !body.card.has_type("Saga") {
                    continue;
                }
                let delta = self
                    .replace_counters(
                        seat,
                        Recipient::Card(&body.card, Some(body.id)),
                        Counters {
                            lore: 1,
                            ..Default::default()
                        },
                        false,
                    )
                    .lore;
                self.add_lore(seat, i, delta);
            }
        }
        let rolled = self.roll_for_precombat_attractions(ignore)?;
        if self.queue_phase_triggers() || has_saga || rolled {
            self.check_losses();
        }
        Ok(())
    }

    pub(super) fn add_lore(&mut self, seat: Seat, index: usize, delta: u16) {
        if delta == 0 {
            return;
        }
        let body = &mut self.players[seat as usize].battlefield[index];
        let before = body.lore_counters;
        body.lore_counters = before.saturating_add(delta);
        queue_chapters(
            &mut self.pending_triggers[seat as usize],
            seat,
            body,
            before,
        );
    }

    pub(super) fn completed_sagas(&self, seat: Seat) -> Vec<u64> {
        if !self.player(seat).seen_saga {
            return Vec::new();
        }
        self.player(seat).battlefield.iter().filter(|body| {
            if body.card.chapters.is_empty() || usize::from(body.lore_counters) < body.card.chapters.len() || !body.card.has_type("Saga") { return false; }
            let visit = Visit::of(body);
            !self.stack.iter().chain(self.pending_triggers.iter().flatten())
                .any(|item| matches!(item, StackItem::Chapter(chapter) if Some(chapter.source) == visit))
        }).map(|body| body.id).collect()
    }

    pub fn saga_graveyard_target(&self) -> Option<GraveyardCard> {
        let StackItem::Chapter(chapter) = self.stack.announced()? else {
            return None;
        };
        chapter.graveyard_target
    }

    pub fn choose_saga_graveyard_target(
        &mut self,
        target: GraveyardCard,
    ) -> Result<(), &'static str> {
        let Some(StackItem::Chapter(chapter)) = self.stack.announced() else {
            return Err("expected a chapter ability");
        };
        let Chapter::Reanimate(rule) = chapter.effect else {
            return Err("chapter does not target a graveyard card");
        };
        if !rule.valid(self, chapter.controller, target.target(), true) {
            return Err("invalid chapter graveyard target");
        }
        self.stack.revise_targets(|item| {
            let StackItem::Chapter(chapter) = item else {
                unreachable!()
            };
            chapter.graveyard_target = Some(target);
        });
        Ok(())
    }

    /// Resolve a chapter that makes each opponent choose one permanent to sacrifice.
    pub fn resolve_saga_sacrifices<const N: usize>(
        &mut self,
        choices: [Option<u64>; N],
    ) -> Result<(), &'static str> {
        let Some(StackItem::Chapter(chapter)) = self.stack.last() else {
            return Err("expected a chapter ability");
        };
        let Chapter::OpponentSacrifice(valid) = chapter.effect else {
            return Err("chapter does not make opponents sacrifice");
        };
        self.validate_sacrifice_choices(&chapter.sacrifice(self.active, valid), &choices)?;
        self.resolve_top_choices(ResolutionChoice::SagaSacrifice(&choices), None)
    }

    /// Ask each opponent for their discard choices, in turn order.
    pub fn resolve_saga_discards(
        &mut self,
        mut choose: impl FnMut(Seat, &[Card<'a>], usize) -> Vec<usize>,
    ) -> Result<(), &'static str> {
        let Some(StackItem::Chapter(chapter)) = self.stack.last() else {
            return Err("expected a chapter ability");
        };
        let Chapter::OpponentDiscard(amount) = chapter.effect else {
            return Err("chapter does not make opponents discard");
        };
        let mut choices = std::array::from_fn(|_| Vec::new());
        for seat in self.saga_opponents(chapter.controller) {
            let hand = &self.player(seat).hand;
            let count = usize::from(amount).min(hand.len());
            if count > 0 {
                choices[seat as usize] = choose(seat, hand, count);
            }
        }
        let mut next = self.clone();
        next.resolve_top_choices(ResolutionChoice::SagaDiscards(&choices), None)?;
        self.commit_game_copy(next);
        Ok(())
    }

    fn saga_opponents(&self, controller: Seat) -> impl Iterator<Item = Seat> + '_ {
        self.seat_order_from(self.active).filter(move |&seat| {
            !self.allied(controller, seat)
                && self.player_result(seat) == Some(super::PlayerResult::Playing)
        })
    }

    pub(super) fn resolve_chapter(
        &mut self,
        chapter: Pending<'a>,
        choice: ResolutionChoice<'_, '_>,
    ) -> Result<(), &'static str> {
        let seat = chapter.controller;
        match chapter.effect {
            Chapter::Tokens(effect) => self.make_tokens(seat, chapter.edition, effect, 0)?,
            Chapter::Draw(n) => self.draw_cards(seat, n),
            Chapter::GainLife(n) => self.change_life_from_ability(seat, i32::from(n), seat),
            Chapter::OpponentSacrifice(valid) => {
                let choices = match choice {
                    ResolutionChoice::SagaSacrifice(choices) => Some(choices),
                    _ => None,
                };
                self.apply_phase_sacrifice(chapter.sacrifice(self.active, valid), choices, true);
            }
            Chapter::OpponentDiscard(amount) => {
                let selections: Vec<_> = self
                    .saga_opponents(seat)
                    .map(|opponent| {
                        let count = usize::from(amount).min(self.player(opponent).hand.len());
                        let selected = match choice {
                            ResolutionChoice::SagaDiscards(choices) => {
                                choices[opponent as usize].clone()
                            }
                            _ => self.choose_discards(opponent, count),
                        };
                        (opponent, count, selected)
                    })
                    .collect();
                self.group_graveyard_moves(|game| {
                    for (opponent, count, selected) in selections {
                        game.discard_cards(opponent, count, &selected)?;
                    }
                    Ok::<(), &'static str>(())
                })?;
            }
            Chapter::Reanimate(rule) => {
                if let Some(target) = chapter.graveyard_target
                    && rule.valid(self, seat, target.target(), false)
                {
                    self.reanimate(seat, rule, target.target());
                }
            }
            Chapter::PumpControlled {
                kind,
                power,
                toughness,
            } => {
                for body in self
                    .player_mut(seat)
                    .battlefield
                    .iter_mut()
                    .filter(|b| b.card.has_type(kind))
                {
                    body.until_end_power = body.until_end_power.saturating_add(power);
                    body.until_end_toughness = body.until_end_toughness.saturating_add(toughness);
                }
            }
            Chapter::DiscardUpToAndDraw(n) => self.optional_discard_and_draw(seat, n, choice)?,
            Chapter::GrantAbility(ability) => {
                if let Some(target) = chapter.source.find(self) {
                    self.grant_activated_ability(target, ability, false);
                }
            }
            Chapter::FindCheapArtifact => self.find_saga_artifact(seat, choice),
            Chapter::ReturnTransformed => {
                let Some(source) = chapter.source.find(self) else {
                    return Ok(());
                };
                let p = self.player_mut(source.controller);
                let index = p
                    .battlefield
                    .iter()
                    .position(|b| b.id == source.id)
                    .unwrap();
                let body = p.battlefield.remove(index);
                let owner = body.card.owner.unwrap_or(source.controller);
                self.leave_battlefield(source.controller, body, Destination::Exile);
                let exile = &mut self.player_mut(owner).exile;
                if let Some(i) = exile
                    .iter()
                    .position(|c| c.game_id == Some(chapter.source.card_id()))
                {
                    if !exile[i].is_transforming_card() {
                        return Ok(());
                    }
                    let mut card = exile.remove(i);
                    card.change_face(true);
                    self.enter_permanents(seat, card, false, 1, EntryOrigin::Exile);
                }
            }
        }
        Ok(())
    }
}
