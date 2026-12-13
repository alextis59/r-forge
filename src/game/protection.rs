//! Protection changes targeting, damage, legal blocks and attachments.
use super::{Card, Color, Effect, Game, InPlay, Keywords, Outcome, Seat, StackItem, Target};
use crate::game::ability_loss::TemporaryKeyword;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ProtectionChoices {
    pub other_only: bool,
    pub colors: u8,
}

const ODD_MANA_VALUE: u8 = 1;
const EVEN_MANA_VALUE: u8 = 2;
const MULTIPLE_CREATURE_TYPES: u8 = 4;
const NONCREATURE_PERMANENT: u8 = 8;
const INSTANT: u8 = 16;
const SORCERY: u8 = 32;
const CREATURE: u8 = 64;

pub(crate) fn quality(keyword: &str) -> Option<u8> {
    Some(
        match keyword.strip_prefix("Protection:")?.split(':').next()? {
            "Card.cmcM21" => ODD_MANA_VALUE,
            "Card.cmcM20" => EVEN_MANA_VALUE,
            "Creature.numCreatureTypesGE2" => MULTIPLE_CREATURE_TYPES,
            "Permanent.nonCreature" => NONCREATURE_PERMANENT,
            "Instant" => INSTANT,
            "Sorcery" => SORCERY,
            "Creature" => CREATURE,
            _ => return None,
        },
    )
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct Source {
    colors: u8,
    spell: bool,
    qualities: u8,
}

impl Source {
    pub(crate) fn permanent(card: &Card) -> Self {
        Self::new(card, card.printed_mana_value(), false, true)
    }

    pub(super) fn card_ability(card: &Card) -> Self {
        Self::new(card, card.printed_mana_value(), false, false)
    }

    pub(super) fn cast_ability(card: &Card) -> Self {
        Self::new(card, card.mana_value_on_stack(), false, false)
    }

    pub(super) fn spell(card: &Card, x: u16) -> Self {
        let mana_value = card.printed_mana_value() + u32::from(x) * u32::from(card.cost.x_symbols);
        Self::new(card, mana_value, true, false)
    }

    fn new(card: &Card, mana_value: u32, spell: bool, battlefield: bool) -> Self {
        let mut qualities = if mana_value.is_multiple_of(2) {
            EVEN_MANA_VALUE
        } else {
            ODD_MANA_VALUE
        };
        if card.has_type("Creature") {
            qualities |= CREATURE;
            let mut types = super::noted_types::Options::printed_types(card)
                .chain(card.colors_before_reanimation.map(|_| "Zombie"));
            if card.all_creature_types
                || types
                    .next()
                    .is_some_and(|one| types.any(|other| other != one))
            {
                qualities |= MULTIPLE_CREATURE_TYPES;
            }
        } else if battlefield
            || ["Artifact", "Battle", "Enchantment", "Land", "Planeswalker"]
                .iter()
                .any(|kind| card.has_type(kind))
        {
            qualities |= NONCREATURE_PERMANENT;
        }
        if card.has_type("Instant") {
            qualities |= INSTANT;
        }
        if card.has_type("Sorcery") {
            qualities |= SORCERY;
        }
        Self {
            colors: card.colors,
            spell,
            qualities,
        }
    }
}

impl Keywords {
    pub(super) fn matches_keyword(self, keyword: &str) -> Option<bool> {
        Some(match keyword {
            "Flying" => self.flying,
            "First Strike" | "First strike" => self.first_strike,
            "Double Strike" | "Double strike" => self.double_strike,
            "Deathtouch" => self.deathtouch,
            "Haste" => self.haste,
            "Hexproof" => self.hexproof,
            "Indestructible" => self.indestructible,
            "Lifelink" => self.lifelink,
            "Menace" => self.menace,
            "Protection" => {
                self.protection_colors != 0
                    || self.protection_from_colored_spells
                    || self.protection_qualities != 0
            }
            "Reach" => self.reach,
            "Skulk" => self.skulk,
            "Trample" => self.trample,
            "Vigilance" => self.vigilance,
            "Partner" => self.partner,
            _ => return None,
        })
    }

    pub(crate) fn protected_from(self, colors: u8) -> bool {
        let quality = if colors == 0 { 32 } else { colors };
        self.protection_colors & quality != 0
    }

    pub(crate) fn protects_against(self, source: Source) -> bool {
        self.protected_from(source.colors)
            || self.protection_from_colored_spells && source.spell && source.colors != 0
            || self.protection_qualities & source.qualities != 0
    }
}
impl InPlay<'_> {
    fn protected_from_spell_quality(&self, card: &Card, x: u16) -> bool {
        let mask = self.protection_qualities();
        mask != 0 && mask & Source::spell(card, x).qualities != 0
    }

    fn protection_qualities(&self) -> u8 {
        self.card.keywords.protection_qualities
            | self.anthem_bonus.protection_qualities
            | self.temporary_protection_qualities()
    }

    pub(super) fn permanent_targetable_by_source(
        &self,
        caster: Seat,
        controller: Seat,
        source: Source,
    ) -> bool {
        !self.has_shroud()
            && (caster == controller || !self.has_hexproof())
            && !self.keywords().protects_against(source)
    }

    pub(super) fn protected_from_colored_spell(&self, colors: u8) -> bool {
        colors != 0 && self.card.keywords.protection_from_colored_spells
    }
    pub fn exalted_instances(&self) -> u16 {
        self.card
            .keywords
            .exalted
            .saturating_add(self.anthem_bonus.exalted)
    }
    pub fn flanking_instances(&self) -> u16 {
        let base = self
            .card
            .keywords
            .flanking
            .saturating_add(self.aura_bonus.flanking)
            .saturating_add(self.anthem_bonus.flanking);
        if base > 0 {
            base.saturating_add(self.anthem_bonus.extra_flanking)
        } else {
            0
        }
    }
    pub(crate) fn has_undying(&self) -> bool {
        self.card.keywords.undying || self.anthem_bonus.undying
    }
    pub fn has_vigilance(&self) -> bool {
        self.card.keywords.vigilance
            || self.anthem_bonus.vigilance
            || self.has_temporary_keyword(TemporaryKeyword::Vigilance)
            || self.equipment_keywords.vigilance
    }
    /// Current keywords after grants from attachments and continuous effects.
    pub fn keywords(&self) -> Keywords {
        let mut result = self.card.keywords;
        let gear = self.equipment_keywords;
        result.trample |= gear.trample;
        result.first_strike |= gear.first_strike;
        result.double_strike |= gear.double_strike;
        result.reach |= gear.reach
            || self.anthem_bonus.reach
            || self.has_temporary_keyword(TemporaryKeyword::Reach);
        result.shadow |=
            self.anthem_bonus.shadow || self.has_temporary_keyword(TemporaryKeyword::Shadow);
        result.defender |= self.anthem_bonus.defender;
        result.menace |= gear.menace || self.has_temporary_keyword(TemporaryKeyword::Menace);
        result.deathtouch = self.has_deathtouch();
        result.lifelink = self.lifelink_instances() != 0;
        result.infect &= !self.infect_removed;
        result.cant_block |= self.until_end_cant_block || self.aura_bonus.cant_block;
        result.unblockable |= self.until_end_unblockable
            || self.equipment_keywords.unblockable
            || self.anthem_bonus.unblockable;
        result.shroud = self.has_shroud();
        result.hexproof = self.has_hexproof();
        result.indestructible = self.has_indestructible();
        result.wither |= self.has_temporary_keyword(TemporaryKeyword::Wither);
        if self.monstrous {
            let granted = self.card.monstrous_keywords;
            result.flying |= granted.flying;
            result.menace |= granted.menace;
            result.reach |= granted.reach;
            result.trample |= granted.trample;
        }
        result.protection_colors |= self.temporary_protection() | self.anthem_bonus.protection;
        result.protection_qualities = self.protection_qualities();
        result.trample |= self.has_temporary_keyword(TemporaryKeyword::Trample)
            || self.aura_bonus.trample
            || self.anthem_bonus.trample;
        result.first_strike |= self.has_temporary_keyword(TemporaryKeyword::FirstStrike)
            || self.aura_bonus.first_strike
            || self.anthem_bonus.first_strike;
        result.double_strike |= self.has_temporary_keyword(TemporaryKeyword::DoubleStrike)
            || self.aura_bonus.double_strike;
        let flying_removed_at = self.flying_removed_at.max(self.ability_loss_timestamp());
        if flying_removed_at != 0 {
            result.flying = self.card.keywords.flying
                && self.animations.as_deref().is_some_and(|rules| {
                    rules
                        .iter()
                        .any(|a| a.stamp > flying_removed_at && a.rule.keywords.flying)
                });
        }
        result.flying |= self
            .flying_granted_at
            .max(self.aura_flying_at)
            .max(self.equipment_flying_at)
            .max(self.anthem_bonus.flying_at)
            > flying_removed_at;
        result.menace |= self.anthem_bonus.menace;
        result.fear |= self.anthem_bonus.fear || self.has_temporary_keyword(TemporaryKeyword::Fear);
        result.intimidate |= self.anthem_bonus.intimidate
            || self.has_temporary_keyword(TemporaryKeyword::Intimidate);
        result.horsemanship |= self.anthem_bonus.horsemanship
            || self.has_temporary_keyword(TemporaryKeyword::Horsemanship);
        result.skulk |=
            self.anthem_bonus.skulk || self.has_temporary_keyword(TemporaryKeyword::Skulk);
        result.undying = self.has_undying();
        result.vigilance = self.has_vigilance();
        result.landwalk |= self.anthem_bonus.landwalk;
        result.flanking = self.flanking_instances();
        result.exalted = self.exalted_instances();
        result.haste |= self.has_haste();
        result
    }
}
#[derive(Clone, Copy, Debug)]
pub(super) struct ProtectionAbility {
    caster: Seat,
    target: u64,
    source_colors: u8,
    choices: ProtectionChoices,
}

impl Game<'_> {
    pub(super) fn protected_against(&self, target: Target, source: Source) -> bool {
        let Target::Creature { controller, id } = target else {
            return false;
        };
        self.permanent_by_ref(super::depths::PermanentRef { controller, id })
            .is_some_and(|body| body.keywords().protects_against(source))
    }

    pub(super) fn protected_from_spell_quality(&self, target: Target, card: &Card, x: u16) -> bool {
        let Target::Creature { controller, id } = target else {
            return false;
        };
        self.permanent_by_ref(super::depths::PermanentRef { controller, id })
            .is_some_and(|body| body.protected_from_spell_quality(card, x))
    }

    pub(super) fn spell_protection_blocks(&self, target: Target, card: &Card, x: u16) -> bool {
        let Target::Creature { controller, id } = target else {
            return false;
        };
        self.permanent_by_ref(super::depths::PermanentRef { controller, id })
            .is_some_and(|body| {
                body.protected_from_colored_spell(card.colors)
                    || body.protected_from_spell_quality(card, x)
            })
    }

    pub(super) fn protected_from_spell(&self, target: Target, colors: u8) -> bool {
        if colors == 0 {
            return false;
        }
        let Target::Creature { controller, id } = target else {
            return false;
        };
        self.permanent_by_ref(super::depths::PermanentRef { controller, id })
            .is_some_and(|b| b.protected_from_colored_spell(colors))
    }

    pub(super) fn threatened_permanent(&self, seat: Seat) -> Option<(Target, u8, bool)> {
        let (owner, target, colors, destroys) = match self.stack.last()? {
            StackItem::Spell(s) => {
                let destroys = s.card.spell.iter().any(|e| {
                    matches!(
                        e,
                        Effect::DestroyCreature
                            | Effect::DestroyCreatureUpTo(_)
                            | Effect::DestroyWithRevolt { .. }
                            | Effect::DestroyMatchingPermanent { .. }
                            | Effect::DestroyNonblack
                            | Effect::DestroyNonblackNoRegeneration { .. }
                            | Effect::DividedDamage { .. }
                            | Effect::DamageCreature(_)
                            | Effect::DamageCreatureWithFlying { .. }
                            | Effect::DamageTarget(_)
                            | Effect::DamagePlayerOrWalker(_)
                            | Effect::EvenlyDividedX
                            | Effect::DamageX
                    )
                });
                let target = s.recipients().find(|&t| {
                    matches!(t,Target::Creature{controller,..} if controller==seat)
                        && self.damage_target_legal(s.caster, t, s.card.colors)
                })?;
                if let Target::Creature { controller, id } = target
                    && self
                        .player(controller)
                        .battlefield
                        .iter()
                        .find(|b| b.id == id)
                        .is_some_and(|b| {
                            !s.card.destruction_condition_met(b, self.revolt(s.caster))
                        })
                {
                    return None;
                }
                (s.caster, target, s.card.colors, destroys)
            }
            StackItem::Retaliation(ability) if ability.legal(self) => (
                ability.source.controller,
                ability.target.target(),
                self.permanent_by_ref(ability.source)
                    .map_or(ability.colors, |b| b.card.colors),
                true,
            ),
            StackItem::EntryDamage(p) if p.legal(self, p.target) => (
                p.source.controller,
                p.target,
                p.source.at_resolution(self).colors,
                true,
            ),
            StackItem::Damage(target, _, source) => {
                (source.controller, *target, source.colors, true)
            }
            _ => return None,
        };
        if owner == seat
            || !matches!(target, Target::Creature { controller, .. } if controller == seat)
            || !self.damage_target_legal(owner, target, colors)
        {
            return None;
        }
        Some((target, colors, destroys))
    }

    /// Forge's rollout candidate test is separate from the ability's cost and its eventual choice.
    pub fn is_saving_play(&self, seat: Seat, source: u64) -> bool {
        let Some((target, _, destroys)) = self.threatened_permanent(seat) else {
            return false;
        };
        let Some(host) = self
            .player(seat)
            .battlefield
            .iter()
            .find(|b| b.id == source)
        else {
            return false;
        };
        host.card.tap_protection.is_some()
            || (host.card.regeneration.is_some()
                && destroys
                && target
                    == (Target::Creature {
                        controller: seat,
                        id: source,
                    }))
    }
    pub fn saving_target(&self, seat: Seat, source: u64) -> Option<Target> {
        let (target, _, _) = self.threatened_permanent(seat)?;
        self.protection_ability(seat, source, target).ok()?;
        Some(target)
    }
    fn protection_ability(
        &self,
        caster: Seat,
        source: u64,
        target: Target,
    ) -> Result<ProtectionAbility, &'static str> {
        let p = self.player(caster);
        let host = p
            .battlefield
            .iter()
            .find(|b| b.id == source && self.nonmana_activation_allowed(&b.card))
            .ok_or("missing protection source")?;
        let choices = host
            .card
            .tap_protection
            .ok_or("missing protection ability")?;
        let Target::Creature { controller, id } = target else {
            return Err("expected controlled creature");
        };
        if controller != caster
            || (choices.other_only && id == source)
            || !self.damage_target_legal(caster, target, host.card.colors)
        {
            return Err("illegal protection target");
        }
        Ok(ProtectionAbility {
            caster,
            target: id,
            choices,
            source_colors: host.card.colors,
        })
    }
    pub fn activate_protection(
        &mut self,
        caster: Seat,
        source: u64,
        target: Target,
    ) -> Result<(), &'static str> {
        if self.outcome != Outcome::InProgress {
            return Err("game over");
        }
        let ability = self.protection_ability(caster, source, target)?;
        let player = self.player(caster);
        let (index, host) = player
            .battlefield
            .iter()
            .enumerate()
            .find(|(_, b)| b.id == source)
            .expect("validated source");
        if host.tapped || (host.summoning_sick && !host.has_haste()) {
            return Err("cannot tap protection source");
        }
        let payment = player
            .pay_tap_activation_surcharge(index, 0)
            .ok_or("cannot pay protection surcharge")?;
        self.spend_mana_sources(caster, payment);
        let host = self.players[caster as usize]
            .battlefield
            .iter_mut()
            .find(|b| b.id == source)
            .expect("reserved protection source");
        host.set_tapped(true, &mut self.events);
        self.stack.activate(caster, StackItem::Protection(ability));
        self.check_losses();
        Ok(())
    }
    pub(super) fn answer_with_protection(&mut self) -> Result<bool, &'static str> {
        for seat in [self.active, self.active.opponent()] {
            let Some((target, colors, _)) = self.threatened_permanent(seat) else {
                continue;
            };
            let quality = if colors == 0 { 32 } else { colors };
            let Some(source) = self
                .player(seat)
                .battlefield
                .iter()
                .find(|b| {
                    b.card
                        .tap_protection
                        .is_some_and(|p| p.colors & quality != 0)
                        && !b.tapped
                        && (!b.summoning_sick || b.has_haste())
                        && self.protection_ability(seat, b.id, target).is_ok()
                })
                .map(|b| b.id)
            else {
                continue;
            };
            self.activate_protection(seat, source, target)?;
            return Ok(true);
        }
        Ok(false)
    }
    pub fn resolve_protection(&mut self, color: Color) -> Result<(), &'static str> {
        let Some(StackItem::Protection(ability)) = self.stack.last().cloned() else {
            return Err("expected protection ability");
        };
        let mask = 1 << color as u8;
        if ability.choices.colors & mask == 0 {
            return Err("invalid protection quality");
        }
        self.stack.pop();
        self.grant_protection(ability, mask);
        Ok(())
    }
    pub(super) fn resolve_default_protection(&mut self, ability: ProtectionAbility) {
        let target = Target::Creature {
            controller: ability.caster,
            id: ability.target,
        };
        let choices = ability.choices.colors;
        let mask = self
            .threatened_permanent(ability.caster)
            .filter(|(against, _, _)| *against == target)
            .map_or(0, |(_, colors, _)| {
                choices & if colors == 0 { 32 } else { colors }
            });
        let mask = if mask == 0 { choices } else { mask };
        self.grant_protection(ability, 1 << mask.trailing_zeros());
    }
    fn grant_protection(&mut self, ability: ProtectionAbility, mask: u8) {
        let stamp = self.next_effect_timestamp();
        let p = self.player_mut(ability.caster);
        if let Some(body) = p.battlefield.iter_mut().find(|b| {
            b.id == ability.target
                && b.targetable_from(ability.caster, ability.caster, ability.source_colors)
        }) {
            body.grant_until_cleanup(TemporaryKeyword::Protection(mask), stamp);
            self.check_losses();
        }
    }
}
