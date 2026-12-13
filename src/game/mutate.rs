//! CR 702.140 and 727. A mutation preserves the existing battlefield object.
//! Its physical components move separately when that object leaves play.
use super::{
    Card, CastCosts, CastFrom, Game, InPlay, Keywords, Permanent, ResolutionChoice, Seat,
    SpellMana, StackItem, Target, board_ability::Filter, card_identity::CardId,
    depths::PermanentRef,
};
use crate::duel::PriorityPlay;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Trigger<'a> {
    Destroy(Filter<'a>),
    Draw(u16),
    GainLife(u16),
    PutCounters(u16),
    SacrificeCreature,
    Tokens(super::TokenEffect<'a>),
    FetchBasicTapped,
    DrainForMutations,
}

impl Keywords {
    fn add_component(&mut self, other: Self) {
        macro_rules! union { ($($field:ident),+) => { $(self.$field |= other.$field;)+ }; }
        union!(
            compleated,
            phasing,
            ascend,
            storied,
            protection_colors,
            protection_from_colored_spells,
            protection_qualities,
            landwalk,
            storm,
            bargain,
            unblockable,
            infect,
            wither,
            lifelink,
            deathtouch,
            persist,
            undying,
            flying,
            shadow,
            fear,
            intimidate,
            horsemanship,
            skulk,
            shroud,
            hexproof,
            flash,
            reach,
            trample,
            vigilance,
            haste,
            menace,
            first_strike,
            double_strike,
            indestructible,
            defender,
            cant_block,
            blocks_only_flying,
            lure
        );
        macro_rules! sum { ($($field:ident),+) => { $(self.$field = self.$field.saturating_add(other.$field);)+ }; }
        sum!(
            flanking,
            exalted,
            prowess,
            training,
            riot,
            toxic,
            bloodthirst,
            bloodthirst_x
        );
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Components<'a> {
    pub cards: Vec<Card<'a>>,
    pub meld_partner: Option<CardId>,
    pub mutations: u16,
    sticker_keeper: Option<CardId>,
}

impl<'a> Components<'a> {
    pub(super) fn melded(primary: Card<'a>, secondary: Card<'a>, partner: CardId) -> Self {
        Self {
            cards: vec![primary, secondary],
            meld_partner: Some(partner),
            ..Default::default()
        }
    }
}

impl<'a> InPlay<'a> {
    /// Physical cards in top-to-bottom order. Empty on an unmerged permanent.
    pub fn merged_cards(&self) -> &[Card<'a>] {
        self.components
            .as_deref()
            .map_or(&[], |c| c.cards.as_slice())
    }

    pub fn mutation_count(&self) -> u16 {
        self.components.as_deref().map_or(0, |c| c.mutations)
    }

    fn merge(&mut self, mut component: Card<'a>, on_top: bool) {
        self.undo_land_type();
        let mut stickers = self.card.stickers().to_vec();
        stickers.extend_from_slice(component.stickers());
        stickers.sort_by_key(|s| s.time());
        component.clear_stickers();
        if self.components.is_none() {
            let mut original = self.physical_card().clone();
            original.clear_stickers();
            self.components = Some(Box::new(Components {
                cards: vec![original],
                ..Default::default()
            }));
        }
        self.card.clear_stickers();
        // Keep the recipient's abilities and accumulated battlefield state for either placement.
        // Only the visible top component supplies the printed characteristics.
        let inherent = |c: &Card| match c.permanent {
            Permanent::Creature {
                lifelink,
                deathtouch,
                ..
            } => (lifelink, deathtouch),
            _ => (false, false),
        };
        let (old_lifelink, old_deathtouch) = inherent(&self.card);
        let (new_lifelink, new_deathtouch) = inherent(&component);
        if on_top {
            if matches!(
                self.card.meld.as_deref(),
                Some(super::meld::Face::Combined(_))
            ) {
                self.card.meld = None;
            }
            self.card.name = component.name;
            self.card.script = component.script;
            self.card.edition = component.edition;
            self.card.collector = component.collector;
            self.card.cost = component.cost;
            self.card.no_mana_cost = component.no_mana_cost;
            self.card.types = component.types;
            self.card.battlefield_types = None;
            self.card.colors = component.colors;
            self.card.legendary = component.legendary;
            self.card.is_token = component.is_token;
            self.card.face_down = component.face_down;
            self.card.hidden_face = component.hidden_face.clone();
            self.card.defined_stats = component.defined_stats.clone();
            self.card.permanent = component.permanent;
            self.card.wall = component.wall;
        }
        self.card.commander = self.card.commander.or(component.commander);
        self.card.keywords.add_component(component.keywords);
        if let Permanent::Creature {
            lifelink,
            deathtouch,
            ..
        } = &mut self.card.permanent
        {
            *lifelink |= old_lifelink || new_lifelink;
            *deathtouch |= old_deathtouch || new_deathtouch;
        }
        self.card.mutate_cost = component.mutate_cost.clone();
        if let Some(rules) = &component.target_triggers {
            self.card.target_triggers = Some(
                self.card
                    .target_triggers
                    .iter()
                    .flat_map(|rules| rules.iter())
                    .chain(rules.iter())
                    .copied()
                    .collect(),
            );
        }
        if let Some(effects) = &component.combat_hit_effects {
            self.card.combat_hit_effects = Some(
                self.card
                    .combat_hit_effects
                    .iter()
                    .flat_map(|effects| effects.iter())
                    .chain(effects.iter())
                    .copied()
                    .collect(),
            );
        }
        if let Some(hit) = component.on_combat_player_hit {
            if self.card.on_combat_player_hit.is_none() {
                self.card.on_combat_player_hit = Some(hit);
            } else {
                self.card.additional_combat_hits = Some(
                    self.card
                        .additional_combat_hits
                        .as_deref()
                        .unwrap_or_default()
                        .iter()
                        .copied()
                        .chain([hit])
                        .collect(),
                );
            }
        }
        self.card.mutate_triggers = self
            .card
            .mutate_triggers
            .iter()
            .chain(component.mutate_triggers.iter())
            .copied()
            .collect();
        self.card.board_abilities = self
            .card
            .board_abilities
            .iter()
            .chain(component.board_abilities.iter())
            .cloned()
            .collect();
        for sticker in &stickers {
            self.card.attach_sticker(sticker);
        }
        let parts = self.components.as_deref_mut().unwrap();
        parts.mutations = parts.mutations.saturating_add(1);
        if on_top {
            parts.cards.insert(0, component);
        } else {
            parts.cards.push(component);
        }
    }

    pub(super) fn take_merged_components(&mut self) -> Vec<Card<'a>> {
        let Some(parts) = self.components.take() else {
            return Vec::new();
        };
        let mut cards = parts.cards;
        if !cards.is_empty() && !self.card.stickers().is_empty() {
            let best = parts
                .sticker_keeper
                .and_then(|id| cards.iter().position(|c| c.game_id == Some(id)))
                .or_else(|| {
                    cards
                        .iter()
                        .enumerate()
                        .max_by_key(|(i, c)| {
                            (
                                crate::state_evaluator::deploy_value(c),
                                std::cmp::Reverse(*i),
                            )
                        })
                        .map(|(i, _)| i)
                });
            if let Some(i) = best {
                for applied in self.card.stickers() {
                    cards[i].attach_sticker(applied);
                }
            }
        }
        cards
    }
}

impl<'a> Game<'a> {
    /// Forge keeps the mutating spell cards in their owner's Merged zone.
    /// The original battlefield card continues to represent the combined permanent.
    pub fn merged_zone(&self, owner: Seat) -> impl Iterator<Item = &Card<'a>> {
        self.players
            .iter()
            .flat_map(|p| p.battlefield_including_phased())
            .flat_map(|b| {
                b.merged_cards()
                    .iter()
                    .filter(move |c| c.game_id != b.card.game_id && c.game_id != b.meld_partner())
            })
            .filter(move |c| c.owner == Some(owner))
    }

    pub(crate) fn valid_spell_target(
        &self,
        caster: Seat,
        card: &Card,
        target: Target,
        mana: SpellMana,
    ) -> bool {
        self.valid_spell_target_at_x(caster, card, target, mana, card.x_paid)
    }

    pub(super) fn valid_spell_target_at_x(
        &self,
        caster: Seat,
        card: &Card,
        target: Target,
        mana: SpellMana,
        x: u16,
    ) -> bool {
        if mana == SpellMana::Mutate {
            self.mutate_target(caster, card, target).is_some()
        } else {
            self.valid_target_at_x(caster, card, target, x)
        }
    }

    pub(super) fn mutate_target(
        &self,
        caster: Seat,
        card: &Card,
        target: Target,
    ) -> Option<PermanentRef> {
        let Target::Creature { controller, id } = target else {
            return None;
        };
        let r = PermanentRef { controller, id };
        let b = self.permanent_by_ref(r)?;
        (b.card.owner.unwrap_or(controller) == card.owner.unwrap_or(caster)
            && b.power_toughness().is_some()
            && !b.card.has_type("Human")
            && !self.protected_from_spell_quality(target, card, card.x_paid)
            && b.permanent_targetable_from(caster, controller, card.colors))
        .then_some(r)
    }

    pub fn resolve_mutate(&mut self, on_top: bool) -> Result<(), &'static str> {
        if !matches!(self.stack.last(), Some(StackItem::Spell(s)) if s.mana == SpellMana::Mutate) {
            return Err("expected a mutating creature spell");
        }
        self.resolve_top_choices(ResolutionChoice::MutateOnTop(on_top), None)
    }

    pub fn choose_merged_sticker_keeper(
        &mut self,
        target: PermanentRef,
        card: CardId,
    ) -> Result<(), &'static str> {
        let body = self
            .player_mut(target.controller)
            .battlefield
            .iter_mut()
            .find(|b| b.id == target.id)
            .ok_or("missing merged permanent")?;
        let parts = body
            .components
            .as_deref_mut()
            .ok_or("missing component cards")?;
        if !parts.cards.iter().any(|c| c.game_id == Some(card)) {
            return Err("choose a component of this permanent");
        }
        parts.sticker_keeper = Some(card);
        Ok(())
    }

    pub(super) fn merge_mutating_spell(
        &mut self,
        caster: Seat,
        r: PermanentRef,
        mut spell: Card<'a>,
        copied: bool,
        choice: ResolutionChoice,
    ) {
        let seat = r.controller;
        spell.owner.get_or_insert(caster);
        if copied {
            spell.is_token = true;
        }
        spell.zone_changes += 1;
        let lands = &self.land_effects;
        let animation_stamps = self.land_animation_stamps;
        let body = self.players[seat as usize]
            .battlefield
            .iter_mut()
            .find(|b| b.id == r.id)
            .unwrap();
        body.card.owner.get_or_insert(seat);
        let on_top = match choice {
            ResolutionChoice::MutateOnTop(top) => top,
            _ => {
                let base = |c: &Card| match c.permanent {
                    Permanent::Creature {
                        power, toughness, ..
                    } => (power, toughness),
                    _ => (0, 0),
                };
                let (p, t) = base(&body.card);
                let (sp, st) = base(&spell);
                p <= sp && t <= st
            }
        };
        body.merge(spell, on_top);
        body.apply_land_types(lands, animation_stamps);
        let host = self.permanent_by_ref(r).unwrap();
        let triggers = host
            .card
            .mutate_triggers
            .iter()
            .map(|rule| match *rule {
                Trigger::Destroy(filter) => StackItem::TargetedPermanents(
                    super::targeted_permanents::Pending::destruction(seat, host, filter, true),
                ),
                Trigger::Tokens(t) => StackItem::Tokens(seat, host.card.edition, t, 0),
                Trigger::FetchBasicTapped => StackItem::FetchLand(
                    seat,
                    super::BasicLandSearch {
                        generic: 0,
                        to_hand: false,
                        filter: super::LandSearchFilter::One {
                            basic_only: true,
                            types: 0,
                        },
                        tapped: true,
                        life: 0,
                    },
                    0,
                ),
                Trigger::DrainForMutations => StackItem::MutationDrain(
                    seat,
                    super::control::Visit::of(host).expect("merged permanent has an identity"),
                    host.mutation_count(),
                ),
                Trigger::Draw(n) => StackItem::Draw(seat, n),
                Trigger::GainLife(n) => StackItem::ChangeLife(seat, i32::from(n)),
                Trigger::PutCounters(n) => StackItem::PutPlusCounters(seat, r.id, n),
                Trigger::SacrificeCreature => StackItem::SacrificeCreature(seat.opponent()),
            })
            .collect::<Vec<_>>();
        self.pending_triggers[seat as usize].extend(triggers);
    }

    pub(crate) fn mutate_plays(
        &self,
        seat: Seat,
        source: CastFrom,
        card: &Card,
    ) -> impl Iterator<Item = PriorityPlay> {
        let mut plays = Vec::new();
        if card.mutate_cost.is_some() {
            for controller in [seat, seat.opponent()] {
                for b in &self.player(controller).battlefield {
                    let target = PermanentRef {
                        controller,
                        id: b.id,
                    };
                    if self
                        .payment_for_cast(
                            seat,
                            source,
                            target.target(),
                            CastCosts {
                                mana: SpellMana::Mutate,
                                ..Default::default()
                            },
                        )
                        .is_ok()
                    {
                        plays.push(PriorityPlay::Mutate { source, target });
                    }
                }
            }
        }
        plays.into_iter()
    }

    pub(crate) fn preferred_mutate(&self, seat: Seat) -> Option<PriorityPlay> {
        self.alternative_cast_sources(seat).find_map(|source| {
            let card = source.card_in(self, seat)?;
            card.mutate_cost.as_ref()?;
            self.mutate_plays(seat, source, card)
                .filter_map(|play| {
                    let PriorityPlay::Mutate { target, .. } = play else {
                        return None;
                    };
                    let body = self.permanent_by_ref(target)?;
                    if target.controller != seat
                        || body.keywords().defender
                        || body.keywords().cant_block
                    {
                        return None;
                    }
                    Some((crate::state_evaluator::creature(body)?, play))
                })
                .max_by_key(|(score, _)| *score)
                .map(|(_, play)| play)
        })
    }
}
