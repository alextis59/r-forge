//! Apply ability loss in layer six and base power and toughness in layer seven.
//! Keep the copiable card and timestamped grants so they can be restored independently.
use super::{Card, Game, InPlay, Permanent, Seat, land_types::LandTypeEffect};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Rule {
    pub base: Option<(u16, u16)>,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(super) struct Layers {
    pub(super) removed_at: u64,
    pub(super) base: Option<(u64, (u16, u16))>,
}

impl Layers {
    fn apply(&mut self, rule: Rule, stamp: u64) {
        self.removed_at = self.removed_at.max(stamp);
        if let Some(base) = rule.base {
            self.base = self.base.max(Some((stamp, base)));
        }
    }
}

impl super::Player<'_> {
    pub(super) fn entry_creature_layers(&self) -> Layers {
        if self.creature_layers.removed_at != 0 || !self.seen_creature_ability_loss {
            return self.creature_layers;
        }
        // Player::put_in_play also constructs a battlefield before the two players join a game.
        let mut layers = Layers::default();
        for (i, body) in self.battlefield.iter().enumerate() {
            if let Some(rule) = body.card.creature_ability_loss {
                layers.apply(rule, i as u64 + 1);
            }
        }
        layers
    }
}

impl<'a> Card<'a> {
    pub(super) fn without_abilities(&self) -> Self {
        let permanent = match self.permanent {
            Permanent::Creature {
                power, toughness, ..
            } => Permanent::Creature {
                power,
                toughness,
                lifelink: false,
                deathtouch: false,
            },
            Permanent::BasicLand(_) => Permanent::Land,
            Permanent::WinAtUpkeepAtLife(_) => Permanent::Enchantment,
            kind => kind,
        };
        Self {
            permanent,
            game_id: self.game_id,
            zone_changes: self.zone_changes,
            owner: self.owner,
            commander: self.commander,
            legendary: self.legendary,
            is_token: self.is_token,
            script: self.script,
            edition: self.edition,
            collector: self.collector,
            cost: self.cost,
            no_mana_cost: self.no_mana_cost,
            types: self.types,
            colors: self.colors,
            battlefield_types: self.battlefield_types.clone(),
            landwalk_qualities: self.landwalk_qualities,
            wall: self.wall,
            all_creature_types: self.all_creature_types,
            room: self.room.clone(),
            room_view: self.room_view,
            room_designations: self.room_designations,
            transforming: self.transforming.clone(),
            meld: self.meld.clone(),
            omen: self.omen.clone(),
            prepared_face: self.prepared_face.clone(),
            hidden_face: self.hidden_face.clone(),
            face_down: self.face_down,
            applied_stickers: self.applied_stickers.clone(),
            colors_before_reanimation: self.colors_before_reanimation,
            cast_mana: self.cast_mana,
            escaped: self.escaped,
            times_kicked: self.times_kicked,
            second_kicker_paid: self.second_kicker_paid,
            exiled_by: self.exiled_by,
            intrinsic_abilities_removed: true,
            ..Self::plain(self.name)
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum TemporaryKeyword {
    Menace,
    Shroud,
    Shadow,
    Fear,
    Intimidate,
    Horsemanship,
    Reach,
    Skulk,
    Trample,
    FirstStrike,
    DoubleStrike,
    Vigilance,
    Deathtouch,
    Lifelink,
    Haste,
    Hexproof,
    Indestructible,
    Wither,
    Protection(u8),
    ProtectionQualities(u8),
}

impl InPlay<'_> {
    pub(super) fn ability_loss_timestamp(&self) -> u64 {
        if self.creature_layers.removed_at != 0 && self.card.has_type("Creature") {
            self.abilities_removed_at
                .max(self.creature_layers.removed_at)
        } else {
            self.abilities_removed_at
        }
    }

    pub(super) fn remove_abilities_until_cleanup(
        &mut self,
        stamp: u64,
        lands: &[LandTypeEffect],
        animation_stamps: super::land_types::AnimationStamps,
    ) {
        self.abilities_removed_at = stamp;
        self.flying_removed_at = stamp;
        self.clear_end_step_keywords();
        self.aura_bonus = self.aura_bonus.without_granted_abilities();
        self.equipment_keywords = Default::default();
        self.apply_land_types(lands, animation_stamps);
    }

    pub(super) fn grant_until_cleanup(&mut self, keyword: TemporaryKeyword, stamp: u64) {
        if let Some((_, previous)) = self
            .temporary_keywords
            .iter_mut()
            .find(|(k, _)| *k == keyword)
        {
            *previous = stamp;
        } else {
            self.temporary_keywords.push((keyword, stamp));
        }
    }

    pub(super) fn has_temporary_keyword(&self, keyword: TemporaryKeyword) -> bool {
        self.temporary_keywords
            .iter()
            .any(|&(k, stamp)| k == keyword && stamp > self.ability_loss_timestamp())
    }

    pub(super) fn temporary_protection(&self) -> u8 {
        self.temporary_keywords
            .iter()
            .fold(0, |mask, &(key, stamp)| match key {
                TemporaryKeyword::Protection(colors) if stamp > self.ability_loss_timestamp() => {
                    mask | colors
                }
                _ => mask,
            })
    }

    pub(super) fn temporary_protection_qualities(&self) -> u8 {
        self.temporary_keywords
            .iter()
            .fold(0, |mask, &(key, stamp)| match key {
                TemporaryKeyword::ProtectionQualities(qualities)
                    if stamp > self.ability_loss_timestamp() =>
                {
                    mask | qualities
                }
                _ => mask,
            })
    }

    pub(super) fn clear_end_step_keywords(&mut self) {
        self.temporary_keywords.clear();
        self.flying_granted_at = 0;
    }
}

impl Game<'_> {
    pub(super) fn next_effect_timestamp(&mut self) -> u64 {
        self.last_effect_timestamp += 1;
        self.last_effect_timestamp
    }

    pub(super) fn refresh_creature_ability_loss(&mut self) {
        if !self.players.iter().any(|p| p.seen_creature_ability_loss) {
            return;
        }
        let mut layers = Layers::default();
        for body in self.players.iter_mut().flat_map(|p| &mut p.battlefield) {
            let card = body.text_characteristics();
            let rule = card.creature_ability_loss;
            // A preloaded battlefield can contain several sources with no timestamp yet.
            if body.effect_timestamp == 0 && (rule.is_some() || !card.anthems.is_empty()) {
                self.last_effect_timestamp += 1;
                body.effect_timestamp = self.last_effect_timestamp;
            }
            let Some(rule) = rule else { continue };
            layers.apply(rule, body.effect_timestamp);
        }
        for player in &mut self.players {
            player.creature_layers = layers;
            for body in &mut player.battlefield {
                if body.creature_layers != layers {
                    body.creature_layers = layers;
                    body.apply_land_types(&self.land_effects, self.land_animation_stamps);
                }
            }
        }
    }

    pub(super) fn strip_and_destroy_up_to(&mut self, maximum: u16) {
        self.last_effect_timestamp += 1;
        let stamp = self.last_effect_timestamp;
        for player in &mut self.players {
            for body in &mut player.battlefield {
                if body.power_toughness().is_some()
                    && body.card.printed_mana_value() <= u32::from(maximum)
                {
                    body.remove_abilities_until_cleanup(
                        stamp,
                        &self.land_effects,
                        self.land_animation_stamps,
                    );
                }
            }
        }
        self.refresh_characteristics();
        self.refresh_equipment();
        // Keep the original set even if suppressing an ability changed a card's characteristics.
        self.move_permanents_to_graveyard(|b, events| {
            b.abilities_removed_at == stamp && b.would_be_destroyed(true, events)
        });
        for seat in [Seat::One, Seat::Two] {
            self.player_mut(seat).refresh_granted_haste();
        }
    }
}
