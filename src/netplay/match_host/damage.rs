use super::{HostedMatch, Peer, PendingReply, priority::text};
use crate::{
    game::{
        card_identity::CardId,
        human_combat::{Answer, Defender, Prompt, View},
    },
    netplay::{
        gui::{card_reference, player_reference, selected_card_id},
        object_stream::{Object, Value},
    },
};
use std::{io, sync::Arc};

pub(super) struct DamageChoice {
    prompt: Prompt,
    accepted: Vec<Option<Answer>>,
    pub(super) reply: PendingReply,
}

impl HostedMatch<'_, '_> {
    pub(super) fn start_damage_step(&mut self) -> io::Result<()> {
        if self.game.active != self.info.viewer {
            return self.game.advance_combat_damage().map_err(io::Error::other);
        }
        if let Some(prompt) = self
            .game
            .advance_combat_damage_with_replies(&[])
            .map_err(io::Error::other)?
        {
            let remote = self.remote.as_mut().expect("remote priority");
            remote.damage = Some(DamageChoice {
                prompt,
                accepted: Vec::new(),
                reply: PendingReply::default(),
            });
        }
        Ok(())
    }

    pub(super) fn send_damage_prompt(&mut self, peer: &mut Peer<'_>) -> io::Result<()> {
        let damage = self
            .remote
            .as_ref()
            .and_then(|remote| remote.damage.as_ref())
            .expect("combat damage choice");
        let prompt = &damage.prompt;
        let card = |id: CardId| {
            i32::try_from(id.get())
                .map(card_reference)
                .map_err(io::Error::other)
        };
        let attacker = card(prompt.attacker)?;
        let blockers = prompt
            .blockers
            .iter()
            .copied()
            .map(card)
            .collect::<io::Result<_>>()?;
        let defender = match prompt.defender {
            Some(Defender::Player(seat)) => player_reference(seat as i32),
            Some(Defender::Card(id) | Defender::Battle(id)) => card(id)?,
            None => None,
        };
        let args = [
            attacker,
            object(Value::List(blockers)),
            object(Value::Integer(i32::from(prompt.damage))),
            defender,
            object(Value::Boolean(prompt.override_order)),
            object(Value::Boolean(prompt.may_skip)),
        ];
        let id = self.event_id()?;
        let response = peer.request(id, "assignCombatDamage", &args)?;
        let reply = &mut self
            .remote
            .as_mut()
            .and_then(|remote| remote.damage.as_mut())
            .expect("combat damage choice")
            .reply;
        reply.open(id);
        if let Some(response) = response {
            reply.receive(id, response);
        }
        Ok(())
    }

    pub(super) fn advance_damage_choice(&mut self, peer: &mut Peer<'_>) -> io::Result<bool> {
        let remote = self.remote.as_mut().expect("remote priority");
        let damage = remote.damage.as_mut().expect("combat damage choice");
        let Some(reply) = damage.reply.take() else {
            if !remote.is_open() {
                self.open_remote_prompt(peer)?;
            }
            return Ok(false);
        };
        let mut failure = None;
        match assignment_reply(&damage.prompt, reply.as_deref()) {
            Ok(answer) => {
                damage.accepted.push(answer);
                match self
                    .game
                    .advance_combat_damage_with_replies(&damage.accepted)
                {
                    Ok(None) => {
                        remote.damage = None;
                        remote.reset_prompt();
                        return Ok(true);
                    }
                    Ok(Some(prompt)) => damage.prompt = prompt,
                    Err(message) => {
                        damage.accepted.pop();
                        failure = Some(message);
                    }
                }
            }
            Err(message) => failure = Some(message),
        }
        remote.reset_prompt();
        if let Some(message) = failure {
            self.send_call(
                peer,
                "showErrorDialog",
                &[text(message), text("Combat damage")],
            )?;
        }
        self.open_remote_prompt(peer)?;
        Ok(false)
    }
}

fn assignment_reply(
    prompt: &Prompt,
    value: Option<&Value>,
) -> Result<Option<Answer>, &'static str> {
    let entries = match value {
        None if prompt.may_skip => return Ok(None),
        None => return Err("Assign damage to continue."),
        Some(Value::EmptyMap) => &[][..],
        Some(
            Value::Map(entries) | Value::CompactMap(entries) | Value::LinkedMap { entries, .. },
        ) => entries,
        _ => return Err("Expected assignments by damage recipient."),
    };
    let mut answer = Answer::new();
    for (recipient, amount) in entries {
        let id = if recipient.is_some() {
            Some(selected_card_id(recipient.as_deref()).map_err(|_| "Invalid damage recipient.")?)
        } else {
            None
        };
        let recipient = match id {
            None | Some(-1) if prompt.defender.is_some() => None,
            Some(id) => {
                let blocker = prompt
                    .blockers
                    .iter()
                    .copied()
                    .find(|card| i32::try_from(card.get()) == Ok(id))
                    .ok_or("Choose a creature blocking this attacker.")?;
                Some(View::Card(blocker))
            }
            _ => return Err("This attack has no defending player or permanent."),
        };
        let Some(Value::Integer(amount)) = amount.as_deref() else {
            return Err("Expected a whole number for each assignment.");
        };
        let amount = u16::try_from(*amount).map_err(|_| "Invalid amount of damage.")?;
        if answer.insert(recipient, amount).is_some() {
            return Err("Assign each damage recipient once.");
        }
    }
    Ok(Some(answer))
}

fn object(value: Value) -> Object {
    Some(Arc::new(value))
}
