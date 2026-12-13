//! Draw counts evaluated at resolution, continuous draw limits and the AI's finishing draw.
use super::depths::PermanentRef;
use super::{
    Card, CastFrom, Effect, Game, InPlay, LibraryChoice, Outcome, Phase, Seat, StackItem,
    StatCounter, Target, TokenEffect, control::Visit, damage::DamageSource,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum DrawSubject {
    Any,
    ControllerDraws,
    OpponentDraws,
    ControllerOwnsCard,
    OpponentOwnsCard,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum TriggerEffect<'a> {
    DamageDrawer(u16),
    DamageCardOwner(u16),
    TargetedDamage(super::entry_damage::Rule),
    Tokens(TokenEffect<'a>),
    Counters(StatCounter, u16),
    GainLife(u16),
    DrawerLosesLife(u16),
    Draw(u16),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Trigger<'a> {
    pub(crate) subject: DrawSubject,
    pub(crate) number: Option<u32>,
    pub(crate) first_in_draw_step: Option<bool>,
    pub(crate) effect: TriggerEffect<'a>,
}

impl<'a> Trigger<'a> {
    pub(super) fn token(self) -> Option<TokenEffect<'a>> {
        match self.effect {
            TriggerEffect::Tokens(token) => Some(token),
            TriggerEffect::TargetedDamage(rule) => rule.amass.map(|amass| amass.token()),
            _ => None,
        }
    }

    fn pending(
        self,
        game: &Game,
        controller: Seat,
        source: &InPlay<'a>,
        drawer: Seat,
        card_owner: Seat,
        first_in_draw_step: bool,
    ) -> Option<StackItem<'a>> {
        let matches = match self.subject {
            DrawSubject::Any => true,
            DrawSubject::ControllerDraws => controller == drawer,
            DrawSubject::OpponentDraws => !game.allied(controller, drawer),
            DrawSubject::ControllerOwnsCard => controller == card_owner,
            DrawSubject::OpponentOwnsCard => !game.allied(controller, card_owner),
        };
        if !matches
            || self
                .number
                .is_some_and(|n| n != game.player(drawer).draws_this_turn)
            || self
                .first_in_draw_step
                .is_some_and(|first| first != first_in_draw_step)
        {
            return None;
        }
        let damage = |player, n| {
            StackItem::DamagePlayer(player, n, DamageSource::permanent(controller, source))
        };
        Some(match self.effect {
            TriggerEffect::DamageDrawer(n) => damage(drawer, n),
            TriggerEffect::DamageCardOwner(n) => damage(card_owner, n),
            TriggerEffect::TargetedDamage(rule) => {
                StackItem::EntryDamage(rule.pending(controller, source))
            }
            TriggerEffect::Tokens(token) => {
                StackItem::Tokens(controller, source.card.edition, token, 0)
            }
            TriggerEffect::Counters(counter, count) => StackItem::PutStatCounters {
                controller,
                source: Visit::of(source)?,
                counter,
                count,
                optional: false,
            },
            TriggerEffect::GainLife(n) => StackItem::ChangeLife(controller, i32::from(n)),
            TriggerEffect::DrawerLosesLife(amount) => StackItem::DrawLifeLoss {
                controller,
                drawer,
                amount,
            },
            TriggerEffect::Draw(n) => StackItem::Draw(controller, n),
        })
    }
}

impl<'a> Game<'a> {
    pub(super) fn queue_draw_triggers(
        &mut self,
        drawer: Seat,
        card_owner: Seat,
        first_in_draw_step: bool,
    ) {
        if self.players.iter().all(|p| !p.had_draw_trigger) {
            return;
        }
        let modifiers = self.source_trigger_modifiers(&[]);
        for controller in self.seat_order_from(drawer) {
            if !self.player(controller).had_draw_trigger {
                continue;
            }
            let seat = controller as usize;
            let queued = self.players[seat]
                .battlefield
                .iter()
                .flat_map(|source| {
                    source
                        .card
                        .draw_triggers
                        .iter()
                        .filter_map(|&rule| {
                            let item = rule.pending(
                                self,
                                controller,
                                source,
                                drawer,
                                card_owner,
                                first_in_draw_step,
                            )?;
                            Some(std::iter::repeat_n(
                                item,
                                modifiers.count(controller, source),
                            ))
                        })
                        .flatten()
                })
                .collect::<Vec<_>>();
            self.pending_triggers[seat].extend(queued);
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum GroupReplacement {
    AddWithSmallHand { maximum: u16, extra: u16 },
    EachDrawsOne,
}

impl GroupReplacement {
    fn applies(self, game: &Game, controller: Seat, affected: Seat, count: usize) -> bool {
        match self {
            Self::EachDrawsOne => !game.allied(controller, affected) && count >= 2,
            Self::AddWithSmallHand { maximum, .. } => {
                if controller != affected {
                    return false;
                }
                let owned_in_hands = game
                    .seats()
                    .iter()
                    .copied()
                    .map(|holder| {
                        game.player(holder)
                            .hand
                            .iter()
                            .filter(|c| c.owner.unwrap_or(holder) == affected)
                            .count()
                    })
                    .sum::<usize>();
                owned_in_hands <= usize::from(maximum)
            }
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Recipient {
    Controller,
    Opponents,
    Any,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Timing {
    Any,
    Extra,
    FirstExtraThisTurn,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Change<'a> {
    Draw { count: u16, life_loss: u16 },
    ControllerDraws(u16),
    DiscardThenDrawOrMill,
    Exile(super::draw_exile::Mode),
    Look(Look),
    RevealUntil { random_bottom: bool },
    Token(TokenEffect<'a>),
    PlusCounters(u16),
    Prevent,
    Win,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Look {
    ChooseOne { count: u16, graveyard: bool },
    RevealCreatures(u16),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RevealUntilChoice<'a> {
    Decline,
    Reveal {
        land: bool,
        /// Depths of the remaining cards in their new top-to-bottom order. Omit for random order.
        bottom: Option<&'a [usize]>,
    },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Replacement<'a> {
    pub(crate) recipient: Recipient,
    pub(crate) timing: Timing,
    pub(crate) empty_hand: bool,
    pub(crate) empty_library: bool,
    pub(crate) optional: bool,
    pub(crate) change: Change<'a>,
}

impl<'a> Replacement<'a> {
    pub(super) fn token(self) -> Option<TokenEffect<'a>> {
        match self.change {
            Change::Token(token) => Some(token),
            _ => None,
        }
    }

    fn applies(self, game: &Game, controller: Seat, affected: Seat, selected: bool) -> bool {
        let player = game.player(affected);
        let own_draw = game.phase == Phase::Draw && game.is_player_turn(affected);
        if self.empty_hand && !game.player(controller).hand.is_empty()
            || (self.empty_library || self.optional && self.change == Change::Prevent && !selected)
                && !game.player(controller).library.is_empty()
        {
            return false;
        }
        let timing = match self.timing {
            Timing::Any => true,
            Timing::Extra => !own_draw || game.first_draw_in_step_done[affected as usize],
            Timing::FirstExtraThisTurn => player.extra_draws_this_turn == u32::from(own_draw),
        };
        timing
            && match self.recipient {
                Recipient::Controller => controller == affected,
                Recipient::Opponents => !game.allied(controller, affected),
                Recipient::Any => true,
            }
    }
}

#[derive(Default)]
pub(super) struct Batch<'a> {
    order: &'a [&'a [PermanentRef]],
    groups: Vec<PermanentRef>,
    singles: Vec<PermanentRef>,
    first_dredge: Option<(Seat, Option<u64>)>,
    exile_opponent: Option<(Seat, Seat)>,
    library_choices: Option<(Seat, &'a [LibraryChoice])>,
    reveal_until_choices: Option<(Seat, &'a [RevealUntilChoice<'a>])>,
}

impl Batch<'_> {
    pub(super) fn with_dredge(seat: Seat, choice: Option<u64>) -> Self {
        Self {
            first_dredge: Some((seat, choice)),
            ..Self::default()
        }
    }

    fn rank(&self, affected: Seat, source: PermanentRef) -> usize {
        self.order
            .get(affected as usize)
            .copied()
            .unwrap_or_default()
            .iter()
            .position(|candidate| *candidate == source)
            .unwrap_or(usize::MAX)
    }

    fn library_choice(&mut self, seat: Seat) -> Result<Option<&LibraryChoice>, &'static str> {
        let Some((chooser, choices)) = &mut self.library_choices else {
            return Ok(None);
        };
        if *chooser != seat {
            return Ok(None);
        }
        let (choice, rest) = choices
            .split_first()
            .ok_or("missing draw replacement choice")?;
        *choices = rest;
        Ok(Some(choice))
    }

    fn reveal_until_choice(
        &mut self,
        seat: Seat,
    ) -> Result<Option<RevealUntilChoice<'_>>, &'static str> {
        let Some((chooser, choices)) = &mut self.reveal_until_choices else {
            return Ok(None);
        };
        if *chooser != seat {
            return Ok(None);
        }
        let (choice, rest) = choices
            .split_first()
            .ok_or("missing reveal-until draw choice")?;
        *choices = rest;
        Ok(Some(*choice))
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Amount {
    Fixed(u16),
    PaidX,
    HalfLibrary,
}
impl Amount {
    pub(crate) fn count(self, x: u16, library: usize) -> usize {
        match self {
            Self::Fixed(n) => usize::from(n),
            Self::PaidX => usize::from(x),
            Self::HalfLibrary => library.div_ceil(2),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Limit {
    pub opponents_only: bool,
    pub per_turn: u32,
}
impl Effect<'_> {
    pub(crate) fn target_draw(&self) -> Option<Amount> {
        match self {
            Self::DrawPlayer(n) => Some(Amount::Fixed(*n)),
            Self::VariableDraw {
                targeted: true,
                amount,
            } => Some(*amount),
            _ => None,
        }
    }
}

impl Game<'_> {
    /// Apply group replacements before processing individual draws.
    /// The affected player may list preferred replacement sources for either event.
    pub fn draw_cards_with_replacement_order<const N: usize>(
        &mut self,
        seat: Seat,
        count: u16,
        order: [&[PermanentRef]; N],
    ) {
        self.replace_draw_group(
            seat,
            usize::from(count),
            &mut Batch {
                order: &order,
                ..Batch::default()
            },
        )
        .expect("automatic draw replacement");
    }

    /// Draw in sequence, applying replacements for the instruction and for each card.
    /// Accept or decline the optional payment for a death trigger's draw.
    pub fn resolve_paid_death_draw(&mut self, pay: bool) -> Result<(), &'static str> {
        let Some(super::StackItem::PayForDeathDraw(seat, cost, _)) = self.stack.last() else {
            return Err("expected a paid death draw");
        };
        if pay
            && self
                .player(*seat)
                .pay_ability(*cost, 0, Default::default())
                .is_none()
        {
            return Err("cannot pay for the draw");
        }
        self.resolve_top_choices(super::ResolutionChoice::PayForDeathDraw(pay), None)
    }

    pub fn draw_cards(&mut self, seat: Seat, count: u16) {
        self.draw_many(seat, usize::from(count));
    }

    pub(super) fn draw_for_players_in_turn_order(
        &mut self,
        count: u16,
        includes: impl Fn(Seat) -> bool,
    ) {
        for seat in self.turn_order().filter(|&seat| includes(seat)) {
            if self.outcome != Outcome::InProgress {
                break;
            }
            if self.player_result(seat) == Some(super::PlayerResult::Playing) {
                self.draw_cards(seat, count);
            }
        }
    }

    /// Choose cards and their order for each look that replaces this player's draws.
    /// A rejected choice leaves the game unchanged.
    pub fn draw_cards_with_library_choices(
        &mut self,
        seat: Seat,
        count: u16,
        choices: &[LibraryChoice],
    ) -> Result<(), &'static str> {
        let mut batch = Batch {
            library_choices: Some((seat, choices)),
            ..Batch::default()
        };
        let mut next = self.clone();
        next.replace_draw_group(seat, usize::from(count), &mut batch)?;
        if batch
            .library_choices
            .is_some_and(|(_, rest)| !rest.is_empty())
        {
            return Err("unused draw replacement choice");
        }
        self.commit_game_copy(next);
        Ok(())
    }

    /// Answer each optional reveal-until replacement offered to this player in resolution order.
    /// The listed sources take precedence when more than one replacement applies to a draw.
    pub fn draw_cards_with_reveal_until_choices<const N: usize>(
        &mut self,
        seat: Seat,
        count: u16,
        order: [&[PermanentRef]; N],
        choices: &[RevealUntilChoice<'_>],
    ) -> Result<(), &'static str> {
        let mut batch = Batch {
            order: &order,
            reveal_until_choices: Some((seat, choices)),
            ..Batch::default()
        };
        let mut next = self.clone();
        next.replace_draw_group(seat, usize::from(count), &mut batch)?;
        if batch
            .reveal_until_choices
            .is_some_and(|(_, rest)| !rest.is_empty())
        {
            return Err("unused reveal-until draw choice");
        }
        self.commit_game_copy(next);
        Ok(())
    }

    /// Preselect the opponent for a draw replacement that exiles from their library.
    pub fn draw_cards_choosing_exile_opponent(
        &mut self,
        seat: Seat,
        count: u16,
        opponent: Seat,
    ) -> Result<(), &'static str> {
        if !self.opponents(seat).any(|player| player == opponent) {
            return Err("choose a current opponent");
        }
        let mut batch = Batch {
            exile_opponent: Some((seat, opponent)),
            ..Batch::default()
        };
        self.replace_draw_group(seat, usize::from(count), &mut batch)
    }

    pub(super) fn draw_many(&mut self, seat: Seat, count: usize) {
        self.replace_draw_group(seat, count, &mut Batch::default())
            .expect("automatic draw replacement");
    }

    pub(super) fn replace_draw_group(
        &mut self,
        seat: Seat,
        count: usize,
        batch: &mut Batch,
    ) -> Result<(), &'static str> {
        if count == 0 || self.outcome != Outcome::InProgress {
            return Ok(());
        }
        if self.players.iter().all(|p| !p.seen_draw_replacement) {
            return self.draw_individuals(seat, count, batch);
        }
        let next = self
            .seats()
            .iter()
            .copied()
            .filter(|&owner| self.player(owner).seen_draw_replacement)
            .flat_map(|owner| {
                self.player(owner)
                    .battlefield
                    .iter()
                    .filter_map(move |body| {
                        Some((
                            PermanentRef {
                                controller: owner,
                                id: body.id,
                            },
                            body.card.draw_replacement?,
                        ))
                    })
            })
            .filter(|(source, rule)| {
                !batch.groups.contains(source) && rule.applies(self, source.controller, seat, count)
            })
            .min_by_key(|(source, _)| batch.rank(seat, *source));
        let Some((source, rule)) = next else {
            return self.draw_individuals(seat, count, batch);
        };
        batch.groups.push(source);
        match rule {
            GroupReplacement::AddWithSmallHand { extra, .. } => {
                self.replace_draw_group(seat, count.saturating_add(usize::from(extra)), batch)?;
            }
            GroupReplacement::EachDrawsOne => {
                for who in [source.controller, seat] {
                    self.replace_draw_group(who, 1, batch)?;
                }
            }
        }
        batch.groups.pop();
        Ok(())
    }

    fn draw_individuals(
        &mut self,
        seat: Seat,
        count: usize,
        batch: &mut Batch,
    ) -> Result<(), &'static str> {
        for _ in 0..count {
            if self.outcome != Outcome::InProgress || !self.can_draw(seat) {
                break;
            }
            self.replace_single_draw(seat, batch)?;
            if self.player(seat).failed_draw {
                break;
            }
        }
        Ok(())
    }

    fn replace_single_draw(&mut self, seat: Seat, batch: &mut Batch) -> Result<(), &'static str> {
        let forced = batch
            .first_dredge
            .take_if(|(player, _)| *player == seat)
            .map(|(_, choice)| choice);
        let dredge = forced.unwrap_or_else(|| self.preferred_dredger(seat));
        if matches!(forced, Some(Some(_)))
            || self.players.iter().all(|p| !p.seen_single_draw_replacement)
        {
            return self.draw_one(seat, dredge);
        }
        self.replace_single_draw_with_dredge(seat, batch, dredge)
    }

    fn replace_single_draw_with_dredge(
        &mut self,
        seat: Seat,
        batch: &mut Batch,
        dredge: Option<u64>,
    ) -> Result<(), &'static str> {
        let next = self
            .seats()
            .iter()
            .copied()
            .filter(|&owner| self.player(owner).seen_single_draw_replacement)
            .flat_map(|owner| {
                self.player(owner)
                    .battlefield
                    .iter()
                    .filter_map(move |body| {
                        Some((
                            PermanentRef {
                                controller: owner,
                                id: body.id,
                            },
                            body.card.single_draw_replacement?,
                            body.card.edition,
                        ))
                    })
            })
            .filter(|(source, rule, _)| {
                !batch.singles.contains(source)
                    && rule.applies(
                        self,
                        source.controller,
                        seat,
                        batch.rank(seat, *source) != usize::MAX,
                    )
            })
            .min_by_key(|(source, rule, _)| {
                (batch.rank(seat, *source), rule.change != Change::Win)
            });
        if let Some((source, rule, edition)) = next
            && (dredge.is_none()
                || rule.change == Change::Win
                || batch.rank(seat, source) != usize::MAX
                || (source.controller as usize) < seat as usize)
        {
            batch.singles.push(source);
            match rule.change {
                Change::Draw { count, life_loss } => {
                    self.replace_draw_group(seat, usize::from(count), batch)?;
                    if life_loss > 0 {
                        self.change_life(seat, -i32::from(life_loss));
                    }
                }
                Change::ControllerDraws(count) => {
                    self.replace_draw_group(source.controller, usize::from(count), batch)?;
                }
                Change::DiscardThenDrawOrMill => {
                    if let Some(index) = self.choose_discards(seat, 1).first().copied() {
                        let card = self.player_mut(seat).hand.remove(index);
                        self.discard_one(seat, card);
                        self.replace_draw_group(seat, 1, batch)?;
                    } else {
                        self.mill(seat, 1);
                    }
                }
                Change::Exile(mode) => self.replace_draw_with_exile(
                    seat,
                    source,
                    mode,
                    batch
                        .exile_opponent
                        .filter(|(chooser, _)| *chooser == seat)
                        .map(|(_, opponent)| opponent),
                ),
                Change::Look(rule) => {
                    self.look_instead_of_drawing(seat, rule, batch.library_choice(seat)?)?
                }
                Change::RevealUntil { random_bottom } => {
                    let choice = batch.reveal_until_choice(seat)?;
                    match choice.unwrap_or_else(|| self.preferred_reveal_until(seat)) {
                        RevealUntilChoice::Decline => {
                            self.replace_single_draw_with_dredge(seat, batch, dredge)?;
                        }
                        RevealUntilChoice::Reveal { land, bottom } => {
                            self.reveal_until_instead_of_drawing(
                                seat,
                                land,
                                random_bottom,
                                bottom,
                            )?;
                        }
                    }
                }
                Change::Token(token) => {
                    self.make_tokens(source.controller, edition, token, 0)
                        .expect("validated draw replacement token");
                }
                Change::PlusCounters(count) => {
                    self.place_stat_counters(
                        source.controller,
                        source.controller,
                        source.id,
                        super::StatCounter::Plus,
                        count,
                    );
                }
                Change::Prevent => {}
                Change::Win => self.miss_draw(seat),
            }
            batch.singles.pop();
        } else {
            self.draw_one(seat, dredge)?;
        }
        Ok(())
    }

    fn preferred_reveal_until(&self, seat: Seat) -> RevealUntilChoice<'static> {
        let player = self.player(seat);
        let lands = player
            .battlefield
            .iter()
            .filter(|body| body.card.is_land())
            .count();
        let lands_in_hand = player.hand.iter().filter(|card| card.is_land()).count();
        let land = lands + lands_in_hand < 4;
        RevealUntilChoice::Reveal { land, bottom: None }
    }

    pub fn can_draw(&self, seat: Seat) -> bool {
        self.seat_order_from(seat).all(|owner| {
            let p = self.player(owner);
            !p.seen_draw_limit
                || p.battlefield
                    .iter()
                    .filter_map(|b| b.card.draw_limit)
                    .all(|rule| {
                        rule.opponents_only && self.allied(owner, seat)
                            || self.player(seat).draws_this_turn < rule.per_turn
                    })
        })
    }

    pub(super) fn wins_empty_draw(&self, seat: Seat) -> bool {
        self.player(seat)
            .battlefield
            .iter()
            .any(|b| b.card.win_on_empty_draw)
    }

    pub(super) fn miss_draw(&mut self, seat: Seat) {
        if self.wins_empty_draw(seat) {
            if !self.win_prevented(seat) {
                self.outcome = Outcome::Win(seat);
            }
        } else {
            self.player_mut(seat).failed_draw = true;
        }
    }

    pub(crate) fn wants_untargeted_draw(&self, seat: Seat, spell: &Card, count: usize) -> bool {
        if count == 0 || !self.can_draw(seat) {
            return false;
        }
        let p = self.player(seat);
        let pile = super::doomsday::draws_through_pile(p, count);
        let before_combat =
            self.phase == Phase::Main1 && !self.source_wanted_before_combat(seat, spell);
        if !pile && before_combat {
            return false;
        }
        if !pile && count >= p.library.len().saturating_sub(3) {
            return self.wins_empty_draw(seat) && !self.win_prevented(seat);
        }
        seat != self.active || p.hand.len() + count <= 7 || p.has_unlimited_hand()
    }

    fn dreams_kill(&self, seat: Seat, card: &Card) -> bool {
        if card.name != "Peer into the Abyss" {
            return false;
        }
        let dreams = self
            .player(seat)
            .battlefield
            .iter()
            .filter(|b| b.card.name == "Underworld Dreams")
            .count();
        let other = self.player(seat.opponent());
        dreams > 0
            && other.life > 0
            && other.library.len().div_ceil(2).saturating_mul(dreams) >= (other.life - 1) as usize
    }

    /// DrawAi ordinarily waits until after combat. ComboAssembly can approve a lethal
    /// Peer separately. LoopRunner has already chosen its target and only checks payment.
    pub(crate) fn approves_finishing_draw(&self, seat: Seat, source: CastFrom) -> bool {
        if self.phase != Phase::Main1 {
            return true;
        }
        let Some(card) = source.card_in(self, seat) else {
            return false;
        };
        let Some(amount) = card.spell.first().and_then(Effect::target_draw) else {
            return false;
        };
        let p = self.player(seat);
        if self.dreams_kill(seat, card)
            || card.sacrifice_kind().is_some()
            || self.source_wanted_before_combat(seat, card)
            || card.spell.iter().skip(1).any(|e| {
                matches!(e, Effect::PumpCreature(..))
                    || matches!(e, Effect::PumpControlledCreatures(..))
                        && p.battlefield.iter().any(|b| b.card.has_type("Creature"))
            })
        {
            return true;
        }
        let n = match amount {
            Amount::Fixed(n) => usize::from(n),
            Amount::PaidX if p.library.len() <= super::doomsday::PILE_SIZE => {
                usize::from(self.ai_x(source, Target::Player(seat.opponent())))
            }
            _ => 0,
        };
        if super::doomsday::draws_through_pile(p, n)
            && self.valid_target(seat, card, Target::Player(seat))
        {
            return true;
        }
        p.graveyard.len() < 7
            && p.battlefield.iter().any(|b| {
                crate::ability::front(b.card.script)
                    .filter_map(|line| line.strip_prefix("S:"))
                    .any(|rule| crate::ability::field(rule, "Condition") == Some("Threshold"))
            })
    }

    pub(super) fn source_wanted_before_combat(&self, seat: Seat, card: &Card) -> bool {
        crate::ability::svar(card.script, "PlayMain1") == Some("ALWAYS")
            || [(seat, "BuffedBy"), (seat.opponent(), "AntiBuffedBy")]
                .into_iter()
                .any(|(side, hint)| {
                    self.player(side).battlefield.iter().any(|b| {
                        crate::ability::svar(b.card.script, hint).is_some_and(|list| {
                            list.split(',')
                                .any(|clause| source_matches_hint(card, clause))
                        })
                    })
                })
    }

    /// The first payable targeted draw in hand that Forge's combo planner would play before rollouts.
    pub fn finishing_draw(
        &self,
        seat: Seat,
        candidates: impl IntoIterator<Item = CastFrom>,
    ) -> Option<(CastFrom, Target)> {
        if self.outcome != Outcome::InProgress
            || seat != self.active
            || self.stack_size() != 0
            || !matches!(self.phase, Phase::Main1 | Phase::Main2)
        {
            return None;
        }
        let opponent = seat.opponent();
        let target = Target::Player(opponent);
        let other = self.player(opponent);
        candidates.into_iter().find_map(|source| {
            let CastFrom::Hand(index) = source else {
                return None;
            };
            let card = self.player(seat).hand.get(index)?;
            let amount = card.spell.first()?.target_draw()?;
            if self.ai_failed_to_cast(source)
                || !self.can_draw(opponent)
                || !self.valid_target(seat, card, target)
            {
                return None;
            }
            // Before a player has been targeted, TargetedPlayer$... evaluates to zero in Forge.
            let n = match amount {
                Amount::PaidX => usize::from(self.ai_x(source, target)),
                Amount::Fixed(n) => usize::from(n),
                Amount::HalfLibrary => 0,
            };
            let decks_out = n >= other.library.len().max(1)
                && !self.loss_prevented(opponent)
                && !other
                    .battlefield
                    .iter()
                    .any(|b| b.card.name == "Laboratory Maniac");
            ((decks_out || self.dreams_kill(seat, card))
                && self.payment_from(source, target).is_ok())
            .then_some((source, target))
        })
    }
}

// Characteristics used by the printed BuffedBy and AntiBuffedBy hints.
fn source_matches_hint(card: &Card, clause: &str) -> bool {
    let (kind, properties) = clause.split_once('.').unwrap_or((clause, ""));
    (kind == "Card" || card.has_type(kind))
        && properties.split('+').all(|prop| {
            if prop.is_empty() {
                return true;
            }
            let (property, negated) = prop
                .strip_prefix("non")
                .map_or((prop, false), |t| (t, true));
            let matches = match property {
                "MultiColor" => card.colors.count_ones() > 1,
                "Colorless" => card.colors == 0,
                "White" => card.colors & 1 != 0,
                "Blue" => card.colors & 2 != 0,
                "Black" => card.colors & 4 != 0,
                "Red" => card.colors & 8 != 0,
                "Green" => card.colors & 16 != 0,
                "IsCommander" => card.commander.is_some(),
                _ if property.starts_with("cmcGE") => property[5..]
                    .parse()
                    .is_ok_and(|n: u32| card.printed_mana_value() >= n),
                _ => card.has_type(property),
            };
            matches != negated
        })
}
