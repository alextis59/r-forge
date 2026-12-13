//! Imprinted cards are linked by the source's battlefield visit and each card's exile visit.
use super::{
    Card, CastCosts, CastFrom, Destination, Effect, Game, InPlay, Phase, ResolutionChoice, Seat,
    StackItem, Target,
    card_identity::CardId,
    commander::{ExileCast, ExilePermission},
    control::Visit,
    depths::PermanentRef,
    modal::ModeChoice,
    split_card::Half,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Filter {
    Nonland,
    NonartifactNonland,
    InstantUpTo(u32),
}

impl Filter {
    fn accepts(self, card: &Card) -> bool {
        match self {
            Self::Nonland => !card.is_land(),
            Self::NonartifactNonland => !card.is_land() && !card.has_type("Artifact"),
            Self::InstantUpTo(max) => card.has_type("Instant") && card.printed_mana_value() <= max,
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub enum Face {
    #[default]
    Main,
    Split(Half),
    Secondary,
}

#[derive(Clone, Copy, Debug)]
pub struct Cast<'c> {
    pub original: CardId,
    pub target: Target,
    pub kicks: u16,
    pub second_kick: bool,
    pub face: Face,
    pub modes: Option<&'c [ModeChoice]>,
    pub permanent_targets: &'c [PermanentRef],
    pub division: Option<&'c [(Target, u16)]>,
    pub additional_choice: Option<usize>,
    pub behold: Option<CardId>,
}

impl Cast<'_> {
    pub fn new(original: CardId, target: Target) -> Self {
        Self {
            original,
            target,
            kicks: 0,
            second_kick: false,
            face: Face::Main,
            modes: None,
            permanent_targets: &[],
            division: None,
            additional_choice: None,
            behold: None,
        }
    }
}

fn prevents_casting(card: &Card) -> bool {
    card.spell
        .iter()
        .any(|e| matches!(e, Effect::PreventCasting { .. }))
}

impl<'a> Game<'a> {
    /// Activate reflected imprint mana with no choice if the imprinted cards have no colors.
    pub fn activate_imprinted_mana(
        &mut self,
        source: PermanentRef,
        color: Option<crate::mana::Color>,
    ) -> Result<(), &'static str> {
        let player = self.player(source.controller);
        let host = self
            .permanent_by_ref(source)
            .ok_or("missing imprint mana source")?;
        if self.outcome != super::Outcome::InProgress
            || host.card.dynamic_mana != Some(crate::mana::DynamicMana::ImprintedColors)
            || !host.can_pay_tap_cost()
            || !player.mana_ability_allowed(&host.card)
        {
            return Err("unavailable imprint mana ability");
        }
        if let Some(color) = color {
            return self.activate_mana(source.controller, source.id, color, None);
        }
        if host.imprinted_mana_colors != 0 {
            return Err("choose an imprinted color");
        }
        let index = player
            .battlefield
            .iter()
            .position(|body| body.id == source.id)
            .expect("imprint mana source");
        self.players[source.controller as usize].battlefield[index]
            .set_tapped(true, &mut self.events);
        self.check_state_effects();
        Ok(())
    }

    pub(super) fn imprinted_cards<'g>(
        &'g self,
        host: &'g InPlay<'a>,
    ) -> impl Iterator<Item = &'g Card<'a>> {
        self.imprinted_exile(host).map(|(_, card)| card)
    }

    pub(super) fn imprinted_exile<'g>(
        &'g self,
        host: &'g InPlay<'a>,
    ) -> impl Iterator<Item = (Seat, &'g Card<'a>)> {
        host.imprinted.iter().filter_map(|&(owner, visit)| {
            self.player(owner)
                .exile
                .iter()
                .find(|c| c.exile_id == Some(visit))
                .map(|card| (owner, card))
        })
    }

    pub(super) fn imprint_source(&self, visit: Visit) -> Option<&InPlay<'a>> {
        visit.last_known(self).or_else(|| {
            self.players
                .iter()
                .flat_map(|p| p.phased.iter().map(|p| &p.body))
                .find(|b| Visit::of(b) == Some(visit))
        })
    }

    pub(super) fn imprint_choice(&mut self, controller: Seat, filter: Filter) -> Option<usize> {
        let hand = &self.player(controller).hand;
        if matches!(filter, Filter::InstantUpTo(_))
            && let Some(i) = hand
                .iter()
                .position(|c| filter.accepts(c) && prevents_casting(c))
        {
            return Some(i);
        }
        let mut choices: Vec<_> = (0..hand.len())
            .filter(|&i| filter.accepts(&hand[i]))
            .filter(|&i| {
                filter != Filter::NonartifactNonland || hand[i].colors & crate::mana::COLORS != 0
            })
            .collect();
        self.rng.shuffle(&mut choices);
        super::heist::choose_nonland_to_exile(&self.player(controller).hand, &choices)
    }

    pub fn resolve_imprint_from_hand(&mut self, choice: Option<usize>) -> Result<(), &'static str> {
        let Some(&StackItem::ImprintFromHand(controller, source, filter)) = self.stack.last()
        else {
            return Err("expected a hand imprint trigger");
        };
        if choice.is_some_and(|i| {
            self.player(controller)
                .hand
                .get(i)
                .is_none_or(|c| !filter.accepts(c))
        }) {
            return Err("expected an eligible card in the controller's hand");
        }
        self.stack.pop();
        self.imprint_from_hand(controller, source, choice);
        self.check_state_effects();
        Ok(())
    }

    pub(super) fn imprint_from_hand(
        &mut self,
        controller: Seat,
        source: Visit,
        choice: Option<usize>,
    ) {
        let Some(index) = choice else { return };
        let card = self.player_mut(controller).hand.remove(index);
        let owner = card.owner.unwrap_or(controller);
        let exile_id = self.player(owner).next_exile;
        self.move_card(owner, card, Destination::Exile);
        self.remember_imprint(source, owner, exile_id);
    }

    pub(super) fn remember_imprint(&mut self, source: Visit, owner: Seat, exile_id: u64) {
        for p in &mut self.players {
            if let Some(host) = p
                .battlefield
                .iter_mut()
                .chain(p.phased.iter_mut().map(|p| &mut p.body))
                .find(|b| Visit::of(b) == Some(source))
            {
                host.imprinted.push((owner, exile_id));
                self.seen_imprinted_mana |= host.copyable_card().dynamic_mana
                    == Some(crate::mana::DynamicMana::ImprintedColors);
                break;
            }
        }
    }

    pub(super) fn refresh_imprinted_mana(&mut self) {
        if !self.seen_imprinted_mana {
            return;
        }
        for &seat in self.seats() {
            let (player, others) = self.player_and_others(seat);
            for body in player
                .battlefield
                .iter_mut()
                .chain(player.phased.iter_mut().map(|phased| &mut phased.body))
            {
                if body.card.dynamic_mana != Some(crate::mana::DynamicMana::ImprintedColors) {
                    continue;
                }
                body.imprinted_mana_colors =
                    body.imprinted.iter().fold(0, |mask, &(owner, visit)| {
                        let exile = if owner == seat {
                            &player.exile
                        } else {
                            &others[owner as usize].expect("seated owner").exile
                        };
                        mask | exile
                            .iter()
                            .find(|card| card.exile_id == Some(visit))
                            .map_or(0, |card| card.colors)
                    }) & crate::mana::COLORS;
            }
        }
    }

    /// Cast the selected imprinted copies in order as the activation resolves.
    pub fn resolve_imprinted_copies(&mut self, casts: &[Cast<'_>]) -> Result<(), &'static str> {
        if !matches!(self.stack.last(), Some(StackItem::BoardAbility(p)) if p.copies_imprinted()) {
            return Err("expected an activation that copies imprinted cards");
        }
        let mut trial = self.clone();
        trial.resolve_top_choices(ResolutionChoice::ImprintedCasts(casts), None)?;
        self.commit_game_copy(trial);
        Ok(())
    }

    pub(super) fn copy_imprinted(
        &mut self,
        caster: Seat,
        visit: Option<Visit>,
        selection: ResolutionChoice,
    ) -> Result<(), &'static str> {
        let printed: Vec<_> = visit
            .and_then(|v| self.imprint_source(v))
            .into_iter()
            .flat_map(|host| self.imprinted_cards(host))
            .filter_map(|c| Some((c.game_id?, c.copy_characteristics())))
            .collect();
        self.stack.hold_triggers();
        let result = if let ResolutionChoice::ImprintedCasts(casts) = selection {
            let mut cards = printed;
            casts.iter().try_for_each(|choice| {
                let i = cards
                    .iter()
                    .position(|(id, _)| *id == choice.original)
                    .ok_or("choose each linked exiled card at most once")?;
                let (_, card) = cards.remove(i);
                self.cast_imprinted(caster, card, Some(*choice))
            })
        } else {
            for (_, card) in printed {
                let mut trial = self.clone();
                if trial.cast_imprinted(caster, card, None).is_ok() {
                    self.commit_game_copy(trial);
                }
            }
            Ok(())
        };
        self.stack.release_triggers(self.active);
        result
    }

    fn cast_imprinted(
        &mut self,
        caster: Seat,
        card: Card<'a>,
        choice: Option<Cast<'_>>,
    ) -> Result<(), &'static str> {
        let id = self.add_castable_copy_to_exile(caster, card);
        let source = CastFrom::EffectExile(ExileCast {
            id,
            owner: None,
            permission: ExilePermission::Free,
        });
        self.cast_linked_exile(caster, source, choice)
    }

    pub(super) fn cast_linked_exile(
        &mut self,
        caster: Seat,
        source: CastFrom,
        choice: Option<Cast<'_>>,
    ) -> Result<(), &'static str> {
        match choice.map_or(Face::Main, |c| c.face) {
            Face::Main => (),
            Face::Split(half) => self.select_split_half(caster, source, half)?,
            Face::Secondary => {
                let adventure = source
                    .card_in(self, caster)
                    .unwrap()
                    .adventure_spell()
                    .is_some();
                self.select_secondary_for_cast(caster, source, adventure)?;
            }
        }
        let card = source
            .card_in(self, caster)
            .ok_or("linked card has left exile")?;
        let target = choice
            .map(|c| c.target)
            .or_else(|| self.imprinted_cast_target(caster, card))
            .ok_or("no legal target for the copied card")?;
        self.check_exile_target(caster, card, target)?;
        let costs = if let Some(c) = choice {
            CastCosts {
                kicks: c.kicks,
                second_kick: c.second_kick,
                modes: c.modes,
                permanent_targets: c.permanent_targets,
                division: c.division,
                additional_choice: c.additional_choice,
                behold: c.behold,
                ..Default::default()
            }
        } else {
            let kick = card.spell.contains(&Effect::PreventAttacksIfKicked)
                && self
                    .player(self.active)
                    .battlefield
                    .iter()
                    .any(|b| b.card.has_type("Creature") && !b.attack_forbidden());
            CastCosts {
                kicks: if kick {
                    self.payable_kicks(caster, source, target, 0)
                } else {
                    0
                },
                ..Default::default()
            }
        };
        self.commit_cast(caster, source, target, costs, |_, _| {})
    }

    fn imprinted_cast_target(&self, caster: Seat, card: &Card) -> Option<Target> {
        if card
            .spell
            .contains(&Effect::PreventCasting { targeted: true })
        {
            return self
                .opponents(caster)
                .map(Target::Player)
                .find(|&target| self.valid_target(caster, card, target));
        }
        if !self.valid_target(caster, card, Target::None) {
            for spell in self.stack.iter().rev().filter_map(|item| match item {
                StackItem::Spell(spell) => Some(spell),
                _ => None,
            }) {
                let target = Target::Spell(spell.id);
                if !self.allied(caster, spell.caster) && self.valid_target(caster, card, target) {
                    return Some(target);
                }
            }
        }
        self.exile_target(caster, card)
    }

    pub(super) fn wants_imprinted_copy(&self, caster: Seat, host: &InPlay<'a>) -> bool {
        self.imprinted_cards(host).any(|card| {
            if !self.permits_spell(
                caster,
                card,
                super::cast_restriction::CastZone::ResolvingExile,
            ) {
                return false;
            }
            if prevents_casting(card) {
                return self.phase == Phase::Upkeep
                    && self.stack.is_empty()
                    && !self.allied(caster, self.active)
                    && (!card
                        .spell
                        .contains(&Effect::PreventCasting { targeted: true })
                        || self.valid_target(caster, card, self.active.into()))
                    && !self.players.iter().any(|p| {
                        p.has_effect(super::player_effect::PlayerEffect::CannotCast(self.active))
                    });
            }
            // Save a counter until there is an opposing spell. Use other free casts
            // at the last end step before untapping.
            if let Some(StackItem::Spell(spell)) = self.stack.last()
                && !self.allied(caster, spell.caster)
                && self.valid_target(caster, card, Target::Spell(spell.id))
                && self.spell_can_be_countered(spell)
                && !self.valid_target(caster, card, Target::None)
            {
                return true;
            }
            self.end_step_before_untap(caster)
                && self.stack.is_empty()
                && card.cost.x_symbols == 0
                && !card.spell.contains(&Effect::UntapControlledNonlands)
                && self.imprinted_cast_target(caster, card).is_some()
        })
    }
}
