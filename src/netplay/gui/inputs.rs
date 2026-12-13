use super::{Arguments, GuiEvent, InlineArguments};
use crate::netplay::{
    invalid,
    object_stream::{Class, Object, TrackedView, Value, wire_record},
};
use std::{io, sync::Arc};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PlayerInput {
    Pass,
    Cancel,
    SelectCard(i32),
    SelectPlayer(i32),
    SelectStackItem(i32),
    AlphaStrike,
    Concede,
}

impl GuiEvent {
    /// Select a single card already tracked by the host for this match.
    pub fn with_card_selection(id: i32, card_id: i32) -> io::Result<Self> {
        Ok(Self {
            id,
            method: "selectCard".to_owned(),
            arguments: Arguments::Inline(InlineArguments::from_objects(&[
                card_reference(card_id),
                None,
                None,
            ])?),
        })
    }

    /// Select a player already tracked by the host for this match.
    pub fn with_player_selection(id: i32, player_id: i32) -> io::Result<Self> {
        Ok(Self {
            id,
            method: "selectPlayer".to_owned(),
            arguments: Arguments::Inline(InlineArguments::from_objects(&[
                player_reference(player_id),
                None,
            ])?),
        })
    }

    pub(in crate::netplay) fn player_input(&self) -> io::Result<Option<PlayerInput>> {
        match self.method.as_str() {
            "selectButtonOk" | "selectButtonCancel" | "alphaStrike" | "concede" => {
                if !self.object_arguments()?.is_empty() {
                    return Err(invalid("button command carries arguments"));
                }
                Ok(Some(match self.method.as_str() {
                    "concede" => PlayerInput::Concede,
                    "selectButtonCancel" => PlayerInput::Cancel,
                    "alphaStrike" => PlayerInput::AlphaStrike,
                    _ => PlayerInput::Pass,
                }))
            }
            "selectCard" => {
                let [card, others, trigger] = self
                    .object_arguments()?
                    .try_into()
                    .map_err(|_| invalid("expected three card selection arguments"))?;
                let single = match others.as_deref() {
                    None => true,
                    Some(Value::List(list) | Value::ImmutableList { entries: list, .. }) => {
                        list.is_empty()
                    }
                    _ => false,
                };
                if !single || trigger.is_some() {
                    return Err(invalid("expected a single card selection"));
                }
                let id = selected_id(card.as_deref(), 0)?;
                Ok(Some(PlayerInput::SelectCard(id)))
            }
            "selectPlayer" => {
                let [player, None]: [Object; 2] = self
                    .object_arguments()?
                    .try_into()
                    .map_err(|_| invalid("expected two player selection arguments"))?
                else {
                    return Err(invalid("unexpected player selection trigger"));
                };
                Ok(Some(PlayerInput::SelectPlayer(selected_id(
                    player.as_deref(),
                    1,
                )?)))
            }
            "selectStackItem" => {
                let [item] = self
                    .object_arguments()?
                    .try_into()
                    .map_err(|_| invalid("expected one stack selection argument"))?;
                match item.as_deref() {
                    Some(Value::StackItem(fields)) => {
                        Ok(Some(PlayerInput::SelectStackItem(fields.id)))
                    }
                    _ => Err(invalid("expected a stack item")),
                }
            }
            _ => Ok(None),
        }
    }
}

pub(in crate::netplay) fn card_reference(id: i32) -> Object {
    view_reference(id, 0)
}

pub(in crate::netplay) fn player_reference(id: i32) -> Object {
    view_reference(id, 1)
}

fn view_reference(id: i32, tag: i8) -> Object {
    wire_record(
        Class::IdRef,
        vec![
            Some(Arc::new(Value::Integer(id))),
            Some(Arc::new(Value::Byte(tag))),
        ],
    )
}

pub(in crate::netplay) fn selected_card_id(value: Option<&Value>) -> io::Result<i32> {
    selected_id(value, 0)
}

fn selected_id(value: Option<&Value>, tag: i8) -> io::Result<i32> {
    match value {
        Some(Value::Record(record))
            if record.class_name() == Class::IdRef.name()
                && record.field("typeTag") == Some(&Value::Byte(tag)) =>
        {
            match record.field("id") {
                Some(Value::Integer(id)) => Ok(*id),
                _ => Err(invalid("missing selected view ID")),
            }
        }
        Some(Value::TrackedView(view)) => match (tag, view.as_ref()) {
            (0, TrackedView::Card { fields, .. }) | (1, TrackedView::Player(fields)) => {
                Ok(fields.id)
            }
            _ => Err(invalid("unexpected selected view type")),
        },
        _ => Err(invalid("missing selected view")),
    }
}
