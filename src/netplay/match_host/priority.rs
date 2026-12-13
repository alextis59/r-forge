use super::{HostedMatch, Peer, PendingReply, combat::Declaration, damage::DamageChoice, view};
use crate::{
    duel::choose_priority_play,
    game::{CardFace, CombatStep, Game, LandOrigin, Outcome, Phase, Seat, SpellMana, Target},
    netplay::{
        gui::{PlayerInput, card_reference, player_reference},
        invalid,
        object_stream::{Class, Object, Value, wire_record},
    },
};
use std::{io, sync::Arc};

#[derive(Default)]
pub(super) struct RemotePriority {
    open: bool,
    pending: Option<PlayerInput>,
    cast: Option<SpellSelection>,
    hand: Option<HandChoice>,
    round: Option<PriorityRound>,
    pub(super) combat: Option<Declaration>,
    pub(super) damage: Option<DamageChoice>,
}

impl RemotePriority {
    pub(super) fn holder(&self, game: &Game) -> Option<Seat> {
        (self.combat.is_none()
            && self.damage.is_none()
            && game.outcome == Outcome::InProgress
            && matches!(game.phase, Phase::Main1 | Phase::Main2 | Phase::Combat))
        .then(|| self.round.map_or(game.active, |round| round.holder))
    }

    pub(super) fn input_owner(&self, game: &Game) -> Option<Seat> {
        if game.outcome != Outcome::InProgress {
            return None;
        }
        if self.damage.is_some() {
            return Some(game.active);
        }
        self.combat
            .as_ref()
            .map(|draft| draft.owner(game))
            .or_else(|| self.holder(game))
    }

    pub(super) fn window(&self, game: &Game) -> Option<(Phase, CombatStep, bool)> {
        self.input_owner(game).map(|_| {
            (
                game.phase,
                game.combat_step,
                self.combat.is_some() || self.damage.is_some(),
            )
        })
    }

    pub(super) fn is_open(&self) -> bool {
        self.open
    }

    pub(super) fn has_selection(&self) -> bool {
        self.cast.is_some() || self.combat.is_some()
    }

    pub(super) fn needs_combat_prompt(&self) -> bool {
        (self.combat.is_some() || self.damage.is_some()) && !self.open
    }

    pub(super) fn waiting(&self) -> bool {
        self.open && self.pending.is_none() && self.reply().is_none_or(PendingReply::waiting)
    }

    pub(super) fn has_reply_prompt(&self) -> bool {
        self.reply().is_some()
    }

    fn reply(&self) -> Option<&PendingReply> {
        self.hand
            .as_ref()
            .map(|hand| &hand.reply)
            .or_else(|| self.damage.as_ref().map(|damage| &damage.reply))
    }

    fn reply_mut(&mut self) -> Option<&mut PendingReply> {
        self.hand
            .as_mut()
            .map(|hand| &mut hand.reply)
            .or_else(|| self.damage.as_mut().map(|damage| &mut damage.reply))
    }

    pub(super) fn receive_reply(&mut self, id: i32, value: Object) {
        if let Some(reply) = self.reply_mut() {
            reply.receive(id, value);
        }
    }

    pub(super) fn reset_prompt(&mut self) {
        self.open = false;
    }

    pub(super) fn reset_connection(&mut self) {
        self.open = false;
        self.pending = None;
        if let Some(reply) = self.reply_mut() {
            *reply = PendingReply::default();
        }
    }

    pub(super) fn close_prompt(&mut self) {
        self.reset_connection();
        self.cast = None;
        self.hand = None;
    }
}

#[derive(Clone, Copy)]
struct PriorityRound {
    holder: Seat,
    passed: bool,
}

struct SpellSelection {
    card: i32,
    targets: Vec<(PlayerInput, Target)>,
}

enum HandAction {
    PlayLand(CardFace),
    Cast(Option<SpellSelection>),
    Cycle,
}

struct HandChoice {
    card: i32,
    options: Vec<(i32, String, HandAction)>,
    reply: PendingReply,
}

impl SpellSelection {
    fn target(&self, input: PlayerInput) -> Option<Target> {
        self.targets
            .iter()
            .find_map(|&(choice, target)| (input == choice).then_some(target))
    }
}

impl HostedMatch<'_, '_> {
    pub(super) fn receive_player_input(
        &mut self,
        peer: &mut Peer<'_>,
        input: io::Result<Option<PlayerInput>>,
    ) -> io::Result<()> {
        let Some(remote) = &mut self.remote else {
            return Ok(());
        };
        match input {
            Ok(Some(PlayerInput::Concede)) => remote.pending = Some(PlayerInput::Concede),
            Ok(Some(input)) if !remote.has_reply_prompt() && remote.waiting() => {
                remote.pending = Some(input)
            }
            Err(_) if !remote.has_reply_prompt() && remote.waiting() => self.input_error(peer)?,
            _ => {}
        }
        Ok(())
    }

    pub(super) fn advance_with_input(&mut self, peer: &mut Peer<'_>) -> io::Result<bool> {
        let Some(remote) = &mut self.remote else {
            self.play_phase()?;
            return Ok(true);
        };
        let input = remote.pending.take();
        if input == Some(PlayerInput::Concede) && self.game.outcome == Outcome::InProgress {
            self.game.concede(self.info.viewer);
            return Ok(true);
        }
        if remote.damage.is_some() {
            return self.advance_damage_choice(peer);
        }
        if remote.hand.is_some() {
            return self.advance_hand_choice(peer);
        }
        if remote.combat.is_some() {
            return self.advance_declaration(peer, input);
        }
        let Some(holder) = remote.holder(self.game) else {
            self.play_phase()?;
            return Ok(true);
        };
        if holder != self.info.viewer {
            self.play_ai_priority(holder)?;
            return Ok(true);
        }
        let Some(input) = input else {
            if !remote.open {
                self.open_remote_prompt(peer)?;
            }
            return Ok(false);
        };
        if let Some(selection) = &remote.cast {
            let card = selection.card;
            let target = selection.target(input);
            if input == PlayerInput::Cancel {
                remote.cast = None;
                remote.reset_prompt();
                self.clear_target_selection(peer)?;
                self.open_remote_prompt(peer)?;
                return Ok(false);
            }
            if let Some(target) = target
                && let Some(index) = self.hand_index(card)
                && self.cast_hand(index, target)
            {
                let remote = self.remote.as_mut().expect("remote priority");
                remote.cast = None;
                remote.reset_prompt();
                self.keep_priority(holder);
                return Ok(true);
            }
            self.input_error(peer)?;
            return Ok(false);
        }
        match input {
            PlayerInput::Pass => {
                if !self.pass_priority(holder)? {
                    self.play_ai_priority(holder.opponent())?;
                }
                Ok(true)
            }
            PlayerInput::SelectCard(card) => self.select_hand_card(peer, card),
            _ => {
                self.input_error(peer)?;
                Ok(false)
            }
        }
    }

    fn play_ai_priority(&mut self, seat: Seat) -> io::Result<()> {
        let policy = self.policies[seat as usize];
        let game = &mut *self.game;
        let played = self
            .sessions
            .with_session(seat as u64, policy.decision_time, || {
                if game.stack_size() != 0 && game.play_counter_response(Some(seat))? {
                    return Ok(true);
                }
                if let Some(play) = choose_priority_play(game, seat, policy) {
                    game.play_priority_action(seat, play)?;
                    return Ok(true);
                }
                Ok::<_, &'static str>(false)
            })
            .map_err(io::Error::other)?;
        if played {
            self.keep_priority(seat);
        } else {
            self.pass_priority(seat)?;
        }
        Ok(())
    }

    fn keep_priority(&mut self, seat: Seat) {
        let remote = self.remote.as_mut().expect("remote priority");
        remote.round = Some(PriorityRound {
            holder: seat,
            passed: false,
        });
    }

    /// Two successive passes resolve one item or end the phase.
    fn pass_priority(&mut self, holder: Seat) -> io::Result<bool> {
        let remote = self.remote.as_mut().expect("remote priority");
        if remote.round.is_some_and(|round| round.passed) {
            remote.round = None;
            if self.game.stack_size() == 0 {
                if self.game.phase == Phase::Combat {
                    self.advance_combat_window()?;
                } else {
                    self.game.advance().map_err(io::Error::other)?;
                }
            } else {
                self.game
                    .resolve_top_with_ai_targets()
                    .map_err(io::Error::other)?;
            }
            return Ok(true);
        }
        remote.round = Some(PriorityRound {
            holder: holder.opponent(),
            passed: true,
        });
        Ok(false)
    }

    fn hand_index(&self, card: i32) -> Option<usize> {
        self.game
            .player(self.info.viewer)
            .hand
            .iter()
            .position(|c| view::card_id(c).ok() == Some(card))
    }

    fn select_hand_card(&mut self, peer: &mut Peer<'_>, card: i32) -> io::Result<bool> {
        let Some(index) = self.hand_index(card) else {
            self.input_error(peer)?;
            return Ok(false);
        };
        let viewer = self.info.viewer;
        let in_hand = &self.game.player(viewer).hand[index];
        let mut actions = Vec::new();
        for face in [CardFace::Front, CardFace::Back] {
            if self.game.can_play_hand_land(viewer, index, face) {
                let land = in_hand.land_face(face).expect("playable land face");
                actions.push((format!("Play {}", land.name), HandAction::PlayLand(face)));
            }
        }
        if !in_hand.is_land() {
            let label = || format!("Cast {}", in_hand.name);
            if self.game.valid_target(viewer, in_hand, Target::None) {
                if self
                    .game
                    .can_cast_printed_hand_spell(viewer, index, Target::None)
                {
                    actions.push((label(), HandAction::Cast(None)));
                }
            } else {
                let selection = self.spell_selection(card, index)?;
                if !selection.targets.is_empty() {
                    actions.push((label(), HandAction::Cast(Some(selection))));
                }
            }
        }
        if let Some(cost) = in_hand.cycling
            && in_hand.cycling_random_discard.is_none()
            && self.game.can_cycle_hand_card(viewer, index)
        {
            let label = if in_hand.cycling_life > 0 {
                format!("Cycling {cost}, pay {} life", in_hand.cycling_life)
            } else {
                format!("Cycling {cost}")
            };
            actions.push((label, HandAction::Cycle));
        }
        match actions.len() {
            0 => self.input_error(peer)?,
            1 if peer.connection().is_some() => {
                return self.play_hand_action(peer, index, actions.remove(0).1);
            }
            _ => {
                let options = actions
                    .into_iter()
                    .map(|(label, action)| Ok((self.event_id()?, label, action)))
                    .collect::<io::Result<_>>()?;
                let remote = self.remote.as_mut().expect("remote priority");
                remote.hand = Some(HandChoice {
                    card,
                    options,
                    reply: PendingReply::default(),
                });
                remote.reset_prompt();
                self.open_remote_prompt(peer)?;
                if peer.connection().is_none() {
                    return self.advance_hand_choice(peer);
                }
            }
        }
        Ok(false)
    }

    fn send_hand_prompt(&mut self, peer: &mut Peer<'_>) -> io::Result<()> {
        let id = self.event_id()?;
        let choice = self
            .remote
            .as_mut()
            .and_then(|remote| remote.hand.as_mut())
            .expect("hand action choice");
        let card = card_reference(choice.card);
        let options = choice
            .options
            .iter()
            .map(|(ability, label, action)| {
                object(Value::SpellAbility(view::fields(
                    *ability,
                    vec![
                        ("HostCard", card.clone()),
                        ("Description", text(label)),
                        ("CanPlay", object(Value::Boolean(true))),
                        (
                            "SA_IsSpell",
                            object(Value::Boolean(matches!(action, HandAction::Cast(_)))),
                        ),
                    ],
                )))
            })
            .collect();
        let args = [card, object(Value::List(options)), None];
        let response = peer.request(id, "getAbilityToPlay", &args)?;
        choice.reply.open(id);
        if let Some(response) = response {
            choice.reply.receive(id, response);
        }
        Ok(())
    }

    fn advance_hand_choice(&mut self, peer: &mut Peer<'_>) -> io::Result<bool> {
        let remote = self.remote.as_mut().expect("remote priority");
        let choice = remote.hand.as_mut().expect("hand action choice");
        let Some(reply) = choice.reply.take() else {
            if !remote.is_open() {
                self.open_remote_prompt(peer)?;
            }
            return Ok(false);
        };
        let option = match reply.as_deref() {
            None => None,
            Some(Value::SpellAbility(ability)) => choice
                .options
                .iter()
                .position(|(id, _, _)| *id == ability.id),
            _ => None,
        };
        remote.reset_prompt();
        if option.is_none() && reply.is_some() {
            self.input_error(peer)?;
            self.open_remote_prompt(peer)?;
            return Ok(false);
        }
        let mut choice = remote.hand.take().expect("hand action choice");
        if let Some(option) = option
            && let Some(index) = self.hand_index(choice.card)
        {
            let action = choice.options.swap_remove(option).2;
            let played = self.play_hand_action(peer, index, action)?;
            if !played && !self.remote.as_ref().expect("remote priority").is_open() {
                self.open_remote_prompt(peer)?;
            }
            return Ok(played);
        }
        self.open_remote_prompt(peer)?;
        Ok(false)
    }

    fn play_hand_action(
        &mut self,
        peer: &mut Peer<'_>,
        index: usize,
        action: HandAction,
    ) -> io::Result<bool> {
        let played = match action {
            HandAction::PlayLand(face) => self
                .game
                .play_land_face(LandOrigin::Hand(index), face)
                .is_ok(),
            HandAction::Cycle => self.game.cycle(self.info.viewer, index).is_ok(),
            HandAction::Cast(None) => self.cast_hand(index, Target::None),
            HandAction::Cast(Some(selection)) => {
                let remote = self.remote.as_mut().expect("remote priority");
                remote.cast = Some(selection);
                remote.reset_prompt();
                self.open_remote_prompt(peer)?;
                return Ok(false);
            }
        };
        if played {
            self.keep_priority(self.info.viewer);
        } else {
            self.input_error(peer)?;
        }
        Ok(played)
    }

    fn cast_hand(&mut self, index: usize, target: Target) -> bool {
        self.game
            .cast_hand_with_mana(self.info.viewer, index, target, 0, SpellMana::Printed)
            .is_ok()
    }

    fn spell_selection(&self, card: i32, index: usize) -> io::Result<SpellSelection> {
        let caster = self.info.viewer;
        let can_cast = |target| self.game.can_cast_printed_hand_spell(caster, index, target);
        let mut targets = Vec::new();
        for seat in [Seat::One, Seat::Two] {
            let target = Target::Player(seat);
            if can_cast(target) {
                targets.push((PlayerInput::SelectPlayer(seat as i32), target));
            }
            for body in &self.game.player(seat).battlefield {
                let target = Target::Creature {
                    controller: seat,
                    id: body.id,
                };
                if can_cast(target) {
                    targets.push((PlayerInput::SelectCard(view::card_id(&body.card)?), target));
                }
            }
            for graveyard_card in &self.game.player(seat).graveyard {
                if let Some(first) = graveyard_card.graveyard_id {
                    let target = Target::Graveyard {
                        owner: seat,
                        first,
                        second: None,
                    };
                    if can_cast(target) {
                        targets.push((
                            PlayerInput::SelectCard(view::card_id(graveyard_card)?),
                            target,
                        ));
                    }
                }
            }
        }
        for (_, target) in self.game.stack_targets().rev() {
            if can_cast(target) {
                targets.push((
                    PlayerInput::SelectStackItem(view::stack_item_id(target)?),
                    target,
                ));
            }
        }
        Ok(SpellSelection { card, targets })
    }

    pub(super) fn open_remote_prompt(&mut self, peer: &mut Peer<'_>) -> io::Result<()> {
        if self
            .remote
            .as_ref()
            .is_some_and(|remote| remote.hand.is_some())
        {
            self.disable_remote_buttons(peer)?;
            self.send_hand_prompt(peer)?;
            self.remote.as_mut().expect("remote priority").open = true;
            return Ok(());
        }
        if self
            .remote
            .as_ref()
            .is_some_and(|remote| remote.damage.is_some())
        {
            self.disable_remote_buttons(peer)?;
            self.send_damage_prompt(peer)?;
            self.remote.as_mut().expect("remote priority").open = true;
            return Ok(());
        }
        if self
            .remote
            .as_ref()
            .and_then(|remote| remote.combat.as_ref())
            .is_some()
        {
            self.send_combat_prompt(peer)?;
            self.remote.as_mut().expect("remote priority").open = true;
            return Ok(());
        }
        let viewer = player_reference(self.info.viewer as i32);
        let (message, card, enable_ok, cancel, label) =
            match self.remote.as_ref().and_then(|remote| remote.cast.as_ref()) {
                Some(cast) => {
                    let selection = self.wire_selection(cast)?;
                    let card = cast.card;
                    self.send_call(peer, "setSelection", &[selection])?;
                    ("Choose a target.", card_reference(card), false, true, "OK")
                }
                None => ("Play a card or pass priority.", None, true, false, "Pass"),
            };
        self.send_call(
            peer,
            "showPromptMessage",
            &[viewer.clone(), text(message), card],
        )?;
        self.send_buttons(peer, viewer, label, enable_ok, cancel)?;
        self.remote.as_mut().expect("remote priority").open = true;
        Ok(())
    }

    fn wire_selection(&self, cast: &SpellSelection) -> io::Result<Object> {
        let mut cards = Vec::new();
        let mut targets = Vec::new();
        for &(input, _) in &cast.targets {
            match input {
                PlayerInput::SelectPlayer(id) => targets.push(player_reference(id)),
                PlayerInput::SelectCard(id) => cards.push(card_reference(id)),
                PlayerInput::SelectStackItem(id) => {
                    let item = self.stream.snapshot.stack()?.iter().find(|item| {
                        matches!(item.as_deref(), Some(Value::StackItem(fields)) if fields.id == id)
                    }).ok_or_else(|| invalid("missing stack target from the view"))?;
                    targets.push(item.clone());
                }
                _ => unreachable!("expected a target selection"),
            }
        }
        Ok(selection(1, cards, targets))
    }

    pub(super) fn clear_target_selection(&mut self, peer: &mut Peer<'_>) -> io::Result<()> {
        self.send_call(
            peer,
            "setSelection",
            &[selection(0, Vec::new(), Vec::new())],
        )
    }

    pub(super) fn disable_remote_buttons(&mut self, peer: &mut Peer<'_>) -> io::Result<()> {
        self.send_buttons(
            peer,
            player_reference(self.info.viewer as i32),
            "Pass",
            false,
            false,
        )
    }

    pub(super) fn send_buttons(
        &mut self,
        peer: &mut Peer<'_>,
        viewer: Object,
        label: &str,
        enable_ok: bool,
        enable_cancel: bool,
    ) -> io::Result<()> {
        self.send_buttons_with_cancel(
            peer,
            viewer,
            label,
            enable_ok,
            enable_cancel.then_some("Cancel"),
        )
    }

    pub(super) fn send_buttons_with_cancel(
        &mut self,
        peer: &mut Peer<'_>,
        viewer: Object,
        label: &str,
        enable_ok: bool,
        cancel_label: Option<&str>,
    ) -> io::Result<()> {
        self.send_call(
            peer,
            "updateButtons",
            &button_arguments(viewer, label, enable_ok, cancel_label),
        )
    }

    pub(super) fn input_error(&mut self, peer: &mut Peer<'_>) -> io::Result<()> {
        self.send_call(peer, "flashIncorrectAction", &[])
    }

    pub(super) fn send_call(
        &mut self,
        peer: &mut Peer<'_>,
        method: &str,
        args: &[Object],
    ) -> io::Result<()> {
        let id = self.event_id()?;
        peer.call(id, method, args)
    }
}

pub(super) fn button_arguments(
    viewer: Object,
    label: &str,
    enable_ok: bool,
    cancel_label: Option<&str>,
) -> [Object; 6] {
    [
        viewer,
        text(label),
        text(cancel_label.unwrap_or_default()),
        object(Value::Boolean(enable_ok)),
        object(Value::Boolean(cancel_label.is_some())),
        object(Value::Boolean(enable_ok)),
    ]
}

pub(super) fn selection(count: i32, cards: Vec<Object>, targets: Vec<Object>) -> Object {
    marked_selection(count, cards, targets, Vec::new(), Vec::new())
}

pub(super) fn marked_selection(
    count: i32,
    cards: Vec<Object>,
    targets: Vec<Object>,
    chosen: Vec<Object>,
    actionable: Vec<Object>,
) -> Object {
    wire_record(
        Class::Selection,
        vec![
            object(Value::Integer(count)),
            object(Value::Integer(count)),
            object(Value::List(actionable)),
            object(Value::List(cards)),
            object(Value::List(chosen)),
            object(Value::List(targets)),
        ],
    )
}

fn object(value: Value) -> Object {
    Some(Arc::new(value))
}

pub(super) fn text(value: &str) -> Object {
    object(Value::Text(value.into()))
}
