//! Play permissions granted by a resolving ability and tied to a card's library visit.
use super::{
    Card, CardFace, CastCosts, CastFrom, Game, Outcome, ResolutionChoice, Seat, SpellMana,
    StackItem, Target, board_ability::Effect, commander::LibraryPlay, control::Visit,
    depths::PermanentRef, land_play::LandOrigin, modal::ModeChoice, split_card::Half,
};

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum SpellFace {
    #[default]
    Front,
    Back,
    Adventure,
    Omen,
    Split(Half),
}

#[derive(Clone, Copy, Debug)]
pub enum Choice<'c> {
    Decline,
    Land(CardFace),
    Spell(Cast<'c>),
}

#[derive(Clone, Copy, Debug)]
pub struct Cast<'c> {
    pub target: Target,
    pub face: SpellFace,
    pub modes: Option<&'c [ModeChoice]>,
    pub permanent_targets: &'c [PermanentRef],
    pub division: Option<&'c [(Target, u16)]>,
    pub discards: Option<&'c [usize]>,
    pub additional_choice: Option<usize>,
    pub x: u16,
    pub mana: SpellMana,
    pub kicks: u16,
    pub second_kick: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct WindowCast<'c> {
    /// Zero is the top card of the library.
    pub depth: usize,
    pub cast: Cast<'c>,
}

impl Default for Cast<'_> {
    fn default() -> Self {
        Self {
            target: Target::None,
            face: SpellFace::Front,
            modes: None,
            permanent_targets: &[],
            division: None,
            discards: None,
            additional_choice: None,
            x: 0,
            mana: SpellMana::Auto,
            kicks: 0,
            second_kick: false,
        }
    }
}

impl SpellFace {
    pub(super) const ALL: [Self; 6] = [
        Self::Front,
        Self::Back,
        Self::Adventure,
        Self::Omen,
        Self::Split(Half::Left),
        Self::Split(Half::Right),
    ];

    pub(super) fn spell<'s, 'a>(self, card: &'s Card<'a>) -> Option<&'s Card<'a>> {
        let face = match self {
            Self::Front if card.split_half(Half::Left).is_none() => card,
            Self::Back => card.modal_back_spell()?,
            Self::Adventure => card.adventure_spell()?,
            Self::Omen => card.omen_spell()?,
            Self::Split(half) => card.split_half(half)?,
            _ => return None,
        };
        (face.has_spell_ability() && !face.is_land()).then_some(face)
    }
}

impl<'a> Game<'a> {
    /// Choose from the offered cards, listed from deepest to topmost. None declines.
    pub fn resolve_library_window<'c>(
        &mut self,
        controller: Seat,
        choose: impl FnOnce(&[Card<'a>]) -> Option<WindowCast<'c>>,
    ) -> Result<(), &'static str> {
        let Some(StackItem::BoardAbility(pending)) = self.stack.last() else {
            return Err("expected a library cast ability");
        };
        let Effect::CastFromLibraryWindow(look) = pending.effect else {
            return Err("expected a library cast ability");
        };
        if pending.activator != controller
            || self.outcome != Outcome::InProgress
            || self.stack.needs_priority_trigger_order()
        {
            return Err("this player cannot choose for the library cast");
        }
        if !self.player(controller).library.is_empty() && look != 0 {
            self.priority_barrier("Information revealed");
        }
        let library = &self.player(controller).library;
        // The general library representation runs from the bottom card to the top.
        let cards = &library[library.len().saturating_sub(usize::from(look))..];
        let choice = choose(cards);
        let mut next = self.clone();
        next.resolve_top_choices(ResolutionChoice::LibraryWindowCast(choice), None)?;
        self.commit_game_copy(next);
        Ok(())
    }

    pub(super) fn cast_from_library_window(
        &mut self,
        seat: Seat,
        look: u16,
        selection: ResolutionChoice,
    ) -> Result<(), &'static str> {
        let look = usize::from(look).min(self.player(seat).library.len());
        let library = &self.player(seat).library;
        let mut watched: Vec<_> = library
            .iter()
            .rev()
            .take(look)
            .map(|card| Visit::from_card(card).expect("library card ID"))
            .collect();
        if look != 0 {
            self.priority_barrier("Information revealed");
        }
        if let ResolutionChoice::LibraryWindowCast(choice) = selection {
            if let Some(WindowCast { depth, cast }) = choice {
                let &visit = watched
                    .get(depth)
                    .ok_or("card is outside the library window")?;
                self.cast_granted_spell(
                    seat,
                    CastFrom::EffectLibrary(LibraryPlay { visit, look }),
                    cast,
                    false,
                )?;
            }
        } else {
            let library = &self.player(seat).library;
            let first = library.len() - look;
            let mut candidates: Vec<_> = library[first..]
                .iter()
                .rev()
                .zip(&watched)
                .map(|(card, &visit)| (crate::state_evaluator::deploy_value(card), visit))
                .collect();
            candidates.sort_by_key(|&(value, _)| std::cmp::Reverse(value));
            for (_, visit) in candidates {
                if self.play_library_card(seat, LibraryPlay { visit, look }, true, None)? {
                    break;
                }
            }
        }
        watched.sort_unstable();
        let indices: Vec<_> = self
            .player(seat)
            .library
            .iter()
            .enumerate()
            .rev()
            .filter_map(|(index, card)| {
                let visit = Visit::from_card(card)?;
                watched.binary_search(&visit).is_ok().then_some(index)
            })
            .collect();
        let mut rest: Vec<_> = indices
            .into_iter()
            .map(|i| self.take_peeked_library_card(seat, i).0)
            .collect();
        if !rest.is_empty() {
            self.rng.shuffle(&mut rest);
            let p = self.player_mut(seat);
            p.revealed_bottom.clear();
            p.library.splice(..0, rest);
        }
        Ok(())
    }

    pub(super) fn play_library_card(
        &mut self,
        seat: Seat,
        grant: LibraryPlay,
        spells_only: bool,
        choice: Option<Choice>,
    ) -> Result<bool, &'static str> {
        let from = CastFrom::EffectLibrary(grant);
        let Some(card) = from.card_in(self, seat) else {
            return Ok(false);
        };
        match choice {
            Some(Choice::Decline) => Ok(false),
            Some(Choice::Land(face)) if !spells_only => {
                self.play_land_for(seat, LandOrigin::EffectLibrary(grant), Some(face))?;
                Ok(true)
            }
            Some(Choice::Land(_)) => Err("this ability only casts spells"),
            Some(Choice::Spell(cast)) => {
                self.cast_granted_spell(seat, from, cast, false)?;
                Ok(true)
            }
            None => {
                if !spells_only
                    && let Some(face) = card.first_land_face()
                    && self
                        .play_land_for(seat, LandOrigin::EffectLibrary(grant), Some(face))
                        .is_ok()
                {
                    return Ok(true);
                }
                Ok(self.try_cast_granted_spell(seat, from))
            }
        }
    }

    pub(super) fn try_cast_granted_spell(&mut self, seat: Seat, from: CastFrom) -> bool {
        for face in SpellFace::ALL {
            let Some(card) = from.card_in(self, seat).and_then(|c| face.spell(c)) else {
                continue;
            };
            if card.cost.x_symbols > 0 && !card.is_permanent_card() {
                continue;
            }
            let Some(target) = self.exile_target(seat, card) else {
                continue;
            };
            if self
                .cast_granted_spell(
                    seat,
                    from,
                    Cast {
                        face,
                        target,
                        ..Default::default()
                    },
                    true,
                )
                .is_ok()
            {
                return true;
            }
        }
        false
    }

    pub(super) fn cast_granted_spell(
        &mut self,
        seat: Seat,
        source: CastFrom,
        cast: Cast,
        automatic: bool,
    ) -> Result<(), &'static str> {
        if source
            .card_in(self, seat)
            .and_then(|card| cast.face.spell(card))
            .is_none()
        {
            return Err("this face cannot be cast");
        }
        match cast.face {
            SpellFace::Front => {}
            SpellFace::Back => self.select_modal_back(seat, source)?,
            SpellFace::Adventure | SpellFace::Omen => {
                self.select_secondary_for_cast(seat, source, cast.face == SpellFace::Adventure)?;
            }
            SpellFace::Split(half) => self.select_split_half(seat, source, half)?,
        }
        let costs = CastCosts {
            modes: cast.modes,
            permanent_targets: cast.permanent_targets,
            division: cast.division,
            discards: cast.discards,
            additional_choice: cast.additional_choice,
            x: cast.x,
            mana: cast.mana,
            kicks: cast.kicks,
            second_kick: cast.second_kick,
            ..Default::default()
        };
        let result = if automatic
            && self.free_cast_decision(seat, source, cast.target, false, true)
                == super::FreeCastDecision::RejectedBySimulation
        {
            Err("AI declines this free cast")
        } else {
            self.commit_cast(seat, source, cast.target, costs, |_, _| {})
        };
        if result.is_err() {
            self.restore_spell_face(seat, source);
            if cast.face == SpellFace::Back {
                self.with_source_slot(seat, source, |card| {
                    card.change_face(false);
                    Ok(())
                })?;
            }
        }
        result
    }
}
