//! Basic land type changes and their effect on printed abilities (CR 305.7, 614.12).
use super::{
    Card, Game, InPlay, Permanent, Seat,
    counters::{Counters, EntryOrigin},
};
use crate::mana::{Color, PermanentMana};
use std::borrow::Cow;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LandTypeEffect {
    NonbasicMountains,
    ForestSaprolings,
    SwampCreatures,
    AllLandsGain(BasicLandType),
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(super) struct AnimationStamps {
    forest: u64,
    swamp: u64,
}

impl AnimationStamps {
    fn get(self, rule: LandTypeEffect) -> Option<(u64, u8)> {
        match rule {
            LandTypeEffect::ForestSaprolings => Some((self.forest, 1 << Color::Green as u8)),
            LandTypeEffect::SwampCreatures => Some((self.swamp, 1 << Color::Black as u8)),
            _ => None,
        }
    }

    fn from_sources(sources: &[(u64, LandTypeEffect)]) -> Self {
        let latest = |effect| {
            sources
                .iter()
                .filter(|(_, rule)| *rule == effect)
                .map(|(stamp, _)| *stamp)
                .max()
                .unwrap_or(0)
        };
        Self {
            forest: latest(LandTypeEffect::ForestSaprolings),
            swamp: latest(LandTypeEffect::SwampCreatures),
        }
    }
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct BasicLandType(Color);
impl BasicLandType {
    const NAMES: [(&'static str, Color); 5] = [
        ("Plains", Color::White),
        ("Island", Color::Blue),
        ("Swamp", Color::Black),
        ("Mountain", Color::Red),
        ("Forest", Color::Green),
    ];
    pub(crate) fn parse(name: &str) -> Option<Self> {
        Self::NAMES
            .iter()
            .find(|(ty, _)| *ty == name)
            .map(|(_, c)| Self(*c))
    }
    pub(crate) fn mask(self) -> u8 {
        1 << self.0 as u8
    }
    pub(super) fn name(self) -> &'static str {
        Self::NAMES[self.0 as usize].0
    }

    pub(super) fn on_card(card: &Card) -> u8 {
        Self::NAMES.iter().fold(0, |mask, &(name, color)| {
            mask | if card.has_type(name) {
                Self(color).mask()
            } else {
                0
            }
        })
    }
}

impl super::Player<'_> {
    pub(crate) fn controls_land_type(&self, mask: u8) -> bool {
        BasicLandType::NAMES.iter().any(|&(name, c)| {
            mask & (1 << c as u8) != 0 && self.battlefield.iter().any(|b| b.card.has_type(name))
        })
    }
}

/// A resolved spell grants the activator one additional unit when a land of this type taps for mana.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct LandManaTrigger {
    pub land: BasicLandType,
    pub mana: u8,
}

#[derive(Clone, Copy)]
struct Qualities {
    basic: bool,
    land: bool,
    land_types: u8,
    saproling: bool,
}
impl Qualities {
    fn of(card: &Card) -> Self {
        Self {
            basic: card.has_type("Basic"),
            land: card.land_on_battlefield || card.is_land(),
            land_types: BasicLandType::on_card(card),
            saproling: card.has_type("Saproling"),
        }
    }
    fn affected(self, rule: LandTypeEffect) -> bool {
        match rule {
            LandTypeEffect::NonbasicMountains => self.land && !self.basic,
            LandTypeEffect::ForestSaprolings => {
                self.land_types & BasicLandType(Color::Green).mask() != 0 || self.saproling
            }
            LandTypeEffect::SwampCreatures => {
                self.land_types & BasicLandType(Color::Black).mask() != 0
            }
            LandTypeEffect::AllLandsGain(_) => self.land,
        }
    }
    fn apply(&mut self, rule: LandTypeEffect) {
        if !self.affected(rule) {
            return;
        }
        match rule {
            LandTypeEffect::NonbasicMountains => self.land_types = BasicLandType(Color::Red).mask(),
            LandTypeEffect::ForestSaprolings => {
                self.land = true;
                self.land_types |= BasicLandType(Color::Green).mask();
                self.saproling = true;
            }
            LandTypeEffect::AllLandsGain(ty) => self.land_types |= ty.mask(),
            LandTypeEffect::SwampCreatures => {}
        }
    }

    fn latest_land_animation(
        mut self,
        order: &[LandTypeEffect],
        stamps: AnimationStamps,
    ) -> Option<(u64, u8)> {
        let mut latest = None;
        for &rule in order {
            if self.affected(rule)
                && let Some((stamp, color)) = stamps.get(rule)
                && latest.is_none_or(|(previous, _)| stamp >= previous)
            {
                latest = Some((stamp, color));
            }
            self.apply(rule);
        }
        latest
    }
}
/// An effect that changes which objects another effect applies to goes first.
/// Dependencies inside a cycle use timestamp order, while dependencies outside it still apply.
fn layer_order(
    mut sources: Vec<(u64, LandTypeEffect)>,
    mut cards: Vec<Qualities>,
) -> Vec<LandTypeEffect> {
    sources.sort_by_key(|(stamp, _)| *stamp);
    let mut order = Vec::with_capacity(sources.len());
    while !sources.is_empty() {
        let mut kinds = Vec::new();
        for &(_, kind) in &sources {
            if !kinds.contains(&kind) {
                kinds.push(kind);
            }
        }
        let n = kinds.len();
        // The modeled rules fit in a u16 dependency mask.
        let mut depends = vec![0u16; n];
        for (i, &a) in kinds.iter().enumerate() {
            for (j, &b) in kinds.iter().enumerate() {
                if a != b
                    && cards.iter().any(|&before| {
                        let mut after = before;
                        after.apply(b);
                        before.affected(a) != after.affected(a)
                    })
                {
                    depends[i] |= 1 << j;
                }
            }
        }
        for k in 0..n {
            let transitive = depends[k];
            for row in &mut depends {
                if *row & (1 << k) != 0 {
                    *row |= transitive;
                }
            }
        }
        let next = (0..n)
            .find(|&i| (0..n).all(|j| depends[i] & (1 << j) == 0 || depends[j] & (1 << i) != 0))
            .unwrap();
        let i = sources.iter().position(|&(_, r)| r == kinds[next]).unwrap();
        let (_, rule) = sources.remove(i);
        for c in &mut cards {
            c.apply(rule);
        }
        if order.last() != Some(&rule) {
            order.push(rule);
        }
    }
    order
}

pub(crate) fn land_subtype(ty: &str) -> bool {
    matches!(
        ty,
        "Plains"
            | "Island"
            | "Swamp"
            | "Mountain"
            | "Forest"
            | "Cave"
            | "Desert"
            | "Gate"
            | "Lair"
            | "Locus"
            | "Mine"
            | "Planet"
            | "Power-Plant"
            | "Sphere"
            | "Tower"
            | "Town"
            | "Urza's"
    )
}
impl<'a> Card<'a> {
    fn becomes_mountain(&self) -> bool {
        self.is_land() && !self.has_type("Basic")
    }
    fn as_mountain(&self) -> Self {
        let mut types: Vec<_> = self
            .current_types()
            .split_whitespace()
            .filter(|ty| !land_subtype(ty))
            .collect();
        if !types.contains(&"Land") {
            types.push("Land");
        }
        types.push("Mountain");
        let types = types.join(" ");
        Self {
            script: self.script,
            game_id: self.game_id,
            zone_changes: self.zone_changes,
            transforming: self.transforming.clone(),
            all_creature_types: self.all_creature_types,
            wall: self.wall,
            types: self.types,
            landwalk_qualities: super::landwalk::land_qualities(&types),
            battlefield_types: Some(types.into()),
            colors: self.colors,
            colors_before_reanimation: self.colors_before_reanimation,
            owner: self.owner,
            commander: self.commander,
            edition: self.edition,
            collector: self.collector,
            is_token: self.is_token,
            legendary: self.legendary,
            cost: self.cost,
            no_mana_cost: self.no_mana_cost,
            exiled_by: self.exiled_by,
            permanent: match self.permanent {
                Permanent::Creature {
                    power, toughness, ..
                } => Permanent::Creature {
                    power,
                    toughness,
                    lifelink: false,
                    deathtouch: false,
                },
                _ => Permanent::Land,
            },
            intrinsic_abilities_removed: true,
            mana_ability: Some(PermanentMana::tap(1 << Color::Red as u8)),
            ..Self::plain(self.name)
        }
    }
    pub fn current_types(&self) -> &str {
        self.stack_enchantment_types
            .as_deref()
            .or(self.battlefield_types.as_deref())
            .unwrap_or(self.types)
    }
    fn as_extra_land_type(&self, ty: BasicLandType) -> Self {
        let mut card = self.clone();
        let types = format!("{} {}", card.current_types(), ty.name());
        card.landwalk_qualities = super::landwalk::land_qualities(&types);
        card.battlefield_types = Some(types.into());
        let intrinsic = PermanentMana::tap(1 << ty.0 as u8);
        if !card.mana_abilities().any(|a| a == intrinsic) {
            if card.mana_production().is_none() && card.dynamic_mana.is_none() {
                card.mana_ability = Some(intrinsic);
            } else {
                card.additional_mana.push(intrinsic);
            }
        }
        card
    }
    fn as_animated_land(&self, color: Color, added_types: &[&str]) -> Self {
        let mut card = self.clone();
        let mut types: Vec<_> = self.current_types().split_whitespace().collect();
        for &ty in added_types {
            if !types.contains(&ty) {
                types.push(ty);
            }
        }
        let types = types.join(" ");
        card.landwalk_qualities = super::landwalk::land_qualities(&types);
        card.battlefield_types = Some(types.into());
        card.colors = 1 << color as u8;
        card.defined_stats = None;
        let (lifelink, deathtouch) = if let Permanent::Creature {
            lifelink,
            deathtouch,
            ..
        } = self.permanent
        {
            (lifelink, deathtouch)
        } else {
            (false, false)
        };
        card.mana_ability = self.mana_production();
        card.permanent = Permanent::Creature {
            power: 1,
            toughness: 1,
            lifelink,
            deathtouch,
        };
        let intrinsic = PermanentMana::tap(1 << color as u8);
        if !card.mana_abilities().any(|a| a == intrinsic) {
            if card.mana_ability.is_none() {
                card.mana_ability = Some(intrinsic);
            } else {
                card.additional_mana.push(intrinsic);
            }
        }
        card
    }
    fn remove_creature_type(&mut self) {
        self.battlefield_types = Some(
            self.current_types()
                .split_whitespace()
                .filter(|ty| *ty != "Creature" && !super::animation::creature_type(ty))
                .collect::<Vec<_>>()
                .join(" ")
                .into(),
        );
        self.permanent = Permanent::Enchantment;
        self.all_creature_types = false;
    }
    pub(super) fn as_entering(
        &self,
        player: &super::Player<'a>,
        order: &[LandTypeEffect],
        controller_turn: bool,
    ) -> Cow<'_, Self> {
        if let Some(template) = self.graveyard_text_template(player) {
            let text = self.with_text_of(template);
            return Cow::Owned(
                text.as_entering_types(player, order, controller_turn)
                    .into_owned(),
            );
        }
        self.as_entering_types(player, order, controller_turn)
    }

    fn as_entering_types(
        &self,
        player: &super::Player,
        order: &[LandTypeEffect],
        controller_turn: bool,
    ) -> Cow<'_, Self> {
        let entering = if controller_turn && let Some(form) = self.controller_turn_form.as_deref() {
            let mut entering = self.entry_characteristics(order).into_owned();
            let printed = entering.permanent;
            form.apply_types(&mut entering);
            form.apply_values(&mut entering, true);
            // Starting loyalty is placed alongside counters for the entering creature.
            if matches!(printed, super::Permanent::Planeswalker { .. }) {
                entering.permanent = printed;
            }
            Cow::Owned(entering)
        } else if player.below_creature_devotion(self) {
            let mut typed = self.clone();
            typed.remove_creature_type();
            if order.is_empty() && !typed.land_on_battlefield {
                Cow::Owned(typed)
            } else {
                Cow::Owned(typed.entry_characteristics(order).into_owned())
            }
        } else {
            self.entry_characteristics(order)
        };
        let layers = player.entry_creature_layers();
        if layers.removed_at != 0 && entering.has_type("Creature") {
            let mut stripped = entering.without_abilities();
            if let Some((_, (p, t))) = layers.base
                && let super::Permanent::Creature {
                    power, toughness, ..
                } = &mut stripped.permanent
            {
                *power = p;
                *toughness = t;
            }
            Cow::Owned(stripped)
        } else if player.library.is_empty()
            && let Some(form) = self.empty_library_form.as_deref()
        {
            let mut entering = entering;
            form.apply_values(entering.to_mut(), true);
            entering
        } else {
            entering
        }
    }
    pub(super) fn entry_characteristics(&self, order: &[LandTypeEffect]) -> Cow<'_, Self> {
        let mut c = Cow::Borrowed(self);
        if self.land_on_battlefield && !self.has_type("Land") {
            c.to_mut().battlefield_types = Some(format!("{} Land", self.current_types()).into());
        }
        for rule in order {
            match rule {
                LandTypeEffect::AllLandsGain(color) if c.is_land() && !c.has_type(color.name()) => {
                    c = Cow::Owned(c.as_extra_land_type(*color));
                }
                LandTypeEffect::NonbasicMountains if c.becomes_mountain() => {
                    c = Cow::Owned(c.as_mountain())
                }
                LandTypeEffect::ForestSaprolings
                    if c.has_type("Forest") || c.has_type("Saproling") =>
                {
                    c = Cow::Owned(c.as_animated_land(
                        Color::Green,
                        &["Land", "Creature", "Forest", "Saproling"],
                    ))
                }
                LandTypeEffect::SwampCreatures if c.has_type("Swamp") => {
                    c = Cow::Owned(c.as_animated_land(Color::Black, &["Land", "Creature"]))
                }
                _ => {}
            }
        }
        c
    }
}
impl<'a> InPlay<'a> {
    pub(super) fn copyable_card(&self) -> &Card<'a> {
        self.before_land_type
            .as_deref()
            .or(self.before_ability_grants.as_deref())
            .unwrap_or(&self.card)
    }
    pub(super) fn undo_land_type(&mut self) {
        self.layered_color_at = 0;
        self.undo_granted_abilities();
        if let Some(original) = self.before_land_type.take() {
            self.card = *original;
        }
    }
    fn initial_land_qualities(&self) -> Qualities {
        let base = self.text_characteristics();
        let chosen = self.extra_chosen_type(base);
        let rules = self.animations.as_deref().unwrap_or(&[]);
        if chosen.is_none() && rules.is_empty() && self.equipped_subtypes.is_none() {
            return Qualities::of(base);
        }
        let mut typed = base.clone();
        if let Some(ty) = chosen {
            typed.battlefield_types = Some(format!("{} {ty}", typed.current_types()).into());
        }
        apply_timed_type_changes(
            &mut typed,
            rules,
            self.equipped_subtypes.as_deref().unwrap_or_default(),
        );
        Qualities::of(&typed)
    }

    fn extra_chosen_type(&self, base: &Card) -> Option<&'static str> {
        self.chosen_creature_type()
            .filter(|ty| base.adds_chosen_creature_type && !base.has_type(ty))
    }

    pub(super) fn apply_land_types(&mut self, order: &[LandTypeEffect], stamps: AnimationStamps) {
        let mut color = self.temporary_color;
        let mut set_color = |stamp, colors| {
            if color.is_none_or(|(earlier, _)| stamp >= earlier) {
                color = Some((stamp, colors));
            }
        };
        if self.lattice_colorless_at != 0 {
            set_color(self.lattice_colorless_at, 0);
        }
        self.undo_land_type();
        let mut base_override = self
            .graveyard_text
            .as_deref()
            .filter(|_| self.card.graveyard_text_discard.is_some())
            .map(|template| self.card.with_text_of(template));
        if let Some(ty) = self.extra_chosen_type(base_override.as_ref().unwrap_or(&self.card)) {
            let base = base_override.get_or_insert_with(|| self.card.clone());
            base.battlefield_types = Some(format!("{} {ty}", base.current_types()).into());
        }
        if self.became_reanimation_aura
            && let Some(spec) = self.card.sticker_reanimation_aura.as_deref()
        {
            let base = base_override.get_or_insert_with(|| self.card.clone());
            base.battlefield_types = Some(format!("{} Aura", base.current_types()).into());
            let mut aura = spec.clone();
            aura.linked_creature = self.reanimated_by_aura.map(|(_, visit)| visit);
            base.aura = Some(std::sync::Arc::new(aura));
        }
        let base = base_override.as_ref().unwrap_or(&self.card);
        let form = base
            .controller_turn_form
            .as_deref()
            .filter(|_| self.own_turn_form_active);
        let station = self.station_form().cloned();
        self.station_active = station.is_some();
        let animations = self.animations.as_deref().unwrap_or(&[]);
        self.layered_base_stamp = animations
            .iter()
            .rfind(|a| !a.rule.types_only)
            .map_or(0, |a| a.stamp);
        let mut effective = if animations.is_empty()
            && station.is_none()
            && form.is_none()
            && !self.below_creature_devotion
            && self.equipped_subtypes.is_none()
        {
            if (stamps.forest != 0 || stamps.swamp != 0)
                && let Some((stamp, colors)) =
                    Qualities::of(base).latest_land_animation(order, stamps)
            {
                self.layered_base_stamp = stamp;
                set_color(stamp, colors);
            }
            base.entry_characteristics(order)
        } else {
            let mut typed = base.clone();
            if let Some(form) = form {
                form.apply_types(&mut typed);
            }
            if self.below_creature_devotion {
                typed.remove_creature_type();
            }
            if let Some(rule) = &station {
                rule.apply_types(&mut typed);
            }
            let pending = apply_timed_type_changes(
                &mut typed,
                animations,
                self.equipped_subtypes.as_deref().unwrap_or_default(),
            );
            // A type change can make one of the static animations apply.
            // Power, toughness and color still use their own timestamp order.
            let land_animation = Qualities::of(&typed).latest_land_animation(order, stamps);
            if let Some((stamp, colors)) = land_animation {
                self.layered_base_stamp = self.layered_base_stamp.max(stamp);
                set_color(stamp, colors);
            }
            let mut layered = if order.is_empty() && !typed.land_on_battlefield {
                typed
            } else {
                typed.entry_characteristics(order).into_owned()
            };
            if !pending.is_empty() && layered.has_type("Creature") {
                for &(_, subtype) in pending {
                    add_equipped_subtype(&mut layered, subtype);
                }
            }
            if let Some(form) = form {
                form.apply_values(&mut layered, land_animation.is_none());
            }
            if let Some(rule) = &station {
                rule.apply_values(&mut layered, land_animation.is_none());
            }
            for timed in animations {
                timed.rule.apply_values(
                    &mut layered,
                    land_animation.is_none_or(|(stamp, _)| timed.stamp >= stamp),
                );
                if let Some(colors) = timed.rule.colors {
                    set_color(timed.stamp, colors);
                }
            }
            Cow::Owned(layered)
        };
        if self.enchant_nonlands && !effective.is_land() && !effective.has_type("Enchantment") {
            effective.to_mut().battlefield_types =
                Some(format!("{} Enchantment", effective.current_types()).into());
        }
        if (self.artifact_type_effect || self.lattice_artifact) && !effective.has_type("Artifact") {
            effective.to_mut().battlefield_types =
                Some(format!("{} Artifact", effective.current_types()).into());
        }
        if self.artifact_equipment_layer {
            super::artifact_attachments::apply_equipment_layer(&mut effective);
        }
        if self.amass_types != 0 {
            for kind in super::amass::ArmyType::ALL {
                if self.amass_types & kind.mask() != 0 && !effective.has_type(kind.name()) {
                    effective.to_mut().battlefield_types =
                        Some(format!("{} {}", effective.current_types(), kind.name()).into());
                }
            }
        }
        let creature = self.creature_layers.removed_at != 0 && effective.has_type("Creature");
        let removed_at = self.abilities_removed_at.max(if creature {
            self.creature_layers.removed_at
        } else {
            0
        });
        if self.empty_library_form_active
            && removed_at == 0
            && let Some(form) = base.empty_library_form.as_deref()
        {
            let sets_base = self.effect_timestamp >= self.layered_base_stamp;
            form.apply_values(effective.to_mut(), sets_base);
            if sets_base {
                self.layered_base_stamp = self.effect_timestamp;
            }
        }
        if creature
            && let Some((stamp, (p, t))) = self.creature_layers.base
            && stamp >= self.layered_base_stamp
            && let super::Permanent::Creature {
                power, toughness, ..
            } = &mut effective.to_mut().permanent
        {
            *power = p;
            *toughness = t;
            self.layered_base_stamp = stamp;
        }
        if removed_at != 0 {
            let mut stripped = effective.without_abilities();
            for animation in animations.iter().filter(|a| a.stamp > removed_at) {
                animation.rule.apply_values(&mut stripped, false);
            }
            effective = Cow::Owned(stripped);
        }
        if let Some((stamp, mut colors)) = color {
            // Reanimation adds black to whatever the earlier setters produced.
            if self.reanimation_color_at > stamp {
                colors |= 1 << Color::Black as u8;
            }
            if effective.colors != colors {
                effective.to_mut().colors = colors;
            }
            self.layered_color_at = stamp.max(self.reanimation_color_at);
        }
        let effective = match effective {
            Cow::Owned(effective) => Some(effective),
            Cow::Borrowed(_) => base_override,
        };
        if let Some(effective) = effective {
            self.before_land_type = Some(Box::new(std::mem::replace(&mut self.card, effective)));
        }
        self.summoning_sick =
            self.entered_since_untap && matches!(self.card.permanent, Permanent::Creature { .. });
    }
}

fn apply_timed_type_changes<'a, 'g>(
    card: &mut Card<'a>,
    animations: &[super::animation::TimedAnimation<'a>],
    mut grants: &'g [(u64, &'static str)],
) -> &'g [(u64, &'static str)] {
    for animation in animations {
        while let Some((&(stamp, subtype), rest)) = grants.split_first()
            && stamp < animation.stamp
            && card.has_type("Creature")
        {
            add_equipped_subtype(card, subtype);
            grants = rest;
        }
        animation.rule.apply_types(card);
    }
    if card.has_type("Creature") {
        for &(_, subtype) in grants {
            add_equipped_subtype(card, subtype);
        }
        &[]
    } else {
        grants
    }
}

fn add_equipped_subtype(card: &mut Card<'_>, subtype: &'static str) {
    if !card.has_type(subtype) {
        card.battlefield_types = Some(format!("{} {subtype}", card.current_types()).into());
        card.wall |= subtype == "Wall";
    }
}

impl super::Player<'_> {
    fn below_creature_devotion(&self, card: &Card) -> bool {
        card.devotion_creature.is_some_and(|(colors, threshold)| {
            let mut remaining = u32::from(threshold);
            for body in &self.battlefield {
                remaining = remaining.saturating_sub(body.card.devotion_contribution(colors));
                if remaining == 0 {
                    return false;
                }
            }
            remaining > 0
        })
    }
}
impl<'a> Game<'a> {
    pub(super) fn refresh_chosen_creature_types(&mut self) {
        for player in self.players.iter_mut().filter(|p| p.seen_add_chosen_type) {
            for body in &mut player.battlefield {
                if body.text_characteristics().adds_chosen_creature_type
                    && body
                        .chosen_creature_type()
                        .is_some_and(|ty| !body.card.has_type(ty))
                {
                    body.apply_land_types(&self.land_effects, self.land_animation_stamps);
                }
            }
        }
    }
    pub(super) fn refresh_conditional_characteristics(&mut self) {
        for (&seat, player) in self.seats().iter().zip(&mut self.players) {
            if !player.seen_conditional_characteristics {
                continue;
            }
            for index in 0..player.battlefield.len() {
                let body = &player.battlefield[index];
                let base = body.text_characteristics();
                let below = player.below_creature_devotion(base);
                let own_form = seat == self.active && base.controller_turn_form.is_some();
                let has_empty_form = base.empty_library_form.is_some();
                let empty_form = has_empty_form && player.library.is_empty();
                let needs_stamp = has_empty_form && body.effect_timestamp == 0;
                let changed = body.below_creature_devotion != below
                    || body.own_turn_form_active != own_form
                    || body.empty_library_form_active != empty_form;
                if !needs_stamp && !changed {
                    continue;
                }
                let was_creature = body.card.has_type("Creature");
                let body = &mut player.battlefield[index];
                if needs_stamp {
                    self.last_effect_timestamp += 1;
                    body.effect_timestamp = self.last_effect_timestamp;
                }
                body.below_creature_devotion = below;
                body.own_turn_form_active = own_form;
                body.empty_library_form_active = empty_form;
                body.apply_land_types(&self.land_effects, self.land_animation_stamps);
                body.summoning_sick = body.entered_since_untap && body.card.has_type("Creature");
                if was_creature && !body.card.has_type("Creature") {
                    body.remove_from_combat();
                }
            }
        }
    }
    pub(super) fn refresh_land_types(&mut self) {
        let mut sources = Vec::new();
        let mut stripped_by_moon = Vec::new();
        let mut self_land = false;
        for seat in self.turn_order() {
            for b in &mut self.players[seat as usize].battlefield {
                let base = b.text_characteristics();
                self_land |= base.land_on_battlefield;
                if let Some(rule) = base.land_type_effect {
                    let nonbasic = base.land_on_battlefield || base.becomes_mountain();
                    if b.effect_timestamp == 0 {
                        self.last_effect_timestamp += 1;
                        b.effect_timestamp = self.last_effect_timestamp;
                    }
                    sources.push((b.effect_timestamp, rule));
                    if nonbasic {
                        stripped_by_moon.push(b.effect_timestamp);
                    }
                }
            }
        }
        // Removing a nonbasic land's abilities removes its continuous effect in this layer.
        if !stripped_by_moon.is_empty()
            && sources
                .iter()
                .any(|(_, r)| *r == LandTypeEffect::NonbasicMountains)
        {
            sources.retain(|(ts, r)| {
                *r == LandTypeEffect::NonbasicMountains || !stripped_by_moon.contains(ts)
            });
        }
        if sources.is_empty() && self.land_effects.is_empty() && !self_land {
            return;
        }
        self.land_animation_stamps = AnimationStamps::from_sources(&sources);
        self.land_effects = if sources.len() <= 1 {
            sources.into_iter().map(|(_, r)| r).collect()
        } else {
            layer_order(
                sources,
                self.players
                    .iter()
                    .flat_map(|p| &p.battlefield)
                    .map(InPlay::initial_land_qualities)
                    .collect(),
            )
        };
        for p in &mut self.players {
            for b in &mut p.battlefield {
                b.apply_land_types(&self.land_effects, self.land_animation_stamps);
            }
        }
        self.refresh_reflected_mana();
    }
    pub(super) fn entry_setup(
        &self,
        seat: Seat,
        card: &Card<'a>,
        origin: EntryOrigin,
        copy_counters: super::entry_copy::CopyEntryCounters,
    ) -> (Counters, bool, Option<super::TapOnEntry<'a>>) {
        let entering = card.as_entering(self.player(seat), &self.land_effects, self.active == seat);
        (
            self.entry_counters(seat, &entering, origin, 0, copy_counters),
            self.enters_tapped(seat, &entering),
            entering.tap_on_entry,
        )
    }
    pub(super) fn entry_counters(
        &self,
        seat: Seat,
        card: &Card<'a>,
        origin: EntryOrigin,
        riot_counters: u16,
        copy_counters: super::entry_copy::CopyEntryCounters,
    ) -> Counters {
        let opponent_damage = if card.keywords.bloodthirst > 0
            || card.keywords.bloodthirst_x > 0
            || matches!(
                origin,
                EntryOrigin::Stack {
                    bloodthirst_granted: 1..,
                    ..
                }
            ) {
            self.opponent_damage_this_turn(seat)
        } else {
            0
        };
        Counters::entering(
            self.player_slots(),
            seat,
            card,
            origin,
            riot_counters,
            copy_counters,
            opponent_damage,
        )
    }
    pub(crate) fn predict_land_enters_tapped(&self, seat: Seat, card: &Card) -> bool {
        let entering = card.as_entering(self.player(seat), &self.land_effects, self.active == seat);
        self.enters_tapped(seat, &entering)
            || entering.cannot_pay_entry_reveal(self.player(seat))
            || matches!(entering.tap_on_entry, Some(super::TapOnEntry::UnlessPayLife(n)) if !self.wants_entry_life_payment(seat,&entering,n))
    }
}
