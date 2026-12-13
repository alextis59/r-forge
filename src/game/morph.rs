//! Face-down spells and permanents present only their face-down characteristics to the rules.
use super::{
    Card, CastCosts, CastFrom, Game, GameLogEntry, ManaCost, Outcome, Permanent, Phase, Seat,
    Target,
};
use std::sync::Arc;

/// Changes of face performed by a resolving spell or ability.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FaceEffect {
    DownWithMorph,
    DownAsCyberman,
    UpOpposing,
}

impl FaceEffect {
    pub(super) fn permits(self, caster: Seat, controller: Seat, card: &Card) -> bool {
        match self {
            Self::DownWithMorph => card.morph.is_some(),
            Self::DownAsCyberman => true,
            Self::UpOpposing => controller != caster && card.face_down,
        }
    }
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TurnUpCost {
    Mana(ManaCost),
    RevealColor(u8),
    Discard(Option<&'static str>),
    PayLife(u16),
    Return { count: usize, kind: &'static str },
    Sacrifice { count: usize, kind: &'static str },
}

/// Choices made by the controller when paying the printed turn-up cost.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Payment {
    Mana(u16),
    Manifest,
    Reveal(usize),
    Discard(usize),
    Life,
    Permanents(Vec<u64>),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TurnUpEffect<'a> {
    LoseTargetLife(u16),
    Draw(u16),
    GainLife(u16),
    ShrinkAllByX,
    DivideCreatureDamage(u16),
    Tokens(super::TokenEffect<'a>),
    SkipOpponentsUntap,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Morph {
    pub cost: TurnUpCost,
    pub megamorph: bool,
}

/// The printed face is private to the controller while the spell or permanent is face down.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct HiddenFace<'a> {
    printed: Option<Arc<Card<'a>>>,
    manifested: bool,
}

impl std::fmt::Debug for HiddenFace<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(if self.printed.is_some() {
            "FaceDown"
        } else {
            "None"
        })
    }
}

impl<'a> Card<'a> {
    pub fn is_manifested(&self) -> bool {
        self.face_down && self.hidden_face.manifested
    }
    pub(super) fn morph_characteristics(&self) -> Self {
        Self {
            game_id: self.game_id,
            is_token: self.is_token,
            owner: self.owner,
            commander: self.commander,
            face_down: true,
            no_mana_cost: true,
            types: "Creature",
            permanent: Permanent::Creature {
                power: 2,
                toughness: 2,
                lifelink: false,
                deathtouch: false,
            },
            ..Card::plain("")
        }
    }
    /// Set up a face-down object, preserving its physical identity across simulations and zone moves.
    pub fn face_down_morph(self) -> Result<Self, &'static str> {
        if self.morph.is_none() {
            return Err("card has no morph ability");
        }
        Ok(self.turn_face_down(false))
    }
    fn turn_face_down(mut self, manifested: bool) -> Self {
        let mut mask = self.morph_characteristics();
        self.transfer_physical_modifications(&mut mask);
        self.clear_stickers();
        mask.zone_changes = self.zone_changes;
        mask.hidden_face = HiddenFace {
            printed: Some(Arc::new(self)),
            manifested,
        };
        mask
    }
    pub(super) fn morph_face_for(&self, viewer: Seat, controller: Seat) -> Option<&Self> {
        if viewer == controller {
            self.hidden_face.printed.as_deref()
        } else {
            None
        }
    }
    pub(super) fn take_printed_face(&mut self) -> Option<Self> {
        let mut printed = Arc::unwrap_or_clone(self.hidden_face.printed.take()?);
        printed.zone_changes = self.zone_changes;
        printed.game_id = self.game_id;
        printed.owner = self.owner;
        printed.commander = self.commander;
        printed.exiled_by = self.exiled_by;
        printed.exiled_by_visit = self.exiled_by_visit;
        self.transfer_physical_modifications(&mut printed);
        Some(printed)
    }
    pub(super) fn replace_face_up_characteristics(&mut self, copy: Self) {
        if self.face_down {
            self.hidden_face.printed = Some(Arc::new(copy));
        } else {
            *self = copy;
        }
    }
    pub(super) fn sync_hidden_identity(&mut self) {
        if let Some(face) = &mut self.hidden_face.printed {
            let printed = Arc::make_mut(face);
            printed.game_id = self.game_id;
            printed.owner = self.owner;
        }
    }
    pub(super) fn clear_hidden_on_copy(&mut self) {
        self.hidden_face = HiddenFace::default();
        self.face_down = false;
    }
    pub(super) fn copy_characteristics(&self) -> Self {
        let mut card = self.clone();
        card.set_lattice_color(false);
        card.beheld_card = None;
        card.delve_cards = None;
        card.chosen_mana_colors = 0;
        if matches!(card.meld.as_deref(), Some(super::meld::Face::Combined(_))) {
            card.meld = None;
        }
        card.perpetual = Default::default();
        card.clear_hidden_on_copy();
        card.clear_stickers();
        card
    }
}

impl<'a> Game<'a> {
    pub fn morph_face(
        &self,
        viewer: Seat,
        source: super::depths::PermanentRef,
    ) -> Option<&Card<'a>> {
        let body = self
            .player(source.controller)
            .battlefield
            .iter()
            .find(|b| b.id == source.id)?;
        if self.outcome != Outcome::InProgress {
            body.card.hidden_face.printed.as_deref()
        } else {
            body.card.morph_face_for(viewer, source.controller)
        }
    }
    pub fn morph_spell_face(&self, viewer: Seat, spell_id: u64) -> Option<&Card<'a>> {
        let spell = self.spell(spell_id)?;
        if self.outcome != Outcome::InProgress {
            spell.card.hidden_face.printed.as_deref()
        } else {
            spell.card.morph_face_for(viewer, spell.caster)
        }
    }
    pub fn cast_morph(&mut self, seat: Seat, source: CastFrom) -> Result<(), &'static str> {
        self.commit_cast(
            seat,
            source,
            Target::None,
            CastCosts {
                face_down: true,
                ..Default::default()
            },
            |_, _| {},
        )
    }
    pub(crate) fn morph_source(&self, seat: Seat, source: CastFrom) -> Option<&Card<'a>> {
        let player = self.player(seat);
        // Mystic Forge checks the colorless creature spell being proposed from the library.
        let card = match source {
            CastFrom::LibraryTop
                if player.can_play_cards_from_top()
                    || player.battlefield.iter().any(|b| b.card.library_top.cast) =>
            {
                player.library.last()
            }
            CastFrom::Command(_)
            | CastFrom::Hand(_)
            | CastFrom::Graveyard(_)
            | CastFrom::GrantedExile { .. }
            | CastFrom::OtherGraveyard {
                cost: super::GraveyardCost::Printed,
                ..
            } => source.card_in(self, seat),
            _ => None,
        }?;
        card.morph.is_some().then_some(card)
    }
    pub(crate) fn first_castable_morph(&self, seat: Seat) -> Option<CastFrom> {
        self.alternative_cast_sources(seat)
            .find(|&source| self.can_cast_morph(seat, source))
    }
    pub fn can_cast_morph(&self, seat: Seat, source: CastFrom) -> bool {
        self.morph_source(seat, source).is_some()
            && self
                .payment_for_cast(
                    seat,
                    source,
                    Target::None,
                    CastCosts {
                        face_down: true,
                        ..Default::default()
                    },
                )
                .is_ok()
    }
    pub fn turn_up_rule(&self, seat: Seat, id: u64) -> Option<Morph> {
        self.player(seat)
            .battlefield
            .iter()
            .find(|b| b.id == id)?
            .card
            .morph_face_for(seat, seat)?
            .morph
            .as_deref()
            .copied()
    }
    pub fn unmanifest_cost(&self, seat: Seat, id: u64) -> Option<ManaCost> {
        let host = self.player(seat).battlefield.iter().find(|b| b.id == id)?;
        let mask = host.copyable_card();
        let face = mask.morph_face_for(seat, seat)?;
        (mask.hidden_face.manifested && face.has_type("Creature") && !face.no_mana_cost)
            .then_some(face.cost)
    }

    pub(super) fn manifest_top(&mut self, seat: Seat, amount: u16, counters: u16) {
        // A manifest would enter as a face-down nonland creature regardless of its printed type.
        if self.graveyard_and_library_entries().prevents_manifest() {
            return;
        }
        let mut remembered = Vec::new();
        let amount = usize::from(amount).min(self.player(seat).library.len());
        for _ in 0..amount {
            let index = self.player(seat).library.len() - 1;
            let (card, _) = self.take_peeked_library_card(seat, index);
            let id = self.player(seat).next_permanent;
            self.enter_permanents(
                seat,
                card.turn_face_down(true),
                false,
                1,
                super::counters::EntryOrigin::Library,
            );
            if counters != 0 {
                remembered.push(id);
            }
        }
        for id in remembered {
            self.put_plus_counters(seat, seat, id, counters);
        }
    }
    pub fn waits_to_turn_face_up(&self, seat: Seat, id: u64) -> bool {
        self.active == seat
            && (self.turn_up_rule(seat, id).is_some() || self.unmanifest_cost(seat, id).is_some())
            && (matches!(self.phase, Phase::Upkeep | Phase::Draw | Phase::Main1)
                || self.phase == Phase::Combat
                    && matches!(
                        self.combat_step,
                        super::CombatStep::Begin | super::CombatStep::DeclareAttackers
                    ))
            && self.player(seat).battlefield.iter().any(|b| {
                b.id == id
                    && !b.tapped
                    && (!b.summoning_sick || b.has_haste())
                    && b.power_toughness().is_some()
            })
    }

    fn turn_up_payment(&self, seat: Seat, id: u64, choice: &Payment) -> Option<super::PaymentPlan> {
        if self.outcome != Outcome::InProgress {
            return None;
        }
        let p = self.player(seat);
        let cost = self.chosen_turn_up_rule(seat, id, choice)?.cost;
        let valid = match (cost, choice) {
            (TurnUpCost::Mana(mana), Payment::Mana(_) | Payment::Manifest) => {
                let x = if let Payment::Mana(x) = choice { *x } else { 0 };
                if x > 0 && mana.x_symbols == 0 {
                    return None;
                }
                let source = p.battlefield.iter().position(|b| b.id == id)?;
                return p.pay_ability(
                    mana,
                    u32::from(x) * u32::from(mana.x_symbols),
                    super::Restrictions {
                        no_sacrifice: &[source],
                        ..Default::default()
                    },
                );
            }
            (TurnUpCost::RevealColor(mask), Payment::Reveal(index)) => {
                p.hand.get(*index).is_some_and(|c| c.colors & mask != 0)
            }
            (TurnUpCost::Discard(kind), Payment::Discard(index)) => p
                .hand
                .get(*index)
                .is_some_and(|c| kind.is_none_or(|s| c.has_type(s))),
            (TurnUpCost::PayLife(n), Payment::Life) => p.can_pay_life(i32::from(n)),
            (
                TurnUpCost::Return { count, kind } | TurnUpCost::Sacrifice { count, kind },
                Payment::Permanents(ids),
            ) => {
                ids.len() == count
                    && ids.iter().enumerate().all(|(i, other)| {
                        *other != id
                            && !ids[..i].contains(other)
                            && p.battlefield
                                .iter()
                                .any(|b| b.id == *other && b.card.has_type(kind))
                    })
            }
            _ => false,
        };
        valid.then(super::PaymentPlan::default)
    }

    /// Turning face up is a special action. Only resulting triggered abilities go on the stack.
    fn chosen_turn_up_rule(&self, seat: Seat, id: u64, choice: &Payment) -> Option<Morph> {
        if choice == &Payment::Manifest {
            Some(Morph {
                cost: TurnUpCost::Mana(self.unmanifest_cost(seat, id)?),
                megamorph: false,
            })
        } else {
            self.turn_up_rule(seat, id)
        }
    }
    pub fn unmanifest(&mut self, seat: Seat, id: u64) -> Result<(), &'static str> {
        self.turn_face_up_paying(seat, id, &Payment::Manifest)
    }
    pub fn turn_face_up(
        &mut self,
        seat: Seat,
        id: u64,
        reveal: Option<usize>,
    ) -> Result<(), &'static str> {
        if reveal.is_none() && self.turn_up_rule(seat, id).is_none() {
            return self.unmanifest(seat, id);
        }
        self.turn_face_up_paying(seat, id, &reveal.map_or(Payment::Mana(0), Payment::Reveal))
    }

    pub fn turn_face_up_paying(
        &mut self,
        seat: Seat,
        id: u64,
        choice: &Payment,
    ) -> Result<(), &'static str> {
        let target = self.default_turn_up_target(seat, id);
        self.turn_face_up_targeting(seat, id, choice, target)
    }

    fn default_turn_up_target(&self, seat: Seat, id: u64) -> Option<Seat> {
        let c = self.morph_face(
            seat,
            super::depths::PermanentRef {
                controller: seat,
                id,
            },
        )?;
        if !matches!(
            c.turned_up.as_deref(),
            Some(TurnUpEffect::LoseTargetLife(_))
        ) {
            return None;
        }
        [seat.opponent(), seat]
            .into_iter()
            .find(|&s| !self.player(s).protected_until_next_turn)
    }

    pub fn turn_face_up_targeting(
        &mut self,
        seat: Seat,
        id: u64,
        choice: &Payment,
        target: Option<Seat>,
    ) -> Result<(), &'static str> {
        let damage = self.default_turn_up_damage(seat, id, choice);
        self.announce_turn_up(seat, id, choice, target, damage.as_slice())
    }

    fn default_turn_up_damage(
        &self,
        seat: Seat,
        id: u64,
        choice: &Payment,
    ) -> Option<(Target, u16)> {
        self.turn_up_division(seat, id).and_then(|(total, colors)| {
            [seat.opponent(), seat].into_iter().find_map(|controller| {
                self.player(controller)
                    .battlefield
                    .iter()
                    .filter(|b| self.division_target_available(seat, controller, b, colors, choice))
                    .max_by_key(|b| {
                        let (power, toughness) = b.power_toughness().unwrap();
                        if controller == seat {
                            (toughness > total, u16::MAX - power)
                        } else {
                            (toughness <= total, power)
                        }
                    })
                    .map(|b| {
                        (
                            Target::Creature {
                                controller,
                                id: b.id,
                            },
                            total,
                        )
                    })
            })
        })
    }

    /// Turn a battlefield permanent face down through a rule or effect, preserving its visit.
    pub fn turn_permanent_face_down(&mut self, source: super::depths::PermanentRef) -> bool {
        if !self.set_face_down_in_play(source, false) {
            return false;
        }
        self.finish_turning_down(source.controller);
        true
    }

    fn set_face_down_in_play(
        &mut self,
        source: super::depths::PermanentRef,
        cyberman: bool,
    ) -> bool {
        let Some(body) = self
            .player_mut(source.controller)
            .battlefield
            .iter_mut()
            .find(|b| b.id == source.id)
        else {
            return false;
        };
        if body.card.face_down || body.physical_card().is_transforming_card() {
            return false;
        }
        body.undo_land_type();
        let mask = |c: &mut Card<'a>| {
            let original = std::mem::replace(c, Card::plain(""));
            *c = original.turn_face_down(false);
            if cyberman {
                c.types = "Artifact Creature Cyberman";
            }
        };
        mask(&mut body.card);
        if let Some(original) = &mut body.before_temporary_copy {
            mask(original);
        }
        body.summoning_sick = body.entered_since_untap;
        true
    }

    fn finish_turning_down(&mut self, controller: Seat) {
        self.refresh_land_types();
        self.refresh_reflected_mana();
        self.player_mut(controller).refresh_granted_haste();
        self.check_losses();
    }

    pub(super) fn turn_down_other_nontoken_creatures(&mut self) {
        for controller in [self.active, self.active.opponent()] {
            let bodies: Vec<_> = self
                .player(controller)
                .battlefield
                .iter()
                .filter(|b| b.card.has_type("Creature") && !b.card.is_token && !b.card.face_down)
                .map(|b| super::depths::PermanentRef {
                    controller,
                    id: b.id,
                })
                .collect();
            for source in bodies {
                self.set_face_down_in_play(source, false);
            }
            self.player_mut(controller).refresh_granted_haste();
        }
    }

    /// A spell turning a permanent face up does not pay its morph or manifest cost.
    pub fn turn_permanent_face_up(&mut self, source: super::depths::PermanentRef) -> bool {
        if !self.turn_up_in_effect(source) {
            return false;
        }
        self.finish_turn_up();
        true
    }
    pub(super) fn turn_up_in_effect(&mut self, source: super::depths::PermanentRef) -> bool {
        let Some(body) = self.permanent_by_ref(source) else {
            return false;
        };
        if !body.card.face_down {
            return false;
        }
        let physical = body.physical_card();
        let printed = physical.hidden_face.printed.as_deref().unwrap_or(physical);
        if printed.has_type("Instant") || printed.has_type("Sorcery") {
            self.log_reveal(GameLogEntry::Revealed {
                player: printed.owner.unwrap_or(source.controller),
                name: printed.name.to_string(),
            });
            return false;
        }
        let target = self.default_turn_up_target(source.controller, source.id);
        let damage = self.default_turn_up_damage(source.controller, source.id, &Payment::Mana(0));
        self.apply_turn_up(
            source.controller,
            source.id,
            target,
            0,
            damage.as_slice(),
            false,
        );
        true
    }

    pub(super) fn resolve_face_effect(&mut self, effect: FaceEffect, target: Target) {
        let Target::Creature { controller, id } = target else {
            return;
        };
        let source = super::depths::PermanentRef { controller, id };
        match effect {
            FaceEffect::UpOpposing => {
                self.turn_up_in_effect(source);
            }
            FaceEffect::DownAsCyberman | FaceEffect::DownWithMorph => {
                if self.set_face_down_in_play(source, effect == FaceEffect::DownAsCyberman) {
                    self.finish_turning_down(controller);
                }
            }
        }
    }

    /// Announce the allocation on the turn-up trigger. Surviving targets keep their shares.
    pub fn turn_face_up_dividing_damage(
        &mut self,
        seat: Seat,
        id: u64,
        choice: &Payment,
        shares: &[(Target, u16)],
    ) -> Result<(), &'static str> {
        if self.turn_up_division(seat, id).is_none() {
            return Err("no divided damage turn-up trigger");
        }
        self.announce_turn_up(seat, id, choice, None, shares)
    }

    fn turn_up_division(&self, seat: Seat, id: u64) -> Option<(u16, u8)> {
        let face = self.morph_face(
            seat,
            super::depths::PermanentRef {
                controller: seat,
                id,
            },
        )?;
        match face.turned_up.as_deref()? {
            TurnUpEffect::DivideCreatureDamage(n) => Some((*n, face.colors)),
            _ => None,
        }
    }

    fn division_target_available(
        &self,
        seat: Seat,
        controller: Seat,
        body: &super::InPlay,
        colors: u8,
        payment: &Payment,
    ) -> bool {
        let leaves_as_cost = controller == seat
            && matches!(payment,Payment::Permanents(ids) if ids.contains(&body.id));
        !leaves_as_cost && body.targetable_from(seat, controller, colors)
    }

    fn announce_turn_up(
        &mut self,
        seat: Seat,
        id: u64,
        choice: &Payment,
        target: Option<Seat>,
        shares: &[(Target, u16)],
    ) -> Result<(), &'static str> {
        if let Some((total, colors)) = self.turn_up_division(seat, id) {
            let available = |controller, body: &super::InPlay| {
                self.division_target_available(seat, controller, body, colors, choice)
            };
            let valid = if shares.is_empty() {
                ![seat, seat.opponent()].into_iter().any(|controller| {
                    self.player(controller)
                        .battlefield
                        .iter()
                        .any(|b| available(controller, b))
                })
            } else {
                self.damage_shares_legal(seat, colors, total, shares)
                    && shares.iter().all(|(target, _)| {
                        let Target::Creature { controller, id } = *target else {
                            return false;
                        };
                        self.player(controller)
                            .battlefield
                            .iter()
                            .any(|b| b.id == id && available(controller, b))
                    })
            };
            if !valid {
                return Err("invalid divided damage allocation");
            }
        }
        if self.default_turn_up_target(seat, id).is_some() != target.is_some()
            || target.is_some_and(|s| self.player(s).protected_until_next_turn)
        {
            return Err("invalid face-up trigger target");
        }
        let mana = self
            .turn_up_payment(seat, id, choice)
            .ok_or("cannot turn this permanent face up")?;
        let rule = self
            .chosen_turn_up_rule(seat, id, choice)
            .expect("validated turn-up action");
        let cost = rule.cost;
        let mut x = 0;
        match *choice {
            Payment::Manifest => self.spend_mana_sources(seat, mana),
            Payment::Mana(value) => {
                x = value;
                self.spend_mana_sources(seat, mana);
            }
            Payment::Reveal(index) => {
                let turn = self.turn;
                let c = &mut self.player_mut(seat).hand[index];
                c.seen_in_hand_by = Some((seat.opponent(), turn));
                let name = c.name.to_owned();
                self.log_reveal(GameLogEntry::Revealed { player: seat, name });
            }
            Payment::Discard(index) => {
                let c = self.player_mut(seat).hand.remove(index);
                self.discard_one(seat, c);
            }
            Payment::Life => {
                let TurnUpCost::PayLife(n) = cost else {
                    unreachable!()
                };
                self.change_life(seat, -i32::from(n));
            }
            Payment::Permanents(ref ids) => {
                let to = if matches!(cost, TurnUpCost::Return { .. }) {
                    super::Destination::Hand
                } else {
                    super::Destination::Graveyard
                };
                let moved: Vec<_> = self
                    .player_mut(seat)
                    .battlefield
                    .extract_if(.., |b| ids.contains(&b.id))
                    .map(|body| (seat, body))
                    .collect();
                self.leave_together(moved, to);
            }
        }
        self.apply_turn_up(seat, id, target, x, shares, rule.megamorph);
        self.finish_turn_up();
        Ok(())
    }

    /// Replay an already selected ability on a private board, as Forge's GameSimulator does.
    /// Its CostReveal AI decision may return an empty selection. Normal action discovery
    /// and payment still require an eligible card before offering the action.
    pub fn simulate_announced_turn_up(&self, seat: Seat, id: u64) -> Result<Self, &'static str> {
        if self.turn_up_rule(seat, id).is_none() && self.unmanifest_cost(seat, id).is_some() {
            return self.simulate_play(true, |g| g.unmanifest(seat, id));
        }
        let rule = self
            .turn_up_rule(seat, id)
            .ok_or("no turn-face-up ability")?;
        self.simulate_play(true, |g| {
            if let TurnUpCost::RevealColor(mask) = rule.cost {
                if let Some(i) = g
                    .player(seat)
                    .hand
                    .iter()
                    .position(|c| c.colors & mask != 0)
                {
                    return g.turn_face_up(seat, id, Some(i));
                }
                if g.outcome != Outcome::InProgress {
                    return Err("game over");
                }
                let target = g.default_turn_up_target(seat, id);
                g.apply_turn_up(seat, id, target, 0, &[], rule.megamorph);
                g.finish_turn_up();
                Ok(())
            } else {
                let choice = g
                    .turn_up_choices(seat, id)
                    .into_iter()
                    .next()
                    .ok_or("cannot pay morph cost")?;
                g.turn_face_up_paying(seat, id, &choice)
            }
        })
    }

    fn apply_turn_up(
        &mut self,
        seat: Seat,
        id: u64,
        target: Option<Seat>,
        x: u16,
        shares: &[(Target, u16)],
        megamorph: bool,
    ) {
        let player = self.player_mut(seat);
        let index = player
            .battlefield
            .iter()
            .position(|b| b.id == id)
            .expect("paid morph source");
        let body = &mut player.battlefield[index];
        body.undo_land_type();
        let printed = body
            .card
            .take_printed_face()
            .expect("face down before payment");
        let trigger = printed.turned_up.as_deref().copied();
        let effect_source = printed.game_id.map(|card| (printed.name, card));
        if let Some(original) = &mut body.before_temporary_copy
            && let Some(face) = original.take_printed_face()
        {
            **original = face;
        }
        let edition = printed.edition;
        player.observe_permanent_abilities(&printed);
        player.battlefield[index].card = printed;
        let body = &mut player.battlefield[index];
        body.summoning_sick = body.entered_since_untap && body.card.has_type("Creature");
        if megamorph {
            self.put_plus_counters(seat, seat, id, 1);
        }
        let item = match trigger {
            Some(TurnUpEffect::LoseTargetLife(n)) => {
                target.map(|s| super::StackItem::TurnUpLifeLoss(s, n))
            }
            Some(TurnUpEffect::GainLife(n)) => {
                Some(super::StackItem::ChangeLife(seat, i32::from(n)))
            }
            Some(TurnUpEffect::Draw(n)) => Some(super::StackItem::Draw(seat, n)),
            Some(TurnUpEffect::ShrinkAllByX) => Some(super::StackItem::ShrinkAll(x)),
            Some(TurnUpEffect::Tokens(effect)) => {
                Some(super::StackItem::Tokens(seat, edition, effect, x))
            }
            Some(TurnUpEffect::SkipOpponentsUntap) => Some(super::StackItem::SkipOpponentsStep(
                seat,
                super::skipped_step::Pending {
                    step: super::skipped_step::Step::Untap,
                    count: 1,
                    source: effect_source,
                    edition,
                },
            )),
            Some(TurnUpEffect::DivideCreatureDamage(_)) if !shares.is_empty() => {
                let body = self
                    .player(seat)
                    .battlefield
                    .iter()
                    .find(|b| b.id == id)
                    .expect("turned-up source");
                Some(super::StackItem::DividedCreatureDamage(
                    super::damage::DamageSource::permanent(seat, body),
                    shares.to_vec(),
                ))
            }
            _ => None,
        };
        if let Some(t) = item {
            self.pending_triggers[seat as usize].push(t);
        }
        self.refresh_land_types();
        self.player_mut(seat).refresh_granted_haste();
    }

    fn finish_turn_up(&mut self) {
        self.check_losses();
        self.stack_pending_triggers();
    }

    fn turn_up_choices(&self, seat: Seat, id: u64) -> Vec<Payment> {
        let manifest = self
            .turn_up_payment(seat, id, &Payment::Manifest)
            .is_some()
            .then_some(Payment::Manifest);
        let Some(rule) = self.turn_up_rule(seat, id) else {
            return manifest.into_iter().collect();
        };
        let p = self.player(seat);
        let choices = match rule.cost {
            TurnUpCost::Mana(mana) => {
                let max = if mana.x_symbols == 0 {
                    0
                } else {
                    p.max_payable_x(|x| self.turn_up_payment(seat, id, &Payment::Mana(x)).is_some())
                };
                (0..=max).map(Payment::Mana).collect()
            }
            TurnUpCost::PayLife(_) => vec![Payment::Life],
            TurnUpCost::RevealColor(_) => (0..p.hand.len()).map(Payment::Reveal).collect(),
            TurnUpCost::Discard(_) => (0..p.hand.len()).map(Payment::Discard).collect(),
            TurnUpCost::Return { count, kind } | TurnUpCost::Sacrifice { count, kind } => {
                let ids: Vec<_> = p
                    .battlefield
                    .iter()
                    .filter(|b| b.id != id && b.card.has_type(kind))
                    .map(|b| b.id)
                    .collect();
                let mut choices = Vec::new();
                // The pinned scripts require one or two distinct permanents of the same type.
                for (i, &a) in ids.iter().enumerate() {
                    if count == 1 {
                        choices.push(Payment::Permanents(vec![a]));
                    } else if count == 2 {
                        choices.extend(
                            ids[i + 1..]
                                .iter()
                                .map(|&b| Payment::Permanents(vec![a, b])),
                        );
                    }
                }
                choices
            }
        };
        choices
            .into_iter()
            .filter(|choice| self.turn_up_payment(seat, id, choice).is_some())
            .chain(manifest)
            .collect()
    }

    pub(crate) fn preferred_turn_up(&self, seat: Seat) -> Option<(u64, Payment)> {
        let mut result = None;
        let mut best = None;
        for (source, choice) in self
            .turn_up_plays(seat)
            .filter(|(id, _)| !self.waits_to_turn_face_up(seat, *id))
        {
            let baseline = best
                .get_or_insert_with(|| crate::state_evaluator::game_position(self, seat).strategic);
            if let Ok(after) =
                self.simulate_play(true, |g| g.turn_face_up_paying(seat, source, &choice))
            {
                let value = crate::state_evaluator::game_position(&after, seat).strategic;
                if value > *baseline {
                    *baseline = value;
                    result = Some((source, choice));
                }
            }
        }
        result
    }

    pub(crate) fn turn_up_plays(&self, seat: Seat) -> impl Iterator<Item = (u64, Payment)> + '_ {
        self.player(seat)
            .battlefield
            .iter()
            .filter(|b| b.card.face_down)
            .flat_map(move |b| {
                self.turn_up_choices(seat, b.id)
                    .into_iter()
                    .map(move |pay| (b.id, pay))
            })
    }
}
