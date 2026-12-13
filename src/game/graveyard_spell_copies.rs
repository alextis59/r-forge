//! Cast-entry effects that exile one graveyard card per type, then let its controller cast copies.
use super::{
    Card, CastCosts, CastFrom, Destination, Game, ResolutionChoice, Seat, StackItem, Target,
    card_identity::CardId,
    commander::{ExileCast, ExilePermission},
    rooms::Door,
};

pub const CARD_TYPES: [&str; 8] = [
    "Artifact",
    "Battle",
    "Creature",
    "Enchantment",
    "Instant",
    "Kindred",
    "Planeswalker",
    "Sorcery",
];

#[derive(Clone, Debug)]
pub(super) struct Pending {
    controller: Seat,
    limit: u16,
    targets: [Option<u64>; CARD_TYPES.len()],
}

impl Pending {
    pub(super) fn new(controller: Seat, limit: u16) -> Self {
        // Forge's optional Pump target clauses have no pump bonus and initially choose no cards.
        Self {
            controller,
            limit,
            targets: [None; CARD_TYPES.len()],
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Face {
    #[default]
    Main,
    Omen,
    Adventure,
    Door(Door),
}

/// Identify a copy by its original target's graveyard visit, even after the original is exiled.
#[derive(Clone, Copy, Debug)]
pub struct Cast<'c> {
    pub graveyard_id: u64,
    pub target: Target,
    pub face: Face,
    pub modes: Option<&'c [super::modal::ModeChoice]>,
    pub permanent_targets: &'c [super::depths::PermanentRef],
    pub division: Option<&'c [(Target, u16)]>,
    pub kicks: u16,
    pub second_kick: bool,
    pub additional_choice: Option<usize>,
    pub behold: Option<CardId>,
}
impl Cast<'_> {
    pub fn new(graveyard_id: u64, target: Target) -> Self {
        Self {
            graveyard_id,
            target,
            face: Face::Main,
            modes: None,
            permanent_targets: &[],
            division: None,
            kicks: 0,
            second_kick: false,
            additional_choice: None,
            behold: None,
        }
    }
}

impl<'a> Game<'a> {
    pub(super) fn add_castable_copy_to_exile(&mut self, caster: Seat, mut card: Card<'a>) -> u64 {
        card.game_id = Some(self.next_card_id());
        card.perpetual = Default::default();
        card.zone_changes = 0;
        card.is_token = true;
        card.is_castable_copy = true;
        card.owner = Some(caster);
        card.commander = None;
        card.exiled_by = None;
        let p = self.player_mut(caster);
        let id = p.next_exile;
        p.next_exile += 1;
        card.exile_id = Some(id);
        p.exile.push(card);
        id
    }

    /// Set all target slots while the entry ability is being announced.
    pub fn choose_graveyard_spell_copy_targets(
        &mut self,
        picks: &[(&str, u64)],
    ) -> Result<(), &'static str> {
        let Some(StackItem::GraveyardSpellCopies(pending)) = self.stack.last() else {
            return Err("expected graveyard spell copy trigger");
        };
        let mut targets = [None; CARD_TYPES.len()];
        for &(kind, id) in picks {
            let index = CARD_TYPES
                .iter()
                .position(|&k| k == kind)
                .ok_or("unknown target card type")?;
            if targets[index].is_some()
                || targets.contains(&Some(id))
                || !self
                    .player(pending.controller)
                    .graveyard
                    .iter()
                    .any(|c| c.graveyard_id == Some(id) && !c.is_land() && c.has_type(kind))
            {
                return Err("invalid or duplicate graveyard target");
            }
            targets[index] = Some(id);
        }
        let Some(StackItem::GraveyardSpellCopies(pending)) = self.stack.last_mut() else {
            unreachable!()
        };
        pending.targets = targets;
        Ok(())
    }

    /// The caller can decline every cast or specify cast order and individual spell choices.
    pub fn resolve_graveyard_spell_copies(&mut self, casts: &[Cast]) -> Result<(), &'static str> {
        if !matches!(self.stack.last(), Some(StackItem::GraveyardSpellCopies(_))) {
            return Err("expected graveyard spell copy trigger");
        }
        let mut next = self.clone();
        next.resolve_top_choices(ResolutionChoice::GraveyardSpellCopies(casts), None)?;
        self.commit_game_copy(next);
        Ok(())
    }

    pub(super) fn finish_graveyard_spell_copies(
        &mut self,
        pending: Pending,
        choice: ResolutionChoice,
    ) -> Result<(), &'static str> {
        let seat = pending.controller;
        let mut exiled = Vec::new();
        for (kind, id) in CARD_TYPES.into_iter().zip(pending.targets) {
            let Some(id) = id else { continue };
            let Some(index) = self
                .player(seat)
                .graveyard
                .iter()
                .position(|c| c.graveyard_id == Some(id) && !c.is_land() && c.has_type(kind))
            else {
                continue;
            };
            let card = self.player_mut(seat).graveyard.remove(index);
            let before = self.player(seat).next_exile;
            self.move_card(seat, card, Destination::Exile);
            if self.player(seat).next_exile > before {
                exiled.push((id, before));
            }
        }
        if exiled.is_empty()
            && !matches!(choice, ResolutionChoice::GraveyardSpellCopies(casts) if !casts.is_empty())
        {
            return Ok(());
        }
        let mut remaining = u32::from(pending.limit);
        self.stack.hold_triggers();
        let result = if let ResolutionChoice::GraveyardSpellCopies(casts) = choice {
            casts.iter().try_for_each(|&cast| {
                let index = exiled
                    .iter()
                    .position(|(id, _)| *id == cast.graveyard_id)
                    .ok_or("the selected original is unavailable")?;
                let (_, exile_id) = exiled.remove(index);
                remaining -= self.cast_graveyard_copy(seat, exile_id, remaining, Some(cast))?;
                Ok(())
            })
        } else {
            while !exiled.is_empty() {
                let mut legal = Vec::new();
                for (i, &(_, exile_id)) in exiled.iter().enumerate() {
                    let mut next = self.clone();
                    if let Ok(cost) = next.cast_graveyard_copy(seat, exile_id, remaining, None) {
                        let original = self
                            .player(seat)
                            .exile
                            .iter()
                            .find(|c| c.exile_id == Some(exile_id))
                            .unwrap();
                        legal.push((i, original, cost, next));
                    }
                }
                // PlayAi uses getBestAI. An all-creature list uses the first highest
                // evaluated creature. A mixed list uses the last highest printed mana value.
                let creatures = legal.iter().all(|(_, c, _, _)| c.has_type("Creature"));
                let best = legal.into_iter().max_by_key(|(i, c, _, _)| {
                    if creatures {
                        (crate::state_evaluator::deploy_value(c), usize::MAX - i)
                    } else {
                        (i64::from(c.printed_mana_value()), *i)
                    }
                });
                let Some((i, _, cost, next)) = best else {
                    break;
                };
                exiled.remove(i);
                self.commit_game_copy(next);
                remaining -= cost;
            }
            Ok(())
        };
        self.stack.release_triggers(self.active);
        result
    }

    fn cast_graveyard_copy(
        &mut self,
        seat: Seat,
        exile_id: u64,
        remaining: u32,
        chosen: Option<Cast>,
    ) -> Result<u32, &'static str> {
        let original = self
            .player(seat)
            .exile
            .iter()
            .find(|c| c.exile_id == Some(exile_id))
            .ok_or("missing exiled original")?;
        let copy = original.copy_characteristics();
        let copy_id = self.add_castable_copy_to_exile(seat, copy);
        let source = CastFrom::EffectExile(ExileCast {
            id: copy_id,
            owner: None,
            permission: ExilePermission::Free,
        });
        let card = source.card(self.player(seat)).unwrap();
        let face = chosen.map(|c| c.face).unwrap_or_else(|| {
            if card.room.is_some() {
                let doors = self.ranked_doors(seat, card);
                Face::Door(
                    *doors
                        .iter()
                        .find(|&&d| {
                            card.room.as_ref().unwrap().faces[d as usize].mana_value <= remaining
                        })
                        .unwrap_or(&doors[0]),
                )
            } else if card.printed_mana_value() > remaining && card.secondary_spell().is_some() {
                if card.adventure_spell().is_some() {
                    Face::Adventure
                } else {
                    Face::Omen
                }
            } else {
                Face::Main
            }
        });
        if matches!(face, Face::Adventure | Face::Omen) {
            self.select_secondary_for_cast(seat, source, face == Face::Adventure)?;
        }
        let card = source.card(self.player(seat)).unwrap();
        if chosen.is_none()
            && card.cost.x_symbols > 0
            && (card.has_type("Instant") || card.has_type("Sorcery"))
        {
            return Err("AI declines a free X spell with X set to zero");
        }
        let (door, value) = match face {
            Face::Door(d) => (
                Some(d),
                card.room.as_ref().ok_or("not a Room")?.faces[d as usize].mana_value,
            ),
            _ if card.room.is_some() => return Err("choose a Room door"),
            _ => (None, card.printed_mana_value()),
        };
        if value > remaining {
            return Err("total mana value exceeds the remaining budget");
        }
        let target = chosen
            .map(|c| c.target)
            .or_else(|| self.exile_target(seat, card))
            .ok_or("no legal spell target")?;
        self.check_exile_target(seat, card, target)?;
        let costs = CastCosts {
            room_door: door,
            modes: chosen.and_then(|c| c.modes),
            permanent_targets: chosen.map_or(&[][..], |c| c.permanent_targets),
            division: chosen.and_then(|c| c.division),
            kicks: chosen.map_or(0, |c| c.kicks),
            second_kick: chosen.is_some_and(|c| c.second_kick),
            additional_choice: chosen.and_then(|c| c.additional_choice),
            behold: chosen.and_then(|c| c.behold),
            ..Default::default()
        };
        self.commit_cast(seat, source, target, costs, |_, _| {})?;
        Ok(value)
    }
}
