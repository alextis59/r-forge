use super::{
    Card, Destination, Game, ManaCost, Seat, StackItem, Target, cauldron::GraveyardCard,
    control::Visit, depths::PermanentRef, zone::Reanimation,
};
use crate::game::ability_loss::TemporaryKeyword;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct GraveyardAttachment {
    pub owner: Seat,
    pub aura_exile_id: u64,
    pub enchanted: GraveyardCard,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) enum Subject {
    Creature,
    ControlledCreature,
    GraveyardCreature,
    LinkedCreature,
    Artifact,
    ControlledArtifact,
    Land,
    #[default]
    ArtifactOrCreature,
    Permanent,
    Player,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct NameStickerBonus {
    pub(crate) minimum: usize,
    pub(crate) maximum: usize,
    pub(crate) per_sticker: Bonus,
}

impl NameStickerBonus {
    fn evaluate(self, card: &Card) -> Bonus {
        use crate::sticker::Kind;
        let count = card
            .stickers()
            .iter()
            .filter(|placed| {
                placed.sticker.kind == Kind::Name
                    && (self.minimum..=self.maximum).contains(
                        &placed
                            .sticker
                            .word
                            .bytes()
                            .filter(u8::is_ascii_alphabetic)
                            .count(),
                    )
            })
            .count();
        let count = i32::try_from(count).unwrap_or(i32::MAX);
        Bonus {
            power: self.per_sticker.power.saturating_mul(count),
            toughness: self.per_sticker.toughness.saturating_mul(count),
            ..Bonus::default()
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) struct Bonus {
    pub power: i32,
    pub toughness: i32,
    pub lifelink: bool,
    pub indestructible: bool,
    pub flying: bool,
    pub trample: bool,
    pub first_strike: bool,
    pub flanking: u16,
    pub double_strike: bool,
    pub cant_attack: bool,
    pub must_attack: bool,
    pub cant_block: bool,
}
impl Bonus {
    pub(super) fn without_granted_abilities(self) -> Self {
        Self {
            power: self.power,
            toughness: self.toughness,
            cant_attack: self.cant_attack,
            cant_block: self.cant_block,
            must_attack: self.must_attack,
            ..Self::default()
        }
    }
    fn add(&mut self, other: Self) {
        self.power = self.power.saturating_add(other.power);
        self.toughness = self.toughness.saturating_add(other.toughness);
        self.flanking = self.flanking.saturating_add(other.flanking);
        self.lifelink |= other.lifelink;
        self.indestructible |= other.indestructible;
        self.flying |= other.flying;
        self.trample |= other.trample;
        self.first_strike |= other.first_strike;
        self.double_strike |= other.double_strike;
        self.cant_attack |= other.cant_attack;
        self.must_attack |= other.must_attack;
        self.cant_block |= other.cant_block;
    }
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Aura {
    pub(crate) reanimates: bool,
    pub(crate) avoid_worldgorger: bool,
    pub(crate) subject: Subject,
    pub(super) linked_creature: Option<Visit>,
    pub(crate) controls_enchanted: bool,
    pub(crate) beneficial: bool,
    pub(crate) bonuses: Vec<(bool, Bonus)>,
    pub(crate) name_sticker_bonus: Option<NameStickerBonus>,
    pub(crate) gain_damage_dealt: bool,
    pub(crate) prevents_untap: bool,
    pub(crate) prevents_beam: bool,
    pub(crate) entry_tap_fee: Option<ManaCost>,
}
impl super::InPlay<'_> {
    pub fn must_attack(&self) -> bool {
        self.has_ordinary_attack_requirement() || self.goaded_by != 0
    }

    pub(super) fn has_ordinary_attack_requirement(&self) -> bool {
        self.card.must_attack
            || self.anthem_bonus.must_attack
            || self.aura_bonus.must_attack
            || self.must_attack_this_combat
    }

    pub(crate) fn attack_forbidden(&self) -> bool {
        self.card.keywords.defender || self.anthem_bonus.defender || self.aura_bonus.cant_attack
    }

    pub fn lifelink_instances(&self) -> u32 {
        u32::from(
            matches!(
                self.card.permanent,
                super::Permanent::Creature { lifelink: true, .. }
            ) || self.card.keywords.lifelink
                || self.equipment_keywords.lifelink
                || self.aura_bonus.lifelink
                || self.anthem_bonus.lifelink > 0
                || self.has_temporary_keyword(TemporaryKeyword::Lifelink)
                || self
                    .until_next_turn
                    .iter()
                    .any(|b| b.lifelink_at > self.ability_loss_timestamp()),
        )
    }
    pub(super) fn can_be_enchanted(
        &self,
        caster: Seat,
        controller: Seat,
        card: &Card,
        targeting: bool,
    ) -> bool {
        let Some(aura) = card.aura.as_deref() else {
            return false;
        };
        let subject = match aura.subject {
            Subject::Creature | Subject::GraveyardCreature => self.power_toughness().is_some(),
            Subject::LinkedCreature => {
                self.power_toughness().is_some()
                    && aura
                        .linked_creature
                        .is_some_and(|visit| Visit::of(self) == Some(visit))
            }
            Subject::ControlledCreature => caster == controller && self.power_toughness().is_some(),
            Subject::ArtifactOrCreature => {
                self.power_toughness().is_some() || self.card.has_type("Artifact")
            }
            Subject::Artifact => self.card.has_type("Artifact"),
            Subject::ControlledArtifact => caster == controller && self.card.has_type("Artifact"),
            Subject::Land => self.card.is_land(),
            Subject::Permanent => true,
            Subject::Player => false,
        };
        subject
            && if targeting {
                self.permanent_targetable_by_source(
                    caster,
                    controller,
                    super::protection::Source::spell(card, card.x_paid),
                )
            } else {
                !self
                    .keywords()
                    .protects_against(super::protection::Source::permanent(card))
            }
    }
}
impl<'a> Game<'a> {
    pub(super) fn refresh_board_ability_grants(&mut self) {
        use super::board_ability::GrantedAbility;
        let has_auras = self.players.iter().any(|p| p.has_auras);
        let has_controlled = self.players.iter().any(|p| p.seen_controlled_board_grant);
        let has_equipment = self.players.iter().any(|p| p.seen_equipment_board_grant);
        if self.activated_ability_grants.is_empty()
            && !has_auras
            && !has_controlled
            && !has_equipment
        {
            return;
        }
        let mut grants = Vec::new();
        let mut active = std::mem::take(&mut self.activated_ability_grants);
        active.retain(|grant| {
            if let Some(target) = grant.target.find(self) {
                grants.push((grant.stamp, target, false, grant.ability.clone()));
                return true;
            }
            self.players.iter().any(|p| {
                p.phased
                    .iter()
                    .any(|entry| super::control::Visit::of(&entry.body) == Some(grant.target))
            })
        });
        self.activated_ability_grants = active;
        if has_auras {
            for aura in self.players.iter_mut().flat_map(|p| &mut p.battlefield) {
                let (Some(target), Some(ability)) = (aura.enchanted, &aura.card.aura_board_ability)
                else {
                    continue;
                };
                if aura.effect_timestamp == 0 {
                    self.last_effect_timestamp += 1;
                    aura.effect_timestamp = self.last_effect_timestamp;
                }
                grants.push((
                    aura.effect_timestamp,
                    target,
                    true,
                    GrantedAbility::Board(ability.clone()),
                ));
            }
        }
        if has_controlled {
            for (p, &controller) in self.players.iter_mut().zip(Seat::ALL.iter()) {
                if !p.seen_controlled_board_grant {
                    continue;
                }
                let mut sources = Vec::new();
                for body in &mut p.battlefield {
                    let Some(grant) = &body.card.controlled_board_grant else {
                        continue;
                    };
                    if body.card.intrinsic_abilities_removed {
                        continue;
                    }
                    if body.effect_timestamp == 0 {
                        self.last_effect_timestamp += 1;
                        body.effect_timestamp = self.last_effect_timestamp;
                    }
                    let mut ability = grant.ability.clone();
                    if ability.activation_limit.is_some()
                        && let Some(limit) =
                            &mut std::sync::Arc::make_mut(&mut ability).activation_limit
                    {
                        limit.ability.grant =
                            Visit::of(body).map(super::cauldron::Definition::Battlefield);
                    }
                    sources.push((body.effect_timestamp, body.id, grant.filter, ability));
                }
                for (stamp, id, filter, ability) in sources {
                    let source = PermanentRef { controller, id };
                    for target in &p.battlefield {
                        if filter.matches(target, controller, controller, Some(source), self.turn) {
                            grants.push((
                                stamp,
                                PermanentRef {
                                    controller,
                                    id: target.id,
                                },
                                false,
                                GrantedAbility::Board(ability.clone()),
                            ));
                        }
                    }
                }
            }
        }
        if has_equipment {
            for &controller in self.seats() {
                if !self.player(controller).seen_equipment_board_grant {
                    continue;
                }
                for i in 0..self.player(controller).battlefield.len() {
                    let gear = &self.player(controller).battlefield[i];
                    if let (Some(target), Some(ability)) = (
                        gear.equipment_target(controller),
                        &gear.card.equipment_board_ability,
                    ) && !gear.card.intrinsic_abilities_removed
                        && self.gear_can_attach(
                            PermanentRef {
                                controller,
                                id: gear.id,
                            },
                            target,
                        )
                    {
                        let ability = ability.clone();
                        let stamp = if gear.equipment_attached_at == 0 {
                            self.last_effect_timestamp += 1;
                            let stamp = self.last_effect_timestamp;
                            self.player_mut(controller).battlefield[i].equipment_attached_at =
                                stamp;
                            stamp
                        } else {
                            gear.equipment_attached_at
                        };
                        grants.push((stamp, target, true, GrantedAbility::Board(ability)));
                    }
                }
            }
        }
        grants.sort_by_key(|(stamp, ..)| *stamp);
        for (stamp, target, creature_only, ability) in grants {
            let player = self.player_mut(target.controller);
            if let Some(body) = player.battlefield.iter_mut().find(|b| b.id == target.id)
                && (!creature_only || body.power_toughness().is_some())
                && stamp > body.ability_loss_timestamp()
            {
                body.before_ability_grants
                    .get_or_insert_with(|| Box::new(body.card.clone()));
                match ability {
                    GrantedAbility::Board(ability) => {
                        body.card.board_abilities = body
                            .card
                            .board_abilities
                            .iter()
                            .cloned()
                            .chain(std::iter::once((*ability).clone()))
                            .collect();
                        player.seen_board_abilities = true;
                    }
                    GrantedAbility::Mana(ability) => {
                        if body.card.mana_ability.is_none()
                            && body.card.dynamic_mana.is_none()
                            && !matches!(body.card.permanent, super::Permanent::BasicLand(_))
                        {
                            body.card.mana_ability = Some(ability);
                        } else {
                            body.card.additional_mana.push(ability);
                        }
                    }
                }
                player.has_ability_grants = true;
            }
        }
    }

    pub(super) fn graveyard_creature(&self, host: GraveyardCard) -> Option<&Card<'a>> {
        self.player(host.owner)
            .graveyard
            .iter()
            .find(|c| c.graveyard_id == Some(host.id) && c.has_type("Creature"))
    }

    pub(super) fn choose_graveyard_attachment(
        &self,
        seat: Seat,
        card: &Card,
        targeting: bool,
    ) -> Option<GraveyardCard> {
        let aura = card.aura.as_deref()?;
        if aura.subject != Subject::GraveyardCreature {
            return None;
        }
        self.seat_order_from(seat)
            .flat_map(|owner| self.player(owner).graveyard.iter().map(move |c| (owner, c)))
            .filter(|(_, c)| c.has_type("Creature"))
            .filter_map(|(owner, c)| {
                let preferred = !(c.keywords.protected_from(card.colors)
                    || aura.avoid_worldgorger && c.name == "Worldgorger Dragon");
                if targeting && !preferred {
                    return None;
                }
                Some((
                    (preferred, crate::state_evaluator::deploy_value(c)),
                    GraveyardCard {
                        owner,
                        id: c.graveyard_id?,
                    },
                ))
            })
            .max_by_key(|(score, _)| *score)
            .map(|(_, host)| host)
    }

    pub(super) fn resolve_reanimating_aura(&mut self, caster: Seat, aura: Visit) {
        let Some(source) = aura.find(self) else {
            return;
        };
        let Some(host) = self
            .permanent_by_ref(source)
            .and_then(|b| b.enchanted_graveyard)
        else {
            return;
        };
        let Some(id) = self.graveyard_creature(host).and_then(|c| c.game_id) else {
            return;
        };
        // The ability changes its enchant restriction even when entry is replaced.
        self.player_mut(source.controller)
            .battlefield
            .iter_mut()
            .find(|b| b.id == source.id)
            .unwrap()
            .enchanted_graveyard = None;
        self.reanimate(
            caster,
            Reanimation {
                target_type: super::ReanimationTarget::Creature,
                limit: super::ReanimationLimit::ONE,
                any_graveyard: true,
                black_zombies: false,
                lose_mana_value: false,
            },
            host.target(),
        );
        let Some((target, visit)) = self
            .player(caster)
            .battlefield
            .iter()
            .find(|b| b.card.game_id == Some(id))
            .and_then(|b| {
                Some((
                    PermanentRef {
                        controller: caster,
                        id: b.id,
                    },
                    Visit::of(b)?,
                ))
            })
        else {
            return;
        };
        if let Some(source) = aura.find(self) {
            let body = self
                .player_mut(source.controller)
                .battlefield
                .iter_mut()
                .find(|b| b.id == source.id)
                .unwrap();
            body.enchanted = Some(target);
            body.reanimated_by_aura = Some((caster, visit));
        }
    }

    pub(super) fn apply_sticker_reanimation(
        &mut self,
        caster: Seat,
        source: Visit,
        choice: Option<u64>,
    ) -> Result<(), &'static str> {
        let host_id = if let Some(id) = choice {
            if self
                .graveyard_creature(GraveyardCard { owner: caster, id })
                .is_none()
            {
                return Err("expected a creature in the controller's graveyard");
            }
            Some(id)
        } else {
            self.player(caster)
                .graveyard
                .iter()
                .filter(|card| card.has_type("Creature"))
                .max_by_key(|card| crate::state_evaluator::deploy_value(card))
                .and_then(|card| card.graveyard_id)
        };

        if let Some(aura) = source.find(self) {
            self.set_sticker_aura(aura, None);
        }
        let Some(id) = host_id else {
            return Ok(());
        };
        let host = GraveyardCard { owner: caster, id };
        let physical = self.graveyard_creature(host).and_then(|card| card.game_id);
        self.reanimate(
            caster,
            Reanimation {
                target_type: super::ReanimationTarget::Creature,
                limit: super::ReanimationLimit::ONE,
                any_graveyard: false,
                black_zombies: false,
                lose_mana_value: false,
            },
            host.target(),
        );

        if let Some(aura) = source.find(self)
            && let Some(aura_card) = self.permanent_by_ref(aura).map(|body| &body.card)
            && let Some(body) = self.player(caster).battlefield.iter().find(|body| {
                physical.is_some()
                    && body.card.game_id == physical
                    && body.card.has_type("Creature")
            })
            && !body
                .keywords()
                .protects_against(super::protection::Source::permanent(aura_card))
            && let Some(visit) = Visit::of(body)
        {
            let target = PermanentRef {
                controller: caster,
                id: body.id,
            };
            self.set_sticker_aura(aura, Some((caster, target, visit)));
        }
        Ok(())
    }

    fn set_sticker_aura(
        &mut self,
        aura: PermanentRef,
        attachment: Option<(Seat, PermanentRef, Visit)>,
    ) {
        let effects = &self.land_effects;
        let stamp = self.land_animation_stamps;
        let body = self.players[aura.controller as usize]
            .battlefield
            .iter_mut()
            .find(|body| body.id == aura.id)
            .expect("reanimating Aura on the battlefield");
        body.became_reanimation_aura = true;
        body.enchanted = attachment.map(|(_, target, _)| target);
        body.reanimated_by_aura = attachment.map(|(caster, _, visit)| (caster, visit));
        body.apply_land_types(effects, stamp);
    }

    fn enchanted_subject(
        &self,
        caster: Seat,
        card: &Card,
        host: PermanentRef,
        targeting: bool,
    ) -> bool {
        self.player(host.controller).battlefield.iter().any(|b| {
            b.id == host.id && b.can_be_enchanted(caster, host.controller, card, targeting)
        })
    }
    pub(super) fn aura_target_legal(&self, caster: Seat, card: &Card, target: Target) -> bool {
        self.aura_subject_legal(caster, card, target, true)
    }

    pub(super) fn aura_subject_legal(
        &self,
        caster: Seat,
        card: &Card,
        target: Target,
        targeting: bool,
    ) -> bool {
        match card.aura.as_deref().map(|a| a.subject) {
            Some(Subject::Player) => matches!(target, Target::Player(player)
                if self.player_result(player) == Some(super::PlayerResult::Playing)
                    && !self.player(player).protected_until_next_turn),
            Some(Subject::GraveyardCreature) => {
                GraveyardCard::from_target(target).is_some_and(|host| {
                    self.seats().contains(&host.owner) && self.graveyard_creature(host).is_some()
                })
            }
            Some(_) => {
                matches!(target, Target::Creature { controller, id } if self.seats().contains(&controller)
                && self.enchanted_subject(caster, card, PermanentRef { controller, id }, targeting))
            }
            None => false,
        }
    }
    pub(crate) fn choose_enchanted(
        &self,
        caster: Seat,
        card: &Card,
        targeting: bool,
    ) -> Option<PermanentRef> {
        let aura = card.aura.as_ref()?;
        if matches!(aura.subject, Subject::GraveyardCreature | Subject::Player) {
            return None;
        }
        let reduces_activations = card
            .activation_cost_reductions
            .iter()
            .any(|rule| rule.controller == super::activation_cost::Controller::Enchanted);
        let preferred = |controller| self.allied(caster, controller) == aura.beneficial;
        self.seat_order_from(caster)
            .filter(|&seat| preferred(seat))
            .chain(
                self.seat_order_from(caster)
                    .filter(|&seat| !targeting && !preferred(seat)),
            )
            .find_map(|controller| {
                self.player(controller)
                    .battlefield
                    .iter()
                    .filter(|b| b.can_be_enchanted(caster, controller, card, targeting))
                    .max_by_key(|b| {
                        let loops_self_copy =
                            card.aura_board_ability.as_deref().is_some_and(|rule| {
                                rule.effect == super::board_ability::Effect::CopySourceUntilEndStep
                                    && b.card.entry_triggers().any(|trigger| {
                                        trigger.subject == super::EntrySubject::This
                                            && match trigger.action {
                                                super::EntryAction::TargetPermanent {
                                                    effect,
                                                    ..
                                                } => matches!(
                                                    effect,
                                                    super::EntryPermanentEffect::Untap
                                                        | super::EntryPermanentEffect::TapOrUntap
                                                ),
                                                super::EntryAction::Modes(spec) => {
                                                    spec.modes.iter().any(|mode| {
                                                        mode.actions.contains(
                                                            &super::modal::ModeAction::SetTapped(
                                                                false,
                                                            ),
                                                        )
                                                    })
                                                }
                                                _ => false,
                                            }
                                    })
                            });
                        let unlocks_untap = reduces_activations
                            && b.card.vault.stays_tapped
                            && b.card
                                .board_abilities
                                .iter()
                                .any(|ability| ability.untaps_its_source());
                        (
                            loops_self_copy,
                            unlocks_untap,
                            b.power_toughness().unwrap_or_default(),
                        )
                    })
                    .map(|b| PermanentRef {
                        controller,
                        id: b.id,
                    })
            })
    }
    pub(super) fn choose_enchanted_player(
        &self,
        caster: Seat,
        card: &Card,
        targeting: bool,
    ) -> Option<Seat> {
        let aura = card
            .aura
            .as_deref()
            .filter(|a| a.subject == Subject::Player)?;
        let choices: Vec<_> = self
            .seat_order_from(caster)
            .filter(|&s| self.aura_subject_legal(caster, card, Target::Player(s), targeting))
            .collect();
        self.choose_player(
            caster,
            &choices,
            if aura.beneficial {
                super::PlayerChoice::BestAllyBoardPosition
            } else {
                super::PlayerChoice::Curse
            },
        )
    }

    /// Directly attach an Aura with enchant player, without targeting.
    pub fn attach_player_aura(
        &mut self,
        source: PermanentRef,
        player: Seat,
    ) -> Result<(), &'static str> {
        if self.player_result(player) != Some(super::PlayerResult::Playing)
            || self.permanent_by_ref(source).is_none_or(|b| {
                !b.card
                    .aura
                    .as_deref()
                    .is_some_and(|a| a.subject == Subject::Player)
                    || b.is_equipment()
                    || b.card.has_type("Fortification")
                    || b.power_toughness().is_some()
            })
        {
            return Err("illegal player Aura attachment");
        }
        self.player_mut(source.controller)
            .battlefield
            .iter_mut()
            .find(|b| b.id == source.id)
            .unwrap()
            .enchanted_player = Some(player);
        self.check_state_effects();
        Ok(())
    }

    pub(super) fn can_enter_attached(&self, caster: Seat, card: &Card) -> bool {
        card.aura.is_none()
            || self.choose_enchanted_player(caster, card, false).is_some()
            || self.choose_enchanted(caster, card, false).is_some()
            || self
                .choose_graveyard_attachment(caster, card, false)
                .is_some()
    }
    pub(super) fn cannot_beam_up(&self, controller: Seat, id: u64) -> bool {
        self.players
            .iter()
            .filter(|p| p.has_auras)
            .flat_map(|p| &p.battlefield)
            .any(|b| {
                b.enchanted == Some(PermanentRef { controller, id })
                    && b.card.aura.as_deref().is_some_and(|a| a.prevents_beam)
            })
    }
    pub(super) fn aura_untap_locks(&self, controller: Seat) -> Vec<u64> {
        self.players
            .iter()
            .filter(|p| p.has_auras)
            .flat_map(|p| &p.battlefield)
            .filter(|b| b.card.aura.as_deref().is_some_and(|a| a.prevents_untap))
            .filter_map(|b| {
                b.enchanted
                    .filter(|r| r.controller == controller)
                    .map(|r| r.id)
            })
            .collect()
    }
    pub(super) fn check_auras(&mut self) -> bool {
        if !self.players.iter().any(|p| p.has_auras) {
            return false;
        }
        let mut changed = false;
        for &seat in self.seats() {
            if !self.player(seat).has_auras {
                continue;
            }
            while let Some(index) = self.player(seat).battlefield.iter().position(|b| {
                let Some(aura) = b.card.aura.as_deref() else {
                    return false;
                };
                if b.power_toughness().is_some() {
                    return true;
                }
                if aura.subject == Subject::Player {
                    return b.is_equipment()
                        || b.card.has_type("Fortification")
                        || b.enchanted_player.is_none_or(|player| {
                            self.player_result(player) != Some(super::PlayerResult::Playing)
                        });
                }
                if aura.subject == Subject::GraveyardCreature {
                    if let Some(host) = b.enchanted_graveyard {
                        return self.graveyard_creature(host).is_none();
                    }
                    if b.reanimated_by_aura.and_then(|(_, visit)| visit.find(self)) != b.enchanted {
                        return true;
                    }
                }
                b.enchanted.is_none_or(|host| {
                    (host.controller == seat && host.id == b.id)
                        || !self.enchanted_subject(seat, &b.card, host, false)
                        || b.is_equipment()
                            && !self.gear_can_attach(
                                PermanentRef {
                                    controller: seat,
                                    id: b.id,
                                },
                                host,
                            )
                })
            }) {
                let aura = self.player_mut(seat).battlefield.remove(index);
                self.leave_battlefield(seat, aura, Destination::Graveyard);
                changed = true;
            }
        }
        let mut grants = Vec::new();
        for p in &mut self.players {
            for b in &mut p.battlefield {
                let (Some(host), Some(aura)) = (b.enchanted, b.card.aura.as_deref()) else {
                    continue;
                };
                let sticker_bonus = aura
                    .name_sticker_bonus
                    .map(|rule| (true, rule.evaluate(&b.card)));
                for (creatures_only, bonus) in aura.bonuses.iter().copied().chain(sticker_bonus) {
                    if b.effect_timestamp == 0 {
                        self.last_effect_timestamp += 1;
                        b.effect_timestamp = self.last_effect_timestamp;
                    }
                    grants.push((host, creatures_only, bonus, b.effect_timestamp));
                }
            }
        }
        for p in &mut self.players {
            for b in &mut p.battlefield {
                b.aura_bonus = Bonus::default();
                b.aura_flying_at = 0;
            }
        }
        for (host, creatures_only, bonus, stamp) in grants {
            if let Some(b) = self
                .player_mut(host.controller)
                .battlefield
                .iter_mut()
                .find(|b| b.id == host.id)
                && (!creatures_only || b.power_toughness().is_some())
            {
                b.aura_bonus.add(if stamp > b.ability_loss_timestamp() {
                    bonus
                } else {
                    bonus.without_granted_abilities()
                });
                if bonus.flying {
                    b.aura_flying_at = b.aura_flying_at.max(stamp);
                }
            }
        }
        changed
    }
    pub(super) fn tap_enchanted(
        &mut self,
        seat: Seat,
        target: PermanentRef,
        plan: super::PaymentPlan,
    ) {
        self.spend_mana_sources(seat, plan);
        if let Some(b) = self.players[target.controller as usize]
            .battlefield
            .iter_mut()
            .find(|b| b.id == target.id)
        {
            b.set_tapped(true, &mut self.events);
        }
    }
    /// Pay the Aura's optional entry cost or decline as its triggered ability resolves.
    pub fn resolve_aura_tap(&mut self, pay: bool) -> Result<(), &'static str> {
        let Some(&StackItem::AuraTap(seat, target, fee)) = self.stack.last() else {
            return Err("expected an Aura tap trigger");
        };
        let payment = if pay {
            Some(
                self.player(seat)
                    .pay_ability(fee, 0, Default::default())
                    .ok_or("cannot pay Aura trigger cost")?,
            )
        } else {
            None
        };
        self.stack.pop();
        if let Some(plan) = payment {
            self.tap_enchanted(seat, target, plan);
        }
        self.check_losses();
        Ok(())
    }
}
