//! Cards that change characteristics while casting retain their physical identity across zones.
use super::{Card, CastFrom, Game, Player, Seat, SpellMana, Target};
use std::sync::Arc;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Face<'a> {
    Main(Arc<Card<'a>>),
    Spell(Arc<Card<'a>>),
    AdventureMain(Arc<Card<'a>>),
    AdventureSpell(Arc<Card<'a>>),
    Split(Arc<super::split_card::SplitCard<'a>>),
    SplitSpell(Arc<Card<'a>>),
}

impl<'a> Card<'a> {
    pub fn omen_spell(&self) -> Option<&Self> {
        match self.omen.as_ref()? {
            Face::Main(spell) => Some(spell),
            _ => None,
        }
    }

    pub fn adventure_spell(&self) -> Option<&Self> {
        match self.omen.as_ref()? {
            Face::AdventureMain(spell) => Some(spell),
            _ => None,
        }
    }

    pub(crate) fn secondary_spell(&self) -> Option<&Self> {
        self.omen_spell().or_else(|| self.adventure_spell())
    }

    pub fn is_adventure_spell(&self) -> bool {
        matches!(self.omen, Some(Face::AdventureSpell(_)))
    }

    pub fn is_omen_spell(&self) -> bool {
        matches!(self.omen, Some(Face::Spell(_)))
    }

    fn select_secondary(&mut self, adventure: bool) -> Result<(), &'static str> {
        let spell = if adventure {
            self.adventure_spell()
        } else {
            self.omen_spell()
        }
        .ok_or("missing selected spell face")?
        .clone();
        self.set_spell_face(spell, |main| {
            if adventure {
                Face::AdventureSpell(main)
            } else {
                Face::Spell(main)
            }
        });
        Ok(())
    }

    pub(super) fn set_spell_face(
        &mut self,
        mut spell: Self,
        selected: impl FnOnce(Arc<Self>) -> Face<'a>,
    ) {
        spell.game_id = self.game_id;
        spell.zone_changes = self.zone_changes;
        spell.owner = self.owner;
        spell.commander = self.commander;
        spell.is_token = self.is_token;
        spell.is_castable_copy = self.is_castable_copy;
        spell.edition = self.edition;
        spell.collector = self.collector;
        spell.graveyard_id = self.graveyard_id;
        spell.exile_id = self.exile_id;
        spell.exile_cast_by = self.exile_cast_by;
        spell.exiled_by = self.exiled_by;
        spell.silver_counters = self.silver_counters;
        spell.deferred_on_turn = self.deferred_on_turn;
        spell.time_counters = self.time_counters;
        spell.seen_in_hand_by = self.seen_in_hand_by;
        self.transfer_physical_modifications(&mut spell);
        let main = std::mem::replace(self, spell);
        self.omen = Some(selected(Arc::new(main)));
    }

    pub(super) fn restore_spell_card(&mut self) {
        if matches!(
            self.omen,
            Some(Face::Spell(_) | Face::AdventureSpell(_) | Face::SplitSpell(_))
        ) {
            let Some(Face::Spell(main) | Face::AdventureSpell(main) | Face::SplitSpell(main)) =
                self.omen.take()
            else {
                unreachable!()
            };
            let mut main = Arc::unwrap_or_clone(main);
            main.game_id = self.game_id;
            main.zone_changes = self.zone_changes;
            main.owner = self.owner;
            main.commander = self.commander;
            main.exiled_by = self.exiled_by;
            self.transfer_physical_modifications(&mut main);
            *self = main;
        }
    }
}

impl CastFrom {
    // Locate the physical card before checking permission for the chosen spell face.
    fn spell_face_slot<'g, 'a>(
        self,
        players: &'g mut [Player<'a>],
        caster: Seat,
    ) -> Option<&'g mut Card<'a>> {
        let p = &mut players[self.zone_owner(caster) as usize];
        match self {
            Self::Hand(i) => p.hand.get_mut(i),
            Self::Command(i) => p.command_zone.get_mut(i),
            Self::LibraryTop => p.library.last_mut(),
            Self::EffectLibrary(grant) => {
                let index = grant.index(&p.library)?;
                p.library.get_mut(index)
            }
            Self::EffectSideboard(_) => self.card_mut(p),
            Self::Flashback { index, .. }
            | Self::FlashbackThree { index, .. }
            | Self::ManaFlashback(index) => p.graveyard.get_mut(index),
            Self::Graveyard(id)
            | Self::Escape { id, .. }
            | Self::GrantedEscape { id, .. }
            | Self::OtherGraveyard { id, .. }
            | Self::CreatureGraveyard { id, .. } => {
                p.graveyard.iter_mut().find(|c| c.graveyard_id == Some(id))
            }
            Self::EffectGraveyard(grant) => p
                .graveyard
                .iter_mut()
                .find(|c| c.graveyard_id == Some(grant.id)),
            Self::Airbent(id)
            | Self::Deferred(id)
            | Self::GrantedExile { id, .. }
            | Self::FreeExile { id, .. } => p.exile.iter_mut().find(|c| c.exile_id == Some(id)),
            Self::EffectExile(grant) => p.exile.iter_mut().find(|c| c.exile_id == Some(grant.id)),
        }
    }
}

impl<'a> Game<'a> {
    pub(super) fn with_source_slot<R>(
        &mut self,
        caster: Seat,
        source: CastFrom,
        update: impl FnOnce(&mut Card<'a>) -> Result<R, &'static str>,
    ) -> Result<R, &'static str> {
        update(
            source
                .spell_face_slot(&mut self.players, caster)
                .ok_or("missing card for spell face")?,
        )
    }

    pub(super) fn restore_spell_face(&mut self, caster: Seat, source: CastFrom) {
        if let Some(card) = source.spell_face_slot(&mut self.players, caster) {
            card.restore_spell_card();
        }
    }

    pub(crate) fn select_secondary_for_cast(
        &mut self,
        caster: Seat,
        source: CastFrom,
        adventure: bool,
    ) -> Result<(), &'static str> {
        if adventure {
            let exile_id = match source {
                CastFrom::GrantedExile { id, .. }
                | CastFrom::FreeExile { id, .. }
                | CastFrom::Deferred(id)
                | CastFrom::Airbent(id) => Some(id),
                CastFrom::EffectExile(grant) => Some(grant.id),
                _ => None,
            };
            if exile_id.is_some_and(|id| {
                self.adventure_caster(source.zone_owner(caster), id)
                    .is_some()
            }) {
                return Err("only the permanent face can be cast while on adventure");
            }
        }
        self.with_source_slot(caster, source, |card| card.select_secondary(adventure))
    }

    /// Cast the instant or sorcery half using the timing, targets, costs and zone
    /// permission for that spell. Failure restores the physical card's main face.
    pub fn cast_omen(
        &mut self,
        caster: Seat,
        source: CastFrom,
        target: Target,
        x: u16,
        mana: SpellMana,
    ) -> Result<(), &'static str> {
        self.cast_secondary(caster, source, target, x, mana, false)
    }

    pub fn cast_adventure(
        &mut self,
        caster: Seat,
        source: CastFrom,
        target: Target,
        x: u16,
        mana: SpellMana,
    ) -> Result<(), &'static str> {
        self.cast_secondary(caster, source, target, x, mana, true)
    }

    fn cast_secondary(
        &mut self,
        caster: Seat,
        source: CastFrom,
        target: Target,
        x: u16,
        mana: SpellMana,
        adventure: bool,
    ) -> Result<(), &'static str> {
        self.select_secondary_for_cast(caster, source, adventure)?;
        let result = if target != Target::None
            && source
                .card_in(self, caster)
                .is_some_and(|spell| !self.aim_spell(caster, spell, &mut Target::None, target))
        {
            Err("invalid spell face target")
        } else {
            self.cast_from_with_mana(caster, source, target, x, mana)
        };
        if result.is_err() {
            self.restore_spell_face(caster, source);
        }
        result
    }
}

impl<'a> Game<'a> {
    /// The resolving player keeps permission for this particular exile visit.
    pub fn adventure_caster(&self, owner: Seat, exile_id: u64) -> Option<Seat> {
        let permission = super::player_effect::PlayerEffect::Adventure { owner, exile_id };
        [Seat::One, Seat::Two]
            .into_iter()
            .find(|&seat| self.player(seat).has_effect(permission))
    }

    pub(super) fn send_on_adventure(&mut self, caster: Seat, card: Card<'a>) {
        let owner = card
            .commander
            .map_or(card.owner.unwrap_or(caster), |id| id.owner);
        let id = card.game_id;
        let copy = card.is_token || card.is_castable_copy;
        let name = card.name;
        let edition = card.edition;
        self.move_card(caster, card, super::Destination::Exile);
        if copy {
            return;
        }
        if let Some(exile_id) = self
            .player(owner)
            .exile
            .last()
            .filter(|card| card.game_id == id)
            .and_then(|card| card.exile_id)
        {
            self.player_mut(caster).has_granted_exile = true;
            self.add_source_effect(
                caster,
                super::player_effect::PlayerEffect::Adventure { owner, exile_id },
                id.map(|id| (name, id)),
                edition,
            );
        }
    }
}
