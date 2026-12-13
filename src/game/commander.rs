//! Commander designation belongs to the physical card and survives zone and controller changes.
use super::{Card, Game, Player, Seat};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CommanderId {
    pub owner: Seat,
    pub index: usize,
}

#[derive(PartialEq, Clone, Debug)]
pub struct Commander<'a> {
    pub color_identity: u8,
    pub name: &'a str,
    pub command_casts: u32,
    /// The local controller's choice on a move to hand, library, graveyard or exile.
    pub return_to_command: bool,
}

impl Player<'_> {
    pub fn commander_color_identity(&self) -> u8 {
        self.commanders
            .iter()
            .fold(0, |identity, commander| identity | commander.color_identity)
    }
}

impl<'a> Game<'a> {
    pub fn commander_game(
        mut players: [Player<'a>; 2],
        leaders: [Vec<Card<'a>>; 2],
    ) -> Result<Self, &'static str> {
        Self::prepare_commanders(&mut players, leaders)?;
        Ok(Self::new(players))
    }
    pub(crate) fn prepare_commanders(
        players: &mut [Player<'a>],
        leaders: impl IntoIterator<Item = Vec<Card<'a>>, IntoIter: ExactSizeIterator>,
    ) -> Result<(), &'static str> {
        let leaders = leaders.into_iter();
        if players.len() != leaders.len() || players.len() > Seat::MAX {
            return Err("expected commanders for each seated player");
        }
        for ((&seat, p), cards) in Seat::ALL.iter().zip(players).zip(leaders) {
            if !(1..=2).contains(&cards.len()) {
                return Err("expected one or two commanders per seat");
            }
            p.starting_life = 40;
            p.life = p.starting_life;
            if p.commander_plan.is_none() {
                p.commander_plan = Some(std::sync::Arc::new(
                    crate::commander_plan::CommanderPlan::for_cards(
                        &cards,
                        p.library
                            .iter()
                            .chain(&p.hand)
                            .chain(p.battlefield.iter().map(|b| &b.card))
                            .map(|c| c.script),
                    ),
                ));
            }
            for (index, mut card) in cards.into_iter().enumerate() {
                card.commander = Some(CommanderId { owner: seat, index });
                p.commanders.push(Commander {
                    color_identity: crate::deck::Printed::read(card.script)
                        .map_or(card.colors, |p| p.identity),
                    name: card.name,
                    command_casts: 0,
                    return_to_command: true,
                });
                p.command_zone.push(card);
            }
        }
        Ok(())
    }
    /// Update the damage record. As in Forge, state-based checks run when the damage step finishes.
    pub fn record_commander_damage(
        &mut self,
        recipient: Seat,
        id: CommanderId,
        amount: u32,
    ) -> Result<(), &'static str> {
        if self.player(id.owner).commanders.get(id.index).is_none() {
            return Err("unknown commander");
        }
        self.player_mut(recipient)
            .record_commander_damage(id, amount);
        Ok(())
    }
    pub fn set_commander_return(
        &mut self,
        id: CommanderId,
        enabled: bool,
    ) -> Result<(), &'static str> {
        self.player_mut(id.owner)
            .commanders
            .get_mut(id.index)
            .ok_or("unknown commander")?
            .return_to_command = enabled;
        Ok(())
    }
    pub(super) fn commander_tax(&self, card: &Card) -> Result<u32, &'static str> {
        card.commander.map_or(Ok(0), |id| {
            self.player(id.owner)
                .commanders
                .get(id.index)
                .ok_or("unknown commander")?
                .command_casts
                .checked_mul(2)
                .ok_or("commander tax overflow")
        })
    }
}

impl Player<'_> {
    pub fn damage_from(&self, id: CommanderId) -> u32 {
        self.commander_damage
            .iter()
            .find(|(source, _)| *source == id)
            .map_or(0, |(_, amount)| *amount)
    }
    pub fn record_commander_damage(&mut self, id: CommanderId, amount: u32) {
        if let Some((_, total)) = self
            .commander_damage
            .iter_mut()
            .find(|(source, _)| *source == id)
        {
            *total = total.saturating_add(amount);
        } else if amount > 0 {
            self.commander_damage.push((id, amount));
        }
    }
    pub(super) fn resolve_commander_returns(&mut self) {
        for id in self.pending_commander_returns.drain(..) {
            if self.commanders[id.index].return_to_command {
                for zone in [&mut self.graveyard, &mut self.exile] {
                    if let Some(i) = zone.iter().position(|c| c.commander == Some(id)) {
                        let mut card = zone.remove(i);
                        card.exile_cast_by = None;
                        card.draw_exile_link = None;
                        card.face_down = false;
                        card.exiled_by = None;
                        card.exile_id = None;
                        card.silver_counters = 0;
                        card.void_counters = 0;
                        card.graveyard_id = None;
                        self.command_zone.push(card);
                        break;
                    }
                }
            }
        }
    }
}

/// Permission created only by a resolving effect that names this object in exile.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ExileCast {
    pub(super) id: u64,
    pub(super) owner: Option<Seat>,
    pub(super) permission: ExilePermission,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum ExilePermission {
    Printed,
    Free,
    Suspend,
    Madness,
}
/// Alternative costs paid by the caster for a card in a different player's graveyard.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum GraveyardCost {
    Printed,
    FlashbackMana,
    FlashbackSacrifice(u64),
    FlashbackThree([u64; 3]),
}

/// A spell selected by a resolving play effect, bound to one visit to the owner's graveyard.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct GraveyardPlay {
    pub(super) owner: Seat,
    pub(super) id: u64,
    pub(super) free: bool,
    pub(super) exile_instants_and_sorceries: bool,
}
/// A resolving ability's permission to play a particular card among the top cards.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct LibraryPlay {
    pub(super) visit: super::control::Visit,
    pub(super) look: usize,
}

impl LibraryPlay {
    pub(super) fn index(self, library: &[Card]) -> Option<usize> {
        let first = library.len().saturating_sub(self.look);
        library[first..]
            .iter()
            .rposition(|card| self.visit.matches_card(card))
            .map(|offset| first + offset)
    }
}

/// A resolving ability's permission to cast a particular sideboard card.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SideboardPlay(pub(super) super::control::Visit);

impl SideboardPlay {
    pub(super) fn index(self, cards: &[Card]) -> Option<usize> {
        cards.iter().position(|card| self.0.matches_card(card))
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CastFrom {
    Hand(usize),
    Command(usize),
    EffectExile(ExileCast),
    Deferred(u64),
    Airbent(u64),
    Flashback {
        index: usize,
        sacrifice: u64,
    },
    FlashbackThree {
        index: usize,
        sacrifices: [u64; 3],
    },
    ManaFlashback(usize),
    Graveyard(u64),
    Escape {
        owner: Seat,
        id: u64,
    },
    GrantedEscape {
        owner: Seat,
        id: u64,
        exiles: u16,
    },
    OtherGraveyard {
        owner: Seat,
        id: u64,
        cost: GraveyardCost,
    },
    CreatureGraveyard {
        owner: Seat,
        id: u64,
        cost: super::CreatureCastCost,
    },
    EffectGraveyard(GraveyardPlay),
    GrantedExile {
        owner: Seat,
        id: u64,
    },
    FreeExile {
        owner: Seat,
        id: u64,
    },
    LibraryTop,
    EffectLibrary(LibraryPlay),
    EffectSideboard(SideboardPlay),
}
impl CastFrom {
    pub(crate) fn sacrifices(&self) -> &[u64] {
        match self {
            Self::Flashback { sacrifice, .. }
            | Self::OtherGraveyard {
                cost: GraveyardCost::FlashbackSacrifice(sacrifice),
                ..
            } => std::slice::from_ref(sacrifice),
            Self::FlashbackThree { sacrifices, .. }
            | Self::OtherGraveyard {
                cost: GraveyardCost::FlashbackThree(sacrifices),
                ..
            } => sacrifices,
            _ => &[],
        }
    }
    pub(crate) fn is_flashback(self) -> bool {
        matches!(
            self,
            Self::Flashback { .. }
                | Self::FlashbackThree { .. }
                | Self::ManaFlashback(_)
                | Self::OtherGraveyard {
                    cost: GraveyardCost::FlashbackMana
                        | GraveyardCost::FlashbackSacrifice(_)
                        | GraveyardCost::FlashbackThree(_),
                    ..
                }
        )
    }
    pub(crate) fn mana_cost(self, card: &Card) -> Option<super::ManaCost> {
        match self {
            Self::Flashback { .. }
            | Self::FlashbackThree { .. }
            | Self::OtherGraveyard {
                cost: GraveyardCost::FlashbackSacrifice(_) | GraveyardCost::FlashbackThree(_),
                ..
            } => None,
            Self::ManaFlashback(_)
            | Self::OtherGraveyard {
                cost: GraveyardCost::FlashbackMana,
                ..
            } => card.flashback_mana,
            Self::EffectGraveyard(GraveyardPlay { free: true, .. })
            | Self::EffectLibrary(_)
            | Self::EffectSideboard(_)
            | Self::FreeExile { .. } => Some(super::ManaCost::ZERO),
            Self::Escape { .. } => card.escape.as_deref().map(|(mana, _)| *mana),
            Self::CreatureGraveyard { cost, .. } => card.graveyard_keyword_cost(cost.keyword()),
            Self::Deferred(_) => Some(card.deferral.as_deref()?.cast_cost()),
            Self::Airbent(_) => Some(super::ManaCost::generic(2)),
            Self::EffectExile(ExileCast {
                permission: ExilePermission::Madness,
                ..
            }) => card.madness_cost,
            Self::EffectExile(ExileCast {
                permission: ExilePermission::Free | ExilePermission::Suspend,
                ..
            }) => Some(super::ManaCost::ZERO),
            _ if card.no_mana_cost => None,
            _ => Some(card.cost),
        }
    }
    pub(super) fn card_mut<'p, 'a>(self, p: &'p mut Player<'a>) -> Option<&'p mut Card<'a>> {
        match self {
            Self::Escape { .. }
            | Self::GrantedEscape { .. }
            | Self::CreatureGraveyard { .. }
            | Self::OtherGraveyard { .. }
            | Self::EffectGraveyard(_)
            | Self::GrantedExile { .. }
            | Self::FreeExile { .. } => None,
            Self::Hand(i) => p.hand.get_mut(i),
            Self::LibraryTop => {
                if p.can_cast_library_top() {
                    p.library.last_mut()
                } else {
                    None
                }
            }
            Self::EffectLibrary(grant) => {
                let i = grant.index(&p.library)?;
                p.library.get_mut(i)
            }
            Self::EffectSideboard(grant) => {
                let i = grant.index(&p.sideboard)?;
                p.sideboard.get_mut(i)
            }
            Self::Command(i) => p.command_zone.get_mut(i),
            Self::Graveyard(id) => {
                let i = p
                    .graveyard
                    .iter()
                    .position(|c| c.graveyard_id == Some(id) && p.may_recast(c))?;
                p.graveyard.get_mut(i)
            }
            Self::EffectExile(from) => p.exile.iter_mut().find(|c| c.exile_id == Some(from.id)),
            Self::Airbent(id) => {
                if !p.has_effect(super::player_effect::PlayerEffect::Airbent { exile_id: id }) {
                    return None;
                }
                p.exile
                    .iter_mut()
                    .find(|c| c.exile_id == Some(id) && c.has_spell_ability() && !c.is_land())
            }
            Self::Deferred(id) => p
                .exile
                .iter_mut()
                .find(|c| c.exile_id == Some(id) && c.deferred_on_turn.is_some()),
            Self::Flashback { index, .. }
            | Self::FlashbackThree { index, .. }
            | Self::ManaFlashback(index) => p.graveyard.get_mut(index),
        }
    }
    /// Inspect a source in the supplied player's zones. Use `card_in` when a cast can refer to another player's card.
    pub fn card<'p, 'a>(self, p: &'p Player<'a>) -> Option<&'p Card<'a>> {
        match self {
            Self::Escape { .. }
            | Self::GrantedEscape { .. }
            | Self::CreatureGraveyard { .. }
            | Self::OtherGraveyard { .. }
            | Self::EffectGraveyard(_)
            | Self::GrantedExile { .. }
            | Self::FreeExile { .. } => None,
            Self::Hand(i) => p.hand.get(i),
            Self::LibraryTop => {
                if p.can_cast_library_top() {
                    p.library.last()
                } else {
                    None
                }
            }
            Self::EffectLibrary(grant) => p.library.get(grant.index(&p.library)?),
            Self::EffectSideboard(grant) => p.sideboard.get(grant.index(&p.sideboard)?),
            Self::Command(i) => p.command_zone.get(i),
            Self::Graveyard(id) => p
                .graveyard
                .iter()
                .find(|c| c.graveyard_id == Some(id) && p.may_recast(c)),
            Self::EffectExile(from) => p.exile.iter().find(|c| c.exile_id == Some(from.id)),
            Self::Airbent(id) => {
                if !p.has_effect(super::player_effect::PlayerEffect::Airbent { exile_id: id }) {
                    return None;
                }
                p.exile
                    .iter()
                    .find(|c| c.exile_id == Some(id) && c.has_spell_ability() && !c.is_land())
            }
            Self::Deferred(id) => p
                .exile
                .iter()
                .find(|c| c.exile_id == Some(id) && c.deferred_on_turn.is_some()),
            Self::Flashback { index, .. }
            | Self::FlashbackThree { index, .. }
            | Self::ManaFlashback(index) => p.graveyard.get(index),
        }
    }
}
