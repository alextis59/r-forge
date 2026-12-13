use super::{Card, CastFrom, Game, Seat, SpellMana, Target, depths::PermanentRef};
use std::sync::Arc;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TransformingFaces<'a> {
    printed: Arc<[Card<'a>; 2]>,
    displayed: CardFace,
    modal: bool,
    transformed: bool,
    pub(super) copied_permanent: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CardFace {
    Front,
    Back,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum WerewolfCondition {
    NoSpells,
    TwoSpellsByOnePlayer,
}

impl WerewolfCondition {
    pub(super) fn matches(self, casts: [u32; Seat::MAX]) -> bool {
        match self {
            Self::NoSpells => casts == [0; Seat::MAX],
            Self::TwoSpellsByOnePlayer => casts.into_iter().any(|n| n >= 2),
        }
    }
}

impl<'a> Card<'a> {
    pub(crate) fn double_faced(front: Self, back: Self, modal: bool) -> Self {
        let faces = Arc::new([front, back]);
        let mut card = faces[0].clone();
        card.transforming = Some(TransformingFaces {
            printed: faces,
            displayed: CardFace::Front,
            modal,
            transformed: false,
            copied_permanent: false,
        });
        card
    }

    pub fn is_transforming_card(&self) -> bool {
        self.transforming.is_some()
    }

    pub fn is_modal_double_faced(&self) -> bool {
        self.transforming.as_ref().is_some_and(|faces| faces.modal)
    }

    pub fn modal_back_spell(&self) -> Option<&Self> {
        let faces = self.transforming.as_ref()?;
        let back = &faces.printed[1];
        (faces.modal
            && faces.displayed == CardFace::Front
            && !back.is_land()
            && back.has_spell_ability())
        .then_some(back)
    }

    /// A land play chooses a face before the permanent enters the battlefield.
    pub fn land_face(&self, face: CardFace) -> Option<&Self> {
        if face == CardFace::Back && !self.is_modal_double_faced() {
            return None;
        }
        let card = if self.displayed_face() == face {
            self
        } else {
            self.other_face()?
        };
        card.is_land().then_some(card)
    }

    pub fn first_land_face(&self) -> Option<CardFace> {
        if self.is_land() {
            Some(CardFace::Front)
        } else {
            self.land_face(CardFace::Back).map(|_| CardFace::Back)
        }
    }

    /// The physical transform flag can differ from the displayed face on a simulation copy.
    pub(super) fn transform_destination_is_permanent(&self) -> bool {
        self.transforming
            .as_ref()
            .is_some_and(|faces| faces.printed[usize::from(!faces.transformed)].is_permanent_card())
    }

    pub fn is_transformed(&self) -> bool {
        self.transforming
            .as_ref()
            .is_some_and(|faces| faces.transformed)
    }

    pub fn displayed_face(&self) -> CardFace {
        self.transforming
            .as_ref()
            .map_or(CardFace::Front, |faces| faces.displayed)
    }

    pub fn other_face(&self) -> Option<&Self> {
        let faces = self.transforming.as_ref()?;
        Some(&faces.printed[usize::from(faces.displayed == CardFace::Front)])
    }

    pub(super) fn remove_legendary(&mut self) {
        self.legendary = false;
        if self.has_type("Legendary") {
            self.battlefield_types = Some(
                self.current_types()
                    .split_ascii_whitespace()
                    .filter(|&t| t != "Legendary")
                    .collect::<Vec<_>>()
                    .join(" ")
                    .into(),
            );
        }
    }

    pub(super) fn modify_copiable_faces(&mut self, change: impl Fn(&mut Self)) {
        change(self);
        if let Some(faces) = &mut self.transforming {
            for face in Arc::make_mut(&mut faces.printed) {
                change(face);
            }
        }
    }

    pub(super) fn add_copiable_types(&mut self, added: &str) {
        self.modify_copiable_faces(|card| {
            let missing = added.split(" & ").filter(|ty| !card.has_type(ty));
            let mut types = None;
            for ty in missing {
                let current = types.get_or_insert_with(|| card.current_types().to_owned());
                if matches!(ty, "Artifact" | "Enchantment") {
                    current.insert(0, ' ');
                    current.insert_str(0, ty);
                } else {
                    current.push(' ');
                    current.push_str(ty);
                }
            }
            if let Some(types) = types {
                card.battlefield_types = Some(types.into());
            }
        });
    }

    pub(super) fn add_copiable_haste(&mut self) {
        self.modify_copiable_faces(|face| face.keywords.haste = true);
    }

    pub(super) fn change_face(&mut self, back: bool) {
        if let Some(faces) = &mut self.transforming {
            faces.transformed = back;
            self.display(if back {
                CardFace::Back
            } else {
                CardFace::Front
            });
        }
    }

    fn display(&mut self, face: CardFace) -> bool {
        let Some(faces) = self
            .transforming
            .as_ref()
            .filter(|faces| faces.displayed != face)
        else {
            return false;
        };
        let mut next = faces.printed[usize::from(face == CardFace::Back)].clone();
        next.transforming = Some(TransformingFaces {
            printed: Arc::clone(&faces.printed),
            displayed: face,
            modal: faces.modal,
            transformed: faces.transformed,
            copied_permanent: faces.copied_permanent,
        });
        next.game_id = self.game_id;
        next.zone_changes = self.zone_changes;
        next.owner = self.owner;
        next.commander = self.commander;
        next.is_token = self.is_token;
        next.edition = self.edition;
        next.collector = self.collector;
        next.graveyard_id = self.graveyard_id;
        next.exile_id = self.exile_id;
        next.exile_cast_by = self.exile_cast_by;
        next.is_castable_copy = self.is_castable_copy;
        next.silver_counters = self.silver_counters;
        next.deferred_on_turn = self.deferred_on_turn;
        next.seen_in_hand_by = self.seen_in_hand_by;
        next.exiled_by = self.exiled_by;
        next.times_kicked = self.times_kicked;
        next.second_kicker_paid = self.second_kicker_paid;
        next.time_counters = self.time_counters;
        if self.colors_before_reanimation.is_some() {
            next.colors_before_reanimation = Some(next.colors);
            next.colors |= 4;
        }
        self.transfer_physical_modifications(&mut next);
        *self = next;
        true
    }
}

impl<'a> Game<'a> {
    pub(crate) fn select_modal_back(
        &mut self,
        caster: Seat,
        source: CastFrom,
    ) -> Result<(), &'static str> {
        self.with_source_slot(caster, source, |card| {
            if card.modal_back_spell().is_none() {
                return Err("missing modal back-face spell");
            }
            card.display(CardFace::Back);
            Ok(())
        })
    }

    /// Cast the back face with its own characteristics and the physical card's zone permission.
    pub fn cast_modal_back(
        &mut self,
        caster: Seat,
        source: CastFrom,
        target: Target,
        x: u16,
        mana: SpellMana,
    ) -> Result<(), &'static str> {
        self.select_modal_back(caster, source)?;
        let result = if target != Target::None
            && source
                .card_in(self, caster)
                .is_some_and(|spell| !self.aim_spell(caster, spell, &mut Target::None, target))
        {
            Err("invalid modal back-face target")
        } else {
            self.cast_from_with_mana(caster, source, target, x, mana)
        };
        if result.is_err() {
            self.with_source_slot(caster, source, |card| {
                card.display(CardFace::Front);
                Ok(())
            })?;
        }
        result
    }

    /// Transform a permanent in place, keeping its counters, attachments and battlefield visit.
    pub fn transform_permanent(&mut self, source: PermanentRef) -> bool {
        self.change_battlefield_face(source, None)
    }

    /// Forge's setState selects the displayed face independently of the physical transform flag.
    pub fn set_card_face(&mut self, source: PermanentRef, face: CardFace) -> bool {
        self.change_battlefield_face(source, Some(face))
    }

    fn change_battlefield_face(&mut self, source: PermanentRef, display: Option<CardFace>) -> bool {
        if !self.change_face_in_place(source, display) {
            return false;
        }
        self.refresh_land_types();
        self.refresh_reflected_mana();
        self.check_losses();
        true
    }

    pub(super) fn transform_creatures_of_type(&mut self, kind: &str) {
        let mut affected = Vec::new();
        for controller in [self.active, self.active.opponent()] {
            for body in &self.player(controller).battlefield {
                if body.card.has_type("Creature") && body.card.has_type(kind) {
                    affected.push(PermanentRef {
                        controller,
                        id: body.id,
                    });
                }
            }
        }
        for source in affected {
            self.change_face_in_place(source, None);
        }
        self.refresh_land_types();
        self.refresh_reflected_mana();
    }

    fn change_face_in_place(&mut self, source: PermanentRef, display: Option<CardFace>) -> bool {
        let player = &mut self.players[source.controller as usize];
        let Some(index) = player.battlefield.iter().position(|b| b.id == source.id) else {
            return false;
        };
        let body = &mut player.battlefield[index];
        let physical = body.physical_card();
        if !body.can_transform() {
            return false;
        }
        if display == Some(physical.displayed_face()) {
            return false;
        }
        let back = !physical.is_transformed();
        let change = |card: &mut Card| {
            if let Some(face) = display {
                card.display(face);
            } else {
                card.change_face(back);
            }
        };
        if display.is_none() {
            body.transforms += 1;
        }
        if let Some(physical) = body
            .printed_before_copy
            .as_deref_mut()
            .or(body.before_temporary_copy.as_deref_mut())
        {
            change(physical);
            return true;
        }
        body.undo_land_type();
        change(&mut body.card);
        body.apply_land_types(&self.land_effects, self.land_animation_stamps);
        body.summoning_sick = body.entered_since_untap && body.card.has_type("Creature");
        let face = body.card.clone();
        player.observe_permanent_abilities(&face);
        player.refresh_granted_haste();
        true
    }
}

impl<'a> Game<'a> {
    pub(super) fn return_transformed(
        &mut self,
        controller: Seat,
        source: super::control::Visit,
        edition: &'a str,
        token: super::TokenEffect<'a>,
    ) -> Result<(), &'static str> {
        use super::{Destination, counters::EntryOrigin};
        let Some(reference) = source.find(self) else {
            return Ok(());
        };
        let body = self
            .permanent_by_ref(reference)
            .expect("located departure source");
        let ids: Vec<_> = body
            .merged_cards()
            .iter()
            .filter_map(|card| card.game_id)
            .chain(std::iter::once(source.card_id()))
            .collect();
        let first = self
            .player_slots()
            .map(|player| player.map_or(0, |p| p.next_exile));
        self.remove_target(reference.target(), Destination::Exile);

        let mut returning: [Vec<Card<'a>>; Seat::MAX] = Default::default();
        for &seat in self.seats() {
            let current = &mut self.players[seat as usize].exile;
            for mut card in current.extract_if(.., |card| {
                card.exile_id.is_some_and(|id| id >= first[seat as usize])
                    && card.game_id.is_some_and(|id| ids.contains(&id))
                    && !card.is_modal_double_faced()
                    && card.other_face().is_some_and(Card::is_permanent_card)
            }) {
                card.change_face(true);
                returning[seat as usize].push(card);
            }
        }
        if returning.iter().all(Vec::is_empty) {
            return Ok(());
        }
        self.enter_simultaneously(returning, [EntryOrigin::Exile; Seat::MAX], false);
        if self
            .players
            .iter()
            .flat_map(|p| &p.battlefield)
            .any(|b| b.card.game_id.is_some_and(|id| ids.contains(&id)))
        {
            self.make_tokens(controller, edition, token, 0)?;
        }
        Ok(())
    }
}

impl super::Player<'_> {
    // GameCopier rebuilds printed cards from paper, then restores the displayed state.
    // TokenInfo additionally restores the source's physical backside flag.
    pub(super) fn restore_simulation_faces(&mut self) {
        if !self.seen_transforming {
            return;
        }
        for body in &mut self.battlefield {
            if body.card.is_token {
                continue;
            }
            for card in std::iter::once(&mut body.card)
                .chain(body.before_land_type.as_deref_mut())
                .chain(body.before_ability_grants.as_deref_mut())
                .chain(body.printed_before_copy.as_deref_mut())
                .chain(body.before_temporary_copy.as_deref_mut())
            {
                if let Some(faces) = &mut card.transforming {
                    faces.transformed = false;
                }
            }
        }
    }
}

impl TransformingFaces<'_> {
    pub(super) fn same_snapshot_faces(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.printed, &other.printed)
            || self
                .printed
                .iter()
                .zip(other.printed.iter())
                .all(|(a, b)| a.same_checkpoint(b))
    }
}
impl super::Player<'_> {
    pub(super) fn has_land_count(&self, check: super::phase_trigger::CountCheck) -> bool {
        check.allows(
            self.battlefield
                .iter()
                .filter(|body| body.card.is_land())
                .count() as i64,
        )
    }
}
