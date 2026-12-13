//! Player designations that Forge represents with effect cards in the command zone.
use super::{Card, Game, Player, Seat};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EmblemTrigger {
    ExileOnDraw,
    OpponentUpkeepSacrifice,
    DrawAndDiscardHand(u16),
    ArtifactToGraveyard,
    CreatureDies,
    PoisonOnCreatureOrWalkerCast(u16),
    DamageOnSpellCast(u16),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PlayerEffect {
    Keyword,
    Emblem {
        trigger: Option<EmblemTrigger>,
        prevent_all_but_one: bool,
        timestamp: u64,
    },
    PreventAllDamageTo(super::depths::PermanentRef),
    PreventCombatDamage,
    PreventNonWolfCombatDamage,
    PreventDamageToController,
    PreventSourceOnce(super::source_choice::Shield),
    AmassSubtype {
        target: super::depths::PermanentRef,
        kind: super::amass::ArmyType,
    },
    CityBlessing,
    Monarch,
    Initiative,
    Undercity(super::initiative::Room),
    EnduringStory,
    PreventBlocking(u16),
    CannotCast(Seat),
    CounterFirstSpell(u16),
    CannotGainLife {
        players: u8,
    },
    SorceriesHaveFlash,
    BonusLandMana(super::land_types::LandManaTrigger),
    ShamansTrance,
    ChannelMana(u16),
    SplitDamage(super::split_damage::Shield),
    NextHandSpell,
    ReturnResolvingSpell {
        spell: u64,
        parent: super::card_identity::CardId,
    },
    NoAttacks,
    Skip {
        step: super::skipped_step::Step,
        remaining: u16,
    },
    DiscountSpells {
        types: u16,
        amount: u16,
    },
    AdditionalLandPlays(u16),
    UnlimitedHand,
    PlayExiledThisTurn {
        owner: Seat,
        exile_id: u64,
    },
    PlayExiledFreeThisTurn {
        owner: Seat,
        exile_id: u64,
    },
    PlaySearchResult {
        owner: Seat,
        exile_id: u64,
    },
    CastExiledThisTurn {
        owner: Seat,
        exile_id: u64,
        spend_as_any_type: bool,
    },
    Warped {
        exile_id: u64,
        turn: u32,
    },
    Airbent {
        exile_id: u64,
    },
    Adventure {
        owner: Seat,
        exile_id: u64,
    },
    PreparedSpell {
        exile_id: u64,
    },
    Heist {
        owner: Seat,
        exile_id: u64,
    },
    CombatRestriction {
        target: super::depths::PermanentRef,
        prevent_damage: bool,
    },
    PhaseUntilLeaves {
        source: super::depths::PermanentRef,
        target: super::depths::PermanentRef,
    },
}

impl PlayerEffect {
    fn name(self) -> &'static str {
        match self {
            Self::AmassSubtype { .. } => "Amass Effect",
            Self::Emblem { .. } => "Emblem",
            Self::PreventAllDamageTo(_)
            | Self::PreventCombatDamage
            | Self::PreventNonWolfCombatDamage
            | Self::PreventDamageToController
            | Self::PreventSourceOnce(_) => "Effect",
            Self::BonusLandMana(_) | Self::ChannelMana(_) => "Effect",
            Self::Keyword => "Keyword Effects",
            Self::CityBlessing => "City's Blessing",
            Self::Monarch => "The Monarch",
            Self::Initiative => "The Initiative",
            Self::Undercity(_) => "Undercity",
            Self::Adventure { .. } => "Adventure",
            Self::Airbent { .. } => "Airbend",
            Self::Warped { .. } => "Warped",
            Self::PreparedSpell { .. } => "Prepared Spell",
            Self::Heist { .. } => "Heist Effect",
            Self::PhaseUntilLeaves { .. } => "Oubliette's Effect",
            Self::CombatRestriction { .. }
            | Self::SplitDamage(_)
            | Self::PlayExiledThisTurn { .. }
            | Self::PlayExiledFreeThisTurn { .. }
            | Self::PlaySearchResult { .. }
            | Self::CastExiledThisTurn { .. }
            | Self::NextHandSpell
            | Self::ReturnResolvingSpell { .. }
            | Self::ShamansTrance
            | Self::CannotCast(_)
            | Self::CounterFirstSpell(_)
            | Self::CannotGainLife { .. }
            | Self::SorceriesHaveFlash
            | Self::NoAttacks
            | Self::Skip { .. }
            | Self::PreventBlocking(_)
            | Self::DiscountSpells { .. }
            | Self::UnlimitedHand
            | Self::AdditionalLandPlays(_) => "Effect",
            Self::EnduringStory => "An Enduring Story",
        }
    }
}

impl super::Player<'_> {
    pub fn command_mana_sources(&self) -> impl Iterator<Item = &Card<'_>> {
        self.command_zone
            .iter()
            .filter(|c| matches!(c.player_effect, Some(PlayerEffect::ChannelMana(_))))
    }
    pub(crate) fn channel_life_floor(&self) -> Option<u16> {
        self.command_mana_sources()
            .filter_map(|c| match c.player_effect {
                Some(PlayerEffect::ChannelMana(floor)) => Some(floor),
                _ => None,
            })
            .min()
    }
}

impl Game<'_> {
    /// Activate Channel's command-zone mana ability while it lasts. Each activation resolves immediately.
    pub fn activate_channel_mana(&mut self, seat: Seat) -> Result<(), &'static str> {
        if self.outcome != super::Outcome::InProgress {
            return Err("game over");
        }
        let p = self.player_mut(seat);
        if p.channel_life_floor().is_none() || !p.can_pay_life(1) {
            return Err("cannot pay for Channel mana");
        }
        self.change_life(seat, -1);
        self.player_mut(seat)
            .mana_pool
            .push(1 << super::Color::Colorless as u8);
        self.check_losses();
        Ok(())
    }
}

impl Player<'_> {
    pub fn remaining_land_plays(&self) -> u32 {
        let base = if self.seen_extra_land_plays {
            let mut plays = 1u32;
            for body in &self.battlefield {
                if body.card.unlimited_land_plays {
                    return u32::MAX;
                }
                plays = plays.saturating_add(u32::from(body.card.extra_land_plays));
            }
            plays
        } else {
            1
        };
        self.command_zone
            .iter()
            .filter_map(|c| match c.player_effect {
                Some(PlayerEffect::AdditionalLandPlays(n)) => Some(u32::from(n)),
                _ => None,
            })
            .fold(base, u32::saturating_add)
            .saturating_sub(self.lands_played_this_turn)
    }
    pub fn has_effect(&self, effect: PlayerEffect) -> bool {
        self.command_zone
            .iter()
            .any(|c| c.player_effect == Some(effect))
    }

    pub fn has_unlimited_hand(&self) -> bool {
        self.has_effect(PlayerEffect::UnlimitedHand)
            || self.battlefield.iter().any(|body| body.card.unlimited_hand)
    }
}

impl<'a> Game<'a> {
    pub(super) fn refresh_land_mana_triggers(&mut self) {
        let active: Vec<_> = self
            .players
            .iter()
            .flat_map(|p| &p.command_zone)
            .filter_map(|c| match c.player_effect {
                Some(PlayerEffect::BonusLandMana(rule)) => Some(rule),
                _ => None,
            })
            .collect();
        for p in &mut self.players {
            p.land_mana_triggers.clone_from(&active);
        }
    }

    pub(super) fn insert_command_card(&mut self, seat: Seat, card: Card<'a>) {
        if let Some(PlayerEffect::BonusLandMana(rule)) = card.player_effect {
            for p in &mut self.players {
                p.land_mana_triggers.push(rule);
            }
        }
        self.player_mut(seat).command_zone.push(card);
    }

    pub(super) fn queue_draw_discard_emblems(&mut self) {
        for seat in self.turn_players() {
            self.stack.triggers(
                seat,
                self.players[seat as usize]
                    .command_zone
                    .iter()
                    .filter_map(|card| {
                        let Some(PlayerEffect::Emblem {
                            trigger: Some(EmblemTrigger::DrawAndDiscardHand(n)),
                            ..
                        }) = card.player_effect
                        else {
                            return None;
                        };
                        match self.phase {
                            super::Phase::Draw => Some(super::StackItem::Draw(seat, n)),
                            super::Phase::End => Some(super::StackItem::DiscardHand(seat)),
                            _ => None,
                        }
                    }),
            );
        }
    }

    pub(super) fn add_combat_effect(
        &mut self,
        owner: Seat,
        target: super::depths::PermanentRef,
        prevent_damage: bool,
        source: Option<(&'a str, super::card_identity::CardId)>,
        edition: &'a str,
    ) {
        self.add_source_effect(
            owner,
            PlayerEffect::CombatRestriction {
                target,
                prevent_damage,
            },
            source,
            edition,
        );
    }
    pub(super) fn add_source_effect(
        &mut self,
        owner: Seat,
        effect: PlayerEffect,
        source: Option<(&'a str, super::card_identity::CardId)>,
        edition: &'a str,
    ) {
        let mut card = Card::plain(effect.name());
        card.game_id = Some(self.next_card_id());
        card.player_effect = Some(effect);
        card.effect_source = source;
        card.types = "Effect";
        card.owner = Some(owner);
        card.edition = edition;
        let p = self.player_mut(owner);
        p.has_cast_restrictions |= matches!(
            effect,
            PlayerEffect::ShamansTrance
                | PlayerEffect::CannotCast(_)
                | PlayerEffect::NoAttacks
                | PlayerEffect::SorceriesHaveFlash
        );
        self.insert_command_card(owner, card);
    }
    pub(crate) fn blocking_power_limit(&self) -> Option<u16> {
        self.players
            .iter()
            .flat_map(|p| &p.command_zone)
            .filter_map(|c| match c.player_effect {
                Some(PlayerEffect::PreventBlocking(max)) => Some(max),
                _ => None,
            })
            .max()
    }
    fn ensure_player_effect(
        &mut self,
        seat: Seat,
        effect: PlayerEffect,
        edition: &'a str,
    ) -> &Card<'a> {
        if let Some(index) = self
            .player(seat)
            .command_zone
            .iter()
            .position(|c| c.player_effect == Some(effect))
        {
            return &self.player(seat).command_zone[index];
        }
        let mut card = Card::plain(effect.name());
        card.game_id = Some(self.next_card_id());
        card.player_effect = Some(effect);
        if let PlayerEffect::PhaseUntilLeaves { source, .. } = effect {
            card.types = "Effect";
            card.effect_source = self
                .player(source.controller)
                .battlefield_including_phased()
                .find(|b| b.id == source.id)
                .and_then(|b| Some((b.card.name, b.card.game_id?)));
        }
        card.owner = Some(seat);
        card.edition = edition;
        let command = &mut self.player_mut(seat).command_zone;
        command.push(card);
        command.last().unwrap()
    }

    pub fn keyword_effect(&mut self, seat: Seat) -> &Card<'a> {
        self.ensure_player_effect(seat, PlayerEffect::Keyword, "???")
    }

    pub(super) fn set_player_effect(
        &mut self,
        seat: Seat,
        effect: PlayerEffect,
        enabled: bool,
        edition: &'a str,
    ) {
        if enabled {
            self.ensure_player_effect(seat, effect, edition);
        } else {
            self.player_mut(seat)
                .command_zone
                .retain(|c| c.player_effect != Some(effect));
        }
    }

    pub fn set_city_blessing(&mut self, seat: Seat, enabled: bool) {
        self.set_player_effect(seat, PlayerEffect::CityBlessing, enabled, "???");
    }

    pub(super) fn update_designations(&mut self) {
        for &seat in self.seats() {
            let p = self.player(seat);
            if p.battlefield.len() >= 10
                && !p.has_effect(PlayerEffect::CityBlessing)
                && let Some(source) = p.battlefield.iter().find(|b| b.card.keywords.ascend)
            {
                self.set_player_effect(seat, PlayerEffect::CityBlessing, true, source.card.edition);
            }
            let p = self.player(seat);
            if p.battlefield.len() >= 3
                && !p.has_effect(PlayerEffect::EnduringStory)
                && let Some(source) = p.battlefield.iter().find(|b| b.card.keywords.storied)
                && p.battlefield
                    .iter()
                    .filter(|b| {
                        b.card.legendary || b.card.has_type("Artifact") || b.card.has_type("Saga")
                    })
                    .take(3)
                    .count()
                    == 3
            {
                self.set_player_effect(
                    seat,
                    PlayerEffect::EnduringStory,
                    true,
                    source.card.edition,
                );
            }
        }
    }
}
