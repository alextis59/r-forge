use super::{
    Card, Equipment, Game, InPlay, ManaCost, Seat, StackItem,
    batch_entry::{PumpTrigger, TargetPump},
    depths::PermanentRef,
};
use std::{
    borrow::Cow,
    collections::{HashMap, HashSet},
    sync::LazyLock,
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Fortification {
    pub(crate) cost: ManaCost,
    pub(crate) indestructible: bool,
    pub(crate) when_land_taps: Option<TargetPump>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LatticeRules {
    pub(crate) artifacts: bool,
    pub(crate) colorless: bool,
    pub(crate) mana: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct AttachTrigger<'a> {
    pub(crate) valid: &'a str,
    pub(crate) preferred: Option<&'a str>,
    pub(crate) minimum: usize,
    pub(crate) maximum: usize,
    pub(crate) targets_equipment: bool,
    pub(crate) use_entrant: bool,
    pub(crate) optional: bool,
    pub(crate) follow_up: Option<AttachBonus<'a>>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct AttachBonus<'a> {
    pub(crate) valid: Option<&'a str>,
    pub(crate) pump: TargetPump,
}

impl AttachTrigger<'_> {
    pub(super) fn pair(
        self,
        anchor: PermanentRef,
        target: PermanentRef,
    ) -> (PermanentRef, PermanentRef) {
        if self.targets_equipment {
            (target, anchor)
        } else {
            (anchor, target)
        }
    }
}

impl LatticeRules {
    fn add(&mut self, rules: Self) {
        self.artifacts |= rules.artifacts;
        self.colorless |= rules.colorless;
        self.mana |= rules.mana;
    }
}

impl Card<'_> {
    pub(super) fn set_lattice_color(&mut self, colorless: bool) {
        if colorless {
            if self.colors != 0 {
                self.before_lattice_color.get_or_insert(self.colors);
                self.colors = 0;
            }
        } else if let Some(colors) = self.before_lattice_color.take() {
            self.colors = colors;
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct TapTrigger {
    pub(super) source: PermanentRef,
    pub(super) colors: u8,
    pub(super) rule: TargetPump,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum AttachKind {
    Equip,
    Fortify,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EquipTiming {
    AnyTurn,
    ControllerTurn,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FirstEquip {
    AnyTurn,
    ControllerTurn,
    EnduringStory,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EquipPayment {
    Printed,
    FreeFirst,
}

impl AttachKind {
    pub(super) fn cost(self, card: &Card) -> Option<ManaCost> {
        match self {
            Self::Equip => card.equipment.map(|equip| equip.equip_cost),
            Self::Fortify => card.fortification.map(|fortify| fortify.cost),
        }
    }

    pub(super) fn matches(self, body: &InPlay) -> bool {
        match self {
            Self::Equip => body.power_toughness().is_some(),
            Self::Fortify => body.card.is_land(),
        }
    }
}

pub(super) fn apply_equipment_layer(card: &mut Cow<'_, Card<'_>>) {
    if !card.has_type("Artifact") || card.has_type("Creature") || card.has_type("Equipment") {
        return;
    }
    static ARTIFACT_TYPES: LazyLock<HashSet<&'static str>> = LazyLock::new(|| {
        include_str!("../../resources/lists/TypeLists.txt")
            .lines()
            .skip_while(|line| *line != "[ArtifactTypes]")
            .skip(1)
            .take_while(|line| !line.starts_with('['))
            .map(|line| line.split(':').next().unwrap())
            .collect()
    });
    let c = card.to_mut();
    let mut types: Vec<_> = c
        .current_types()
        .split_whitespace()
        .filter(|kind| !ARTIFACT_TYPES.contains(kind))
        .collect();
    types.push("Equipment");
    c.battlefield_types = Some(types.join(" ").into());
    let value = c.printed_mana_value().try_into().unwrap_or(u16::MAX);
    c.equipment = Some(Equipment {
        equip_cost: ManaCost::generic(value),
        power: value,
        ..Default::default()
    });
}

impl Game<'_> {
    pub(crate) fn can_equip_as_instant(&self, seat: Seat) -> bool {
        let player = self.player(seat);
        player.seen_equip_permission
            && self.outcome == super::Outcome::InProgress
            && self.phase != super::Phase::Restarted
            && player
                .battlefield
                .iter()
                .any(|body| match body.card.equip_timing {
                    Some(EquipTiming::AnyTurn) => true,
                    Some(EquipTiming::ControllerTurn) => self.is_player_turn(seat),
                    None => false,
                })
    }

    fn can_equip_for_zero(&self, seat: Seat) -> bool {
        let player = self.player(seat);
        player.seen_equip_permission
            && player.last_equip_turn != Some(self.turn)
            && player
                .battlefield
                .iter()
                .any(|body| match body.card.first_equip_free {
                    Some(FirstEquip::AnyTurn) => true,
                    Some(FirstEquip::ControllerTurn) => self.is_player_turn(seat),
                    Some(FirstEquip::EnduringStory) => {
                        player.has_effect(super::player_effect::PlayerEffect::EnduringStory)
                    }
                    None => false,
                })
    }

    pub(super) fn attachment_mana_cost(
        &self,
        seat: Seat,
        kind: AttachKind,
        printed: ManaCost,
        payment: Option<EquipPayment>,
    ) -> Option<ManaCost> {
        let free = kind == AttachKind::Equip && self.can_equip_for_zero(seat);
        match payment {
            Some(EquipPayment::Printed) => Some(printed),
            Some(EquipPayment::FreeFirst) => free.then(|| ManaCost::generic(0)),
            None if free => Some(ManaCost::generic(0)),
            None => Some(printed),
        }
    }

    pub(super) fn queue_fortified_taps(&mut self) {
        let mut taps = std::mem::take(&mut self.events.fortified_taps);
        for (_, tap) in taps.drain(..) {
            if let Some(target) = tap.rule.choose(self, tap.source, tap.colors) {
                self.pending_triggers[tap.source.controller as usize].push(StackItem::EntryPump(
                    PumpTrigger {
                        entering: 0,
                        source: tap.source,
                        target,
                        colors: tap.colors,
                        rule: tap.rule,
                        other_forests: 0,
                        optional: false,
                    },
                ));
            }
        }
        self.events.fortified_taps = taps;
    }

    pub(super) fn gear_can_attach(&self, source: PermanentRef, target: PermanentRef) -> bool {
        let Some(gear) = self.permanent_by_ref(source) else {
            return false;
        };
        let Some(recipient) = self.permanent_by_ref(target) else {
            return false;
        };
        let equipment = gear.is_equipment();
        let fortification = gear.card.has_type("Fortification");
        source != target
            && gear.power_toughness().is_none()
            && (equipment || fortification)
            && (!equipment || AttachKind::Equip.matches(recipient))
            && (!fortification || AttachKind::Fortify.matches(recipient))
            && !recipient
                .keywords()
                .protects_against(super::protection::Source::permanent(&gear.card))
            && gear.card.aura.as_ref().is_none_or(|_| {
                recipient.can_be_enchanted(source.controller, target.controller, &gear.card, false)
            })
    }

    pub fn is_equipped(&self, target: PermanentRef) -> bool {
        self.attachment_has_type(target, "Equipment")
    }

    pub fn is_fortified(&self, target: PermanentRef) -> bool {
        self.attachment_has_type(target, "Fortification")
    }

    /// Attach an Equipment or Fortification directly, without activating or targeting.
    pub fn attach_permanent(
        &mut self,
        source: PermanentRef,
        target: PermanentRef,
    ) -> Result<(), &'static str> {
        if self.outcome != super::Outcome::InProgress || !self.attach_gear(source, target) {
            return Err("illegal attachment");
        }
        self.check_state_effects();
        Ok(())
    }

    pub(super) fn attach_gear(&mut self, source: PermanentRef, target: PermanentRef) -> bool {
        if !self.gear_can_attach(source, target) {
            return false;
        }
        self.player_mut(source.controller)
            .battlefield
            .iter_mut()
            .find(|b| b.id == source.id)
            .unwrap()
            .attach_equipment(source.controller, target);
        true
    }

    pub(super) fn refresh_equipped_subtypes(&mut self) {
        if !self.players.iter().any(|p| p.seen_equipped_subtype) {
            return;
        }
        let mut sources = Vec::new();
        for &seat in self.seats() {
            for (index, equipment) in self.player(seat).battlefield.iter().enumerate() {
                if let Some(target) = equipment.equipment_target(seat)
                    && equipment.is_equipment()
                    && equipment
                        .text_characteristics()
                        .anthems
                        .iter()
                        .any(|rule| rule.equipped_subtype.is_some())
                    && self.gear_can_attach(
                        PermanentRef {
                            controller: seat,
                            id: equipment.id,
                        },
                        target,
                    )
                {
                    sources.push((seat, index, target));
                }
            }
        }
        let mut by_target: HashMap<_, Vec<_>> = HashMap::new();
        for (seat, index, target) in sources {
            let equipment = &mut self.players[seat as usize].battlefield[index];
            if equipment.equipment_attached_at == 0 {
                self.last_effect_timestamp += 1;
                equipment.equipment_attached_at = self.last_effect_timestamp;
            }
            by_target.entry(target).or_default().extend(
                equipment
                    .text_characteristics()
                    .anthems
                    .iter()
                    .filter_map(|rule| rule.equipped_subtype)
                    .map(|subtype| (equipment.equipment_attached_at, subtype)),
            );
        }
        for (&controller, player) in self.seats().iter().zip(&mut self.players) {
            for body in &mut player.battlefield {
                let target = PermanentRef {
                    controller,
                    id: body.id,
                };
                let mut grants = by_target.remove(&target).unwrap_or_default();
                grants.sort_unstable();
                grants.dedup();
                if grants != body.equipped_subtypes.as_deref().unwrap_or_default() {
                    body.equipped_subtypes = (!grants.is_empty()).then(|| grants.into());
                    body.apply_land_types(&self.land_effects, self.land_animation_stamps);
                }
            }
        }
    }

    fn attachment_has_type(&self, target: PermanentRef, ty: &str) -> bool {
        self.seats().iter().any(|&seat| {
            self.player(seat)
                .battlefield
                .iter()
                .any(|b| b.card.has_type(ty) && b.equipment_target(seat) == Some(target))
        })
    }

    pub(super) fn refresh_artifact_layers(&mut self) {
        if !self.players.iter().any(|p| p.seen_artifact_equipment_layer) {
            return;
        }
        let mut lattice = LatticeRules::default();
        let mut equipment = false;
        let mut colorless_at = 0;
        for body in self.players.iter_mut().flat_map(|p| &mut p.battlefield) {
            let card = body.text_characteristics();
            let rules = card.lattice_rules;
            lattice.add(rules);
            equipment |= card.artifacts_become_equipment;
            if rules.colorless {
                if body.effect_timestamp == 0 {
                    self.last_effect_timestamp += 1;
                    body.effect_timestamp = self.last_effect_timestamp;
                }
                colorless_at = colorless_at.max(body.effect_timestamp);
            }
        }
        for player in &mut self.players {
            for body in &mut player.battlefield {
                let effects = (lattice.artifacts, colorless_at, equipment);
                if (
                    body.lattice_artifact,
                    body.lattice_colorless_at,
                    body.artifact_equipment_layer,
                ) != effects
                    || lattice.artifacts && !body.card.has_type("Artifact")
                    || colorless_at > body.layered_color_at
                    || equipment
                        && body.card.has_type("Artifact")
                        && !body.card.has_type("Creature")
                        && !body.card.has_type("Equipment")
                {
                    (
                        body.lattice_artifact,
                        body.lattice_colorless_at,
                        body.artifact_equipment_layer,
                    ) = effects;
                    body.apply_land_types(&self.land_effects, self.land_animation_stamps);
                }
            }
            if lattice.colorless || player.lattice_colorless {
                for card in player
                    .hand
                    .iter_mut()
                    .chain(&mut player.library)
                    .chain(&mut player.graveyard)
                    .chain(&mut player.exile)
                    .chain(&mut player.command_zone)
                {
                    card.set_lattice_color(lattice.colorless);
                }
            }
            player.lattice_colorless = lattice.colorless;
            player.lattice_mana = lattice.mana;
        }
        for item in self.stack.iter_mut() {
            if let StackItem::Spell(spell) = item {
                spell.card.set_lattice_color(lattice.colorless);
            }
        }
    }
}

impl InPlay<'_> {
    pub(super) fn is_equipment(&self) -> bool {
        self.card.equipment.is_some() || self.card.has_type("Equipment")
    }
}
