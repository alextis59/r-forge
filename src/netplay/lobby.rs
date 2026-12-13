//! Lobby configuration messages and host-side authorization.
mod snapshot;
mod wire;
pub use snapshot::LobbySnapshot;

use super::{JavaString, text::for_display};
use std::collections::BTreeSet;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SlotType {
    Local,
    Ai,
    Open,
    Remote,
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum AiOption {
    HybridSimulation,
    FullSimulation,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct SlotSettings {
    pub name: Option<JavaString>,
    pub avatar: Option<i32>,
    pub sleeve: Option<i32>,
    pub team: Option<i32>,
    pub ready: Option<bool>,
    pub dev_mode: Option<bool>,
    pub archenemy: Option<bool>,
    pub avatar_vanguard: Option<JavaString>,
    pub deck_name: Option<JavaString>,
    pub planar_deck_name: Option<JavaString>,
    pub scheme_deck_name: Option<JavaString>,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Update {
    pub settings: SlotSettings,
    pub slot_type: Option<SlotType>,
    pub ai_options: Option<BTreeSet<AiOption>>,
    pub ai_profile: Option<JavaString>,
}

impl Update {
    /// Clear the fields that a host owns and report whether any were present.
    pub fn clear_server_owned_fields(&mut self) -> bool {
        let had_slot_type = self.slot_type.take().is_some();
        let had_options = self.ai_options.take().is_some();
        let had_profile = self.ai_profile.take().is_some();
        had_slot_type || had_options || had_profile
    }
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct ConnectionId(pub u64);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct AppliedUpdate {
    pub changed: bool,
    pub cleared_server_fields: bool,
}

/// A slot and its connection binding are assigned by the host.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HostSlot {
    connection: Option<ConnectionId>,
    state: Update,
}

impl HostSlot {
    pub fn new(state: Update, connection: Option<ConnectionId>) -> Self {
        Self { connection, state }
    }

    pub fn rebind(&mut self, connection: Option<ConnectionId>) {
        self.connection = connection;
    }

    pub fn state(&self) -> &Update {
        &self.state
    }

    /// The connection ID comes from the authenticated connection, outside the serialized event.
    pub fn apply_remote_update(
        &mut self,
        connection: ConnectionId,
        mut update: Update,
        max_name_units: usize,
    ) -> Result<AppliedUpdate, &'static str> {
        if self.state.slot_type != Some(SlotType::Remote) || self.connection != Some(connection) {
            return Err("this connection does not own the lobby slot");
        }

        let cleared_server_fields = update.clear_server_owned_fields();
        let SlotSettings {
            name,
            avatar,
            sleeve,
            team,
            ready,
            dev_mode,
            archenemy,
            avatar_vanguard,
            deck_name,
            planar_deck_name,
            scheme_deck_name,
        } = update.settings;
        let settings = &mut self.state.settings;
        let changed = [
            replace_present(
                &mut settings.name,
                for_display(name.as_ref(), max_name_units),
            ),
            replace_present(&mut settings.avatar, avatar.filter(|n| *n != -1)),
            replace_present(&mut settings.sleeve, sleeve.filter(|n| *n != -1)),
            replace_present(&mut settings.team, team.filter(|n| *n != -1)),
            replace_present(&mut settings.ready, ready),
            replace_present(&mut settings.dev_mode, dev_mode),
            replace_present(&mut settings.archenemy, archenemy),
            replace_present(&mut settings.avatar_vanguard, avatar_vanguard),
            replace_present(&mut settings.deck_name, deck_name),
            replace_present(&mut settings.planar_deck_name, planar_deck_name),
            replace_present(&mut settings.scheme_deck_name, scheme_deck_name),
        ];
        Ok(AppliedUpdate {
            changed: changed.contains(&true),
            cleared_server_fields,
        })
    }
}

fn replace_present<T: Eq>(state: &mut Option<T>, update: Option<T>) -> bool {
    if update.is_some() && *state != update {
        *state = update;
        return true;
    }
    false
}
