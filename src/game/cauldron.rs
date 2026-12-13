//! Continuous grants of activated abilities from cards in other zones and on the battlefield.
use super::{
    Card, Destination, Game, InPlay, Outcome, Seat, StackItem, Target, control::Visit,
    depths::PermanentRef,
};

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Abilities {
    pub exile: bool,
    pub grant: Option<Recipient>,
    pub convert: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Recipient {
    CounteredCreature,
    Food,
}

impl Recipient {
    fn matches(self, body: &InPlay) -> bool {
        match self {
            Self::CounteredCreature => {
                body.plus_one_counters > 0 && body.power_toughness().is_some()
            }
            Self::Food => body.card.has_type("Food"),
        }
    }
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct GraveyardCard {
    pub owner: Seat,
    pub id: u64,
}
impl GraveyardCard {
    pub(super) fn from_target(target: Target) -> Option<Self> {
        if let Target::Graveyard {
            owner,
            first,
            second: None,
        } = target
        {
            Some(Self { owner, id: first })
        } else {
            None
        }
    }
    pub(super) fn target(self) -> Target {
        Target::Graveyard {
            owner: self.owner,
            first: self.id,
            second: None,
        }
    }
}
#[derive(Clone, Copy, Debug)]
pub(super) struct Exile {
    pub source: PermanentRef,
    pub colors: u8,
    pub card: GraveyardCard,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Definition {
    Exile(Seat, u64),
    Graveyard(GraveyardCard),
    Battlefield(Visit),
}

impl<'a> Game<'a> {
    pub(crate) fn opposing_creature_lock_play(
        &self,
        seat: Seat,
    ) -> Option<crate::duel::PriorityPlay> {
        use super::{BasicLandType, CastFrom, LandTypeEffect};
        use crate::duel::PriorityPlay;
        if !self.main_with_priority_for(seat) {
            return None;
        }
        let player = self.player(seat);
        let from = player.hand.iter().enumerate().find_map(|(index, card)| {
            let from = CastFrom::Hand(index);
            (card.gains_opposing_creature_abilities
                && card.battlefield_activation_restriction.is_some()
                && !self.duplicates_working_legend(seat, card)
                && !self.ai_failed_to_cast(from)
                && self.can_pay_ai_spell(seat, from, Target::None, 0))
            .then_some(from)
        })?;
        let has = |effect| {
            player
                .battlefield
                .iter()
                .map(|body| &body.card)
                .chain(&player.hand)
                .any(|card| card.land_type_effect == Some(effect))
        };
        let swamp = BasicLandType::parse("Swamp").expect("basic land type");
        if !has(LandTypeEffect::SwampCreatures)
            || !has(LandTypeEffect::AllLandsGain(swamp))
            || !self.opponents(seat).any(|opponent| {
                self.player(opponent)
                    .battlefield
                    .iter()
                    .any(|body| body.card.is_land())
            })
        {
            return None;
        }
        Some(PriorityPlay::Cast(from, Target::None))
    }

    /// Ability definitions available to a permanent, including definitions granted by other cards.
    pub fn ability_definitions(&self, host: PermanentRef) -> impl Iterator<Item = &Card<'a>> {
        self.ability_sources(host).map(|(_, card)| card)
    }

    pub(super) fn ability_sources(
        &self,
        host: PermanentRef,
    ) -> impl Iterator<Item = (Option<Definition>, &Card<'a>)> {
        let p = self.player(host.controller);
        let body = p.battlefield.iter().find(|b| b.id == host.id);
        let grants = body.is_some_and(|b| b.plus_one_counters > 0 && b.power_toughness().is_some());
        let seats = self.seat_order_from(host.controller);
        let cards = seats.flat_map(move |owner| {
            self.player(owner).exile.iter().filter_map(move |c| {
                let linked = c.has_type("Creature")
                    && c.exiled_by.is_some_and(|(s, id)| {
                        s == host.controller
                            && p.battlefield.iter().any(|b| {
                                b.id == id
                                    && b.card.cauldron.grant == Some(Recipient::CounteredCreature)
                            })
                    });
                linked.then_some((Some(Definition::Exile(owner, c.exile_id?)), c))
            })
        });
        let graves = body.is_some_and(|b| b.card.gains_graveyard_abilities);
        let graveyard_cards = self
            .seat_order_from(host.controller)
            .flat_map(move |owner| {
                self.player(owner).graveyard.iter().filter_map(move |c| {
                    let visit = GraveyardCard {
                        owner,
                        id: c.graveyard_id?,
                    };
                    c.has_type("Creature")
                        .then_some((Some(Definition::Graveyard(visit)), c))
                })
            });
        body.map(|b| (None, b.before_ability_grants.as_deref().unwrap_or(&b.card)))
            .into_iter()
            .chain(grants.then_some(cards).into_iter().flatten())
            .chain(graves.then_some(graveyard_cards).into_iter().flatten())
            .chain(
                body.filter(|b| b.card.gains_opposing_creature_abilities)
                    .into_iter()
                    .flat_map(move |_| self.opposing_creature_definitions(host.controller))
                    .map(|(visit, card)| (Some(Definition::Battlefield(visit)), card)),
            )
    }

    fn opposing_creature_definitions(
        &self,
        controller: Seat,
    ) -> impl Iterator<Item = (Visit, &Card<'a>)> {
        self.opponents(controller)
            .flat_map(|seat| self.player(seat).battlefield.iter())
            .filter(|b| b.card.has_type("Creature"))
            .filter_map(|b| Some((Visit::of(b)?, &b.card)))
    }
    pub fn activate_cauldron_exile(
        &mut self,
        source: PermanentRef,
        card: GraveyardCard,
    ) -> Result<(), &'static str> {
        self.check_battlefield_activation(source.controller, source.id)?;
        if self.outcome != Outcome::InProgress
            || !self
                .player(card.owner)
                .graveyard
                .iter()
                .any(|c| c.graveyard_id == Some(card.id))
        {
            return Err("invalid graveyard target");
        }
        let player = self.player(source.controller);
        let index = player
            .battlefield
            .iter()
            .position(|b| b.id == source.id && b.card.cauldron.exile && b.can_pay_tap_cost())
            .ok_or("unavailable Cauldron")?;
        let payment = player
            .pay_tap_activation_surcharge(index, 0)
            .ok_or("cannot pay Cauldron surcharge")?;
        self.spend_mana_sources(source.controller, payment);
        let b = self.players[source.controller as usize]
            .battlefield
            .iter_mut()
            .find(|b| b.id == source.id)
            .expect("reserved Cauldron");
        b.set_tapped(true, &mut self.events);
        let exile = Exile {
            source,
            colors: b.card.colors,
            card,
        };
        self.stack
            .activate(source.controller, StackItem::CauldronExile(exile));
        self.check_losses();
        Ok(())
    }
    fn legal_counter_recipient(&self, exile: Exile, b: &InPlay) -> bool {
        let s = exile.source.controller;
        let colors = self
            .player(s)
            .battlefield
            .iter()
            .find(|b| b.id == exile.source.id)
            .map_or(exile.colors, |b| b.card.colors);
        b.targetable_from(s, s, colors)
    }
    pub fn resolve_cauldron_exile(&mut self, recipient: Option<u64>) -> Result<(), &'static str> {
        let Some(&StackItem::CauldronExile(e)) = self.stack.last() else {
            return Err("expected linked exile");
        };
        if self.outcome != Outcome::InProgress {
            return Err("game over");
        }
        if let Some(id) = recipient
            && !(self
                .player(e.card.owner)
                .graveyard
                .iter()
                .any(|c| c.graveyard_id == Some(e.card.id) && c.has_type("Creature"))
                && self
                    .player(e.source.controller)
                    .battlefield
                    .iter()
                    .any(|b| b.id == id && self.legal_counter_recipient(e, b)))
        {
            return Err("invalid reflexive trigger target");
        }
        self.stack.pop();
        self.cauldron_exile(e, recipient);
        self.check_losses();
        Ok(())
    }
    pub(super) fn cauldron_exile(&mut self, e: Exile, recipient: Option<u64>) {
        let owner = e.card.owner;
        let yard = &mut self.player_mut(owner).graveyard;
        let Some(i) = yard.iter().position(|c| c.graveyard_id == Some(e.card.id)) else {
            return;
        };
        let mut card = yard.remove(i);
        let creature = card.has_type("Creature");
        card.exiled_by = Some((e.source.controller, e.source.id));
        self.move_card(owner, card, Destination::Exile);
        if creature {
            let seat = e.source.controller;
            let target = recipient.or_else(|| {
                self.player(seat)
                    .battlefield
                    .iter()
                    .filter(|b| self.legal_counter_recipient(e, b))
                    .max_by_key(|b| crate::state_evaluator::deploy_value(&b.card))
                    .map(|b| b.id)
            });
            if let Some(id) = target {
                self.pending_triggers[seat as usize].push(StackItem::CauldronCounter(e, id));
            }
        }
    }
    pub(super) fn cauldron_counter(&mut self, e: Exile, id: u64) {
        let s = e.source.controller;
        if self
            .player(s)
            .battlefield
            .iter()
            .any(|b| b.id == id && self.legal_counter_recipient(e, b))
        {
            self.put_plus_counters(s, s, id, 1);
        }
    }
    pub fn next_cauldron_exile(&self, seat: Seat) -> Option<(PermanentRef, GraveyardCard)> {
        if self.active != seat || !self.main_with_priority() {
            return None;
        }
        let p = self.player(seat);
        let cauldron = p.battlefield.iter().find(|b| {
            self.nonmana_activation_allowed(&b.card)
                && b.card.cauldron.exile
                && b.can_pay_tap_cost()
        })?;
        if !p.battlefield.iter().any(|b| b.power_toughness().is_some())
            || p.exile
                .iter()
                .any(|c| c.exiled_by == Some((seat, cauldron.id)))
        {
            return None;
        }
        let c = ["Goblin Welder", "Goblin Engineer"]
            .into_iter()
            .find_map(|n| p.graveyard.iter().find(|c| c.name == n))?;
        Some((
            PermanentRef {
                controller: seat,
                id: cauldron.id,
            },
            GraveyardCard {
                owner: seat,
                id: c.graveyard_id?,
            },
        ))
    }
}

impl<'a> Card<'a> {
    fn add_activated(&mut self, other: &Self, reference: Definition, preferred: bool) {
        fn add<T>(slot: &mut Option<T>, value: Option<T>, preferred: bool) {
            if value.is_some() && (preferred || slot.is_none()) {
                *slot = value;
            }
        }
        if let Some(ability) = &other.player_ability
            && (preferred || self.player_ability.is_none())
        {
            self.player_ability = Some(ability.clone());
        }
        if let Some(cost) = &other.discard_to_copy
            && (preferred || self.discard_to_copy.is_none())
        {
            self.discard_to_copy = Some(cost.clone());
        }
        if !other.loyalty_abilities.is_empty() {
            self.loyalty_abilities = self
                .loyalty_abilities
                .iter()
                .chain(other.loyalty_abilities.iter())
                .cloned()
                .collect();
        }
        if !other.board_abilities.is_empty() {
            self.board_abilities = self
                .board_abilities
                .iter()
                .cloned()
                .chain(other.board_abilities.iter().cloned().map(|mut ability| {
                    if let Some(limit) = &mut ability.activation_limit {
                        limit.ability.grant = Some(reference);
                    }
                    ability
                }))
                .collect();
        }
        if !other.graveyard_recovery.is_empty() {
            self.graveyard_recovery = self
                .graveyard_recovery
                .iter()
                .chain(other.graveyard_recovery.iter())
                .cloned()
                .collect();
        }
        if !other.graveyard_exilers.is_empty() {
            self.graveyard_exilers = self
                .graveyard_exilers
                .iter()
                .chain(other.graveyard_exilers.iter())
                .copied()
                .collect();
        }
        add(
            &mut self.outlast_cost,
            other.outlast_cost.clone(),
            preferred,
        );
        add(
            &mut self.retaliation_cost,
            other.retaliation_cost.clone(),
            preferred,
        );
        add(
            &mut self.self_animation,
            other.self_animation.clone(),
            preferred,
        );
        add(
            &mut self.sacrifice_counters,
            other.sacrifice_counters.clone(),
            preferred,
        );
        add(&mut self.monstrosity, other.monstrosity.clone(), preferred);
        add(
            &mut self.library_mana,
            other.library_mana.clone(),
            preferred,
        );
        add(
            &mut self.sacrifice_scry,
            other.sacrifice_scry.clone(),
            preferred,
        );
        add(&mut self.discard_pump, other.discard_pump, preferred);
        add(&mut self.graveyard_pump, other.graveyard_pump, preferred);
        add(&mut self.tap_damage, other.tap_damage, preferred);
        add(&mut self.counter_damage, other.counter_damage, preferred);
        add(&mut self.tap_prevent, other.tap_prevent, preferred);
        add(&mut self.tap_protection, other.tap_protection, preferred);
        add(&mut self.tap_tokens, other.tap_tokens, preferred);
        add(&mut self.draw_ability, other.draw_ability, preferred);
        add(&mut self.self_pump, other.self_pump, preferred);
        add(&mut self.regeneration, other.regeneration, preferred);
        add(
            &mut self.sacrifice_creature_damage,
            other.sacrifice_creature_damage,
            preferred,
        );
        add(
            &mut self.sacrifice_damage_x,
            other.sacrifice_damage_x,
            preferred,
        );
        add(
            &mut self.sacrifice_to_mill,
            other.sacrifice_to_mill,
            preferred,
        );
        add(
            &mut self.basic_land_search,
            other.basic_land_search,
            preferred,
        );
        add(
            &mut self.sacrifice_tutor,
            other.sacrifice_tutor.clone(),
            preferred,
        );
        self.sacrifice_creature_for_land |= other.sacrifice_creature_for_land;
        add(&mut self.hand_entry, other.hand_entry, preferred);
        if other.proliferate_cost.is_some() && (preferred || self.proliferate_cost.is_none()) {
            self.proliferate_cost = other.proliferate_cost;
            self.proliferate_taps = other.proliferate_taps;
        }
        add(&mut self.fade_exile, other.fade_exile, preferred);
        add(&mut self.destroy_land, other.destroy_land, preferred);
        add(&mut self.copy_land_cost, other.copy_land_cost, preferred);
        add(&mut self.remove_ice_cost, other.remove_ice_cost, preferred);
        add(
            &mut self.artifact_recursion,
            other.artifact_recursion,
            preferred,
        );
        add(&mut self.vault.untap, other.vault.untap, preferred);
        add(
            &mut self.vault.unblockable,
            other.vault.unblockable,
            preferred,
        );
        add(
            &mut self.library_top.rearrange,
            other.library_top.rearrange,
            preferred,
        );
        self.black_x_sweep |= other.black_x_sweep;
        self.sacrifice_wipes_counters |= other.sacrifice_wipes_counters;
        self.vault.extra_turn |= other.vault.extra_turn;
        self.vault.prevent_attacker_damage = self
            .vault
            .prevent_attacker_damage
            .into_iter()
            .chain(other.vault.prevent_attacker_damage)
            .min();
        self.ring.burden_draw |= other.ring.burden_draw;
        self.library_top.return_after_draw |= other.library_top.return_after_draw;
        self.library_top.exile |= other.library_top.exile;
        self.cauldron.exile |= other.cauldron.exile;
        self.peek_slowtrip |= other.peek_slowtrip;
        self.crown_cost = self.crown_cost.or(other.crown_cost);
        if let Some(e) = other.equipment {
            if let Some(ours) = &mut self.equipment {
                if preferred {
                    ours.equip_cost = e.equip_cost;
                }
            } else {
                self.equipment = Some(super::Equipment {
                    equip_cost: e.equip_cost,
                    ..Default::default()
                });
            }
        }
        for a in other.mana_abilities() {
            if self.mana_production().is_none() {
                self.mana_ability = Some(a);
            } else if !self.mana_abilities().any(|ours| ours == a) {
                self.additional_mana.push(a);
            }
        }
        for filter in &other.mana_filters {
            if !self.mana_filters.contains(filter) {
                self.mana_filters.push(filter.clone());
            }
        }
        add(&mut self.dynamic_mana, other.dynamic_mana, preferred);
    }
}
impl<'a> InPlay<'a> {
    fn gain_activated_from(&mut self, reference: Definition, card: &Card<'a>) {
        self.before_ability_grants
            .get_or_insert_with(|| Box::new(self.card.clone()));
        let selected = self.preferred_ability == Some(reference);
        if card.self_pump.is_some() && (self.card.self_pump.is_none() || selected) {
            self.granted_pump = Some(reference);
        }
        self.card.add_activated(card, reference, selected);
    }

    pub fn self_pump_activations(&self) -> u16 {
        self.pump_uses(self.granted_pump)
    }

    pub(super) fn pump_uses(&self, donor: Option<Definition>) -> u16 {
        match donor {
            None => self.pump_activations,
            Some(donor) => self
                .granted_pump_uses
                .as_deref()
                .and_then(|uses| uses.iter().find(|(d, _)| *d == donor))
                .map_or(0, |(_, count)| *count),
        }
    }

    pub(super) fn record_self_pump(&mut self, donor: Option<Definition>) {
        if let Some(donor) = donor {
            let uses = std::sync::Arc::make_mut(
                self.granted_pump_uses.get_or_insert_with(Default::default),
            );
            if let Some((_, n)) = uses.iter_mut().find(|(d, _)| *d == donor) {
                *n += 1;
            } else {
                uses.push((donor, 1));
            }
        } else {
            self.pump_activations += 1;
        }
    }

    pub(super) fn undo_granted_abilities(&mut self) {
        if let Some(base) = self.before_ability_grants.take() {
            self.granted_pump = None;
            self.card = *base;
        }
    }
}
impl<'a> super::Player<'a> {
    fn refresh_grants(&mut self, seat: Seat, others: [Option<&Self>; Seat::MAX]) {
        if !self.seen_ability_grant_source && !self.has_ability_grants {
            return;
        }
        let sources: Vec<_> = self
            .battlefield
            .iter()
            .filter_map(|b| Some((b.id, Visit::of(b)?, b.card.cauldron.grant?)))
            .collect();
        let has_ooze = self
            .battlefield
            .iter()
            .any(|b| b.card.gains_graveyard_abilities);
        if sources.is_empty() && !has_ooze && !self.has_ability_grants {
            return;
        }
        self.has_ability_grants = false;
        let mut linked = Vec::new();
        if !sources.is_empty() {
            let zones = std::iter::once((seat, &self.exile)).chain(
                Seat::ALL
                    .into_iter()
                    .zip(others)
                    .filter_map(|(owner, player)| player.map(|p| (owner, &p.exile))),
            );
            for (owner, cards) in zones {
                for c in cards {
                    if c.has_type("Creature")
                        && let Some(id) = c.exile_id
                        && let Some(&(_, _, recipient)) =
                            sources.iter().find(|&(source, visit, _)| {
                                c.exiled_by_visit == Some(*visit)
                                    || c.exiled_by == Some((seat, *source))
                            })
                    {
                        linked.push((recipient, Definition::Exile(owner, id), c));
                    }
                }
            }
        }
        let mut graves = Vec::new();
        if has_ooze {
            let zones = std::iter::once((seat, &self.graveyard)).chain(
                Seat::ALL
                    .into_iter()
                    .zip(others)
                    .filter_map(|(owner, player)| player.map(|p| (owner, &p.graveyard))),
            );
            for (owner, cards) in zones {
                for c in cards {
                    if c.has_type("Creature")
                        && let Some(id) = c.graveyard_id
                    {
                        graves.push((Definition::Graveyard(GraveyardCard { owner, id }), c));
                    }
                }
            }
        }
        for b in &mut self.battlefield {
            b.undo_granted_abilities();
            let countered = Recipient::CounteredCreature.matches(b);
            let food = Recipient::Food.matches(b);
            let from_graves = b.card.gains_graveyard_abilities;
            let donors = linked
                .iter()
                .filter(|(recipient, _, _)| match recipient {
                    Recipient::CounteredCreature => countered,
                    Recipient::Food => food,
                })
                .map(|&(_, reference, card)| (reference, card))
                .chain(graves.iter().copied().filter(|_| from_graves));
            for (reference, card) in donors {
                b.gain_activated_from(reference, card);
                self.seen_sacrifice_tutor |= b.card.sacrifice_tutor.is_some();
                self.seen_loyalty |= !b.card.loyalty_abilities.is_empty();
                self.seen_board_abilities |= !b.card.board_abilities.is_empty();
                self.has_ability_grants = true;
            }
        }
    }
}
impl Game<'_> {
    pub(super) fn refresh_granted_abilities(&mut self) {
        for &seat in self.seats() {
            let (player, others) = self.player_and_others(seat);
            player.refresh_grants(seat, others);
        }
        self.refresh_board_ability_grants();
        if self.players.iter().any(|p| p.seen_sticker_grant_source) {
            self.refresh_sticker_grants();
        }
        self.refresh_opposing_creature_grants();
    }

    fn refresh_opposing_creature_grants(&mut self) {
        if !self.players.iter().any(|p| p.seen_opposing_creature_grants) {
            return;
        }
        let mut hosts = Vec::new();
        for controller in self.turn_order() {
            let p = &mut self.players[controller as usize];
            if !p.seen_opposing_creature_grants {
                continue;
            }
            for (index, body) in p.battlefield.iter_mut().enumerate() {
                if body.card.gains_opposing_creature_abilities {
                    if body.effect_timestamp == 0 {
                        self.last_effect_timestamp += 1;
                        body.effect_timestamp = self.last_effect_timestamp;
                    }
                    hosts.push((body.effect_timestamp, controller, index));
                }
            }
        }
        hosts.sort_unstable_by_key(|&(stamp, _, _)| stamp);
        for (_, controller, index) in hosts {
            let donors: Vec<_> = self
                .opposing_creature_definitions(controller)
                .map(|(visit, card)| (Definition::Battlefield(visit), card.clone()))
                .collect();
            if donors.is_empty() {
                continue;
            }
            let player = self.player_mut(controller);
            let host = &mut player.battlefield[index];
            for (visit, card) in donors {
                host.gain_activated_from(visit, &card);
            }
            let view = host.card.clone();
            player.observe_permanent_abilities(&view);
            player.has_ability_grants = true;
        }
    }
    /// Select a definition when several printed or granted abilities use the same action.
    /// None selects the host's printed ability. The regular activation still pays its costs.
    pub fn choose_activated_definition(
        &mut self,
        host: PermanentRef,
        from: Option<(Seat, u64)>,
    ) -> Result<(), &'static str> {
        self.select_granted_ability(host, from.map(|(owner, id)| Definition::Exile(owner, id)))
    }

    /// Prefer the activated abilities of a particular graveyard visit on this permanent.
    pub fn choose_graveyard_definition(
        &mut self,
        host: PermanentRef,
        from: Option<GraveyardCard>,
    ) -> Result<(), &'static str> {
        self.select_granted_ability(host, from.map(Definition::Graveyard))
    }

    /// Choose an opposing creature as the definition for shared activated actions.
    pub fn choose_battlefield_definition(
        &mut self,
        host: PermanentRef,
        donor: PermanentRef,
    ) -> Result<(), &'static str> {
        let visit = self
            .permanent_by_ref(donor)
            .and_then(Visit::of)
            .ok_or("missing battlefield definition")?;
        self.select_granted_ability(host, Some(Definition::Battlefield(visit)))
    }

    fn select_granted_ability(
        &mut self,
        host: PermanentRef,
        from: Option<Definition>,
    ) -> Result<(), &'static str> {
        if from.is_some() && !self.ability_sources(host).any(|(donor, _)| donor == from) {
            return Err("ability source is not linked");
        }
        let b = self
            .player_mut(host.controller)
            .battlefield
            .iter_mut()
            .find(|b| b.id == host.id)
            .ok_or("missing permanent")?;
        b.preferred_ability = from;
        self.refresh_granted_abilities();
        Ok(())
    }
}
