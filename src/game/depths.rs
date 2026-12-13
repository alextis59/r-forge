//! Ice counters, targeted counter removal and land-copy activations.
use super::{
    Destination, Game, InPlay, ManaCost, Outcome, PaymentPlan, Restrictions, Seat, StackItem,
};

mod plan;
mod removal;
pub use plan::{Piece, Ruling};
pub use removal::RemovalPolicy;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LandDestruction {
    Any,
    Nonbasic,
    OfferBasic,
    SacrificeLand(u16),
    Restricted { mana: u16, opposing_lands: usize },
}
impl LandDestruction {
    pub(crate) fn mana(self) -> u16 {
        match self {
            Self::SacrificeLand(n) | Self::Restricted { mana: n, .. } => n,
            _ => 0,
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BasicSearch {
    Decline,
    Search(Option<usize>),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PermanentRef {
    pub controller: Seat,
    pub id: u64,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    RemoveIce,
    Wipe(PermanentRef),
    CopyLand(PermanentRef),
    DestroyLand(PermanentRef),
}
#[derive(Clone, Copy, Debug)]
pub(super) struct PendingAction {
    source: PermanentRef,
    pub(super) action: Action,
    colors: u8,
    destruction: Option<LandDestruction>,
    copy_cost: Option<u16>,
}

impl PendingAction {
    pub(super) fn remember_departing_source(&mut self, controller: Seat, body: &InPlay) {
        if self.source.controller == controller && self.source.id == body.id {
            self.colors = body.card.colors;
        }
    }
}

impl<'a> Game<'a> {
    pub(crate) fn permanent_by_ref(&self, reference: PermanentRef) -> Option<&InPlay<'a>> {
        self.player(reference.controller)
            .battlefield
            .iter()
            .find(|b| b.id == reference.id)
    }
    fn legal_counter_land_target(&self, ability: PendingAction) -> bool {
        let target = match ability.action {
            Action::RemoveIce => return true,
            Action::Wipe(t) | Action::CopyLand(t) | Action::DestroyLand(t) => t,
        };
        self.permanent_by_ref(target).is_some_and(|b| {
            (!matches!(ability.action, Action::CopyLand(_) | Action::DestroyLand(_))
                || b.card.is_land())
                && (!matches!(
                    ability.destruction,
                    Some(
                        LandDestruction::Nonbasic
                            | LandDestruction::SacrificeLand(_)
                            | LandDestruction::Restricted { .. }
                    )
                ) || !b.card.has_type("Basic"))
                && !b.has_shroud()
                && (target.controller == ability.source.controller || !b.has_hexproof())
                && !b.keywords().protected_from(
                    self.permanent_by_ref(ability.source)
                        .map_or(ability.colors, |b| b.card.colors),
                )
        })
    }
    fn counter_land_payment(
        &self,
        source: PermanentRef,
        action: Action,
    ) -> Option<(PendingAction, PaymentPlan)> {
        self.pay_counter_land_cost(source, action, None)
            .map(|(ability, payment, _)| (ability, payment))
    }

    fn pay_counter_land_cost(
        &self,
        source: PermanentRef,
        action: Action,
        sacrifice: Option<u64>,
    ) -> Option<(PendingAction, PaymentPlan, Option<u64>)> {
        if self.outcome != Outcome::InProgress {
            return None;
        }
        let p = self.player(source.controller);
        let (index, host) = p
            .battlefield
            .iter()
            .enumerate()
            .find(|(_, b)| b.id == source.id && self.nonmana_activation_allowed(&b.card))?;
        let reserved = [index];
        let (cost, restrictions) = match action {
            Action::RemoveIce => (host.card.remove_ice_cost?, Restrictions::default()),
            Action::CopyLand(_) if host.can_pay_tap_cost() => {
                (host.card.copy_land_cost?, Restrictions::exclude(&reserved))
            }
            Action::DestroyLand(_) if host.can_pay_tap_cost() => {
                let rule = host.card.destroy_land?;
                if let LandDestruction::Restricted { opposing_lands, .. } = rule
                    && self
                        .player(source.controller.opponent())
                        .battlefield
                        .iter()
                        .filter(|b| b.card.is_land())
                        .count()
                        < opposing_lands
                {
                    return None;
                }
                (rule.mana(), Restrictions::exclude(&reserved))
            }
            Action::Wipe(_) if host.card.sacrifice_wipes_counters => {
                (0, Restrictions::exclude(&reserved))
            }
            _ => return None,
        };
        let pending = PendingAction {
            source,
            action,
            colors: host.card.colors,
            copy_cost: host.card.copy_land_cost,
            destruction: if matches!(action, Action::DestroyLand(_)) {
                host.card.destroy_land
            } else {
                None
            },
        };
        if !self.legal_counter_land_target(pending) {
            return None;
        }
        if matches!(pending.destruction, Some(LandDestruction::SacrificeLand(_))) {
            let mut lands: Vec<_> = p
                .battlefield
                .iter()
                .enumerate()
                .filter(|(_, b)| {
                    b.card.is_land()
                        && b.can_be_sacrificed()
                        && sacrifice.is_none_or(|id| id == b.id)
                })
                .collect();
            if sacrifice.is_none() {
                lands.sort_by_cached_key(|(_, b)| {
                    (
                        b.id == source.id,
                        crate::state_evaluator::land_value(p, &b.card),
                        !b.tapped,
                    )
                });
            }
            // The chosen land may tap for mana before being sacrificed. It may
            // not also be sacrificed to pay for that mana.
            return lands.into_iter().find_map(|(i, b)| {
                let reserved = [index, i];
                let limits = Restrictions {
                    no_sacrifice: &reserved,
                    ..restrictions
                };
                Some((
                    pending,
                    p.pay_source_ability(source.id, ManaCost::ZERO, u32::from(cost), limits)?,
                    Some(b.id),
                ))
            });
        }
        if sacrifice.is_some_and(|id| id != source.id) {
            return None;
        }
        if matches!(action, Action::Wipe(_) | Action::DestroyLand(_)) && !host.can_be_sacrificed() {
            return None;
        }
        Some((
            pending,
            p.pay_source_ability(source.id, ManaCost::ZERO, u32::from(cost), restrictions)?,
            None,
        ))
    }
    pub(crate) fn permanent_actions(&self, source: PermanentRef) -> Vec<Action> {
        let Some(host) = self.permanent_by_ref(source) else {
            return Vec::new();
        };
        let mut actions = Vec::new();
        if host.card.remove_ice_cost.is_some()
            && self
                .counter_land_payment(source, Action::RemoveIce)
                .is_some()
        {
            actions.push(Action::RemoveIce);
        }
        type TargetedAction = fn(PermanentRef) -> Action;
        let targeted: [(bool, TargetedAction); 3] = [
            (
                host.card.copy_land_cost.is_some() && host.can_pay_tap_cost(),
                Action::CopyLand,
            ),
            (
                host.card.destroy_land.is_some() && host.can_pay_tap_cost(),
                Action::DestroyLand,
            ),
            (host.card.sacrifice_wipes_counters, Action::Wipe),
        ];
        for (enabled, action) in targeted {
            if !enabled {
                continue;
            }
            let mut cost_checked = false;
            'targets: for controller in [Seat::One, Seat::Two] {
                for b in &self.player(controller).battlefield {
                    let action = action(PermanentRef {
                        controller,
                        id: b.id,
                    });
                    let ability = PendingAction {
                        source,
                        action,
                        colors: host.card.colors,
                        copy_cost: host.card.copy_land_cost,
                        destruction: if matches!(action, Action::DestroyLand(_)) {
                            host.card.destroy_land
                        } else {
                            None
                        },
                    };
                    if self.legal_counter_land_target(ability) {
                        if !cost_checked && self.counter_land_payment(source, action).is_none() {
                            break 'targets;
                        }
                        cost_checked = true;
                        actions.push(action);
                    }
                }
            }
        }
        actions
    }

    pub fn activate_permanent_ability(
        &mut self,
        source: PermanentRef,
        action: Action,
    ) -> Result<(), &'static str> {
        self.activate_counter_land(source, action, None)
    }

    /// Pay the land sacrifice with a particular permanent, including the activating land itself.
    pub fn destroy_land_sacrificing(
        &mut self,
        source: PermanentRef,
        target: PermanentRef,
        land: u64,
    ) -> Result<(), &'static str> {
        self.activate_counter_land(source, Action::DestroyLand(target), Some(land))
    }

    fn activate_counter_land(
        &mut self,
        source: PermanentRef,
        action: Action,
        sacrifice: Option<u64>,
    ) -> Result<(), &'static str> {
        let (pending, payment, victim) = self
            .pay_counter_land_cost(source, action, sacrifice)
            .ok_or("illegal counter or copy activation")?;
        let seat = source.controller;
        self.spend_mana_sources(seat, payment);
        match action {
            Action::RemoveIce => (),
            Action::Wipe(_) | Action::DestroyLand(_) => {
                if matches!(action, Action::DestroyLand(_)) {
                    self.players[seat as usize]
                        .battlefield
                        .iter_mut()
                        .find(|b| b.id == source.id)
                        .unwrap()
                        .set_tapped(true, &mut self.events);
                }
                self.sacrifice_permanent_id(seat, victim.unwrap_or(source.id));
            }
            Action::CopyLand(_) => {
                self.players[seat as usize]
                    .battlefield
                    .iter_mut()
                    .find(|b| b.id == source.id)
                    .unwrap()
                    .set_tapped(true, &mut self.events);
            }
        }
        self.stack
            .activate(seat, StackItem::CounterLandAction(pending));
        self.check_losses();
        Ok(())
    }

    pub(super) fn sacrifice_permanent_id(&mut self, seat: Seat, id: u64) -> bool {
        let board = &mut self.player_mut(seat).battlefield;
        let Some(i) = board
            .iter()
            .position(|b| b.id == id && b.can_be_sacrificed())
        else {
            return false;
        };
        let body = board.remove(i);
        self.leave_battlefield(seat, body, Destination::Graveyard);
        true
    }

    pub(super) fn resolve_counter_land_action(
        &mut self,
        ability: PendingAction,
        basic_choice: Option<BasicSearch>,
    ) {
        if !self.legal_counter_land_target(ability) {
            return;
        }
        let source = ability.source;
        match ability.action {
            Action::RemoveIce => {
                if let Some(b) = self
                    .player_mut(source.controller)
                    .battlefield
                    .iter_mut()
                    .find(|b| b.id == source.id)
                {
                    b.ice_counters = b.ice_counters.saturating_sub(1);
                }
            }
            Action::Wipe(t) => {
                let b = self
                    .player_mut(t.controller)
                    .battlefield
                    .iter_mut()
                    .find(|b| b.id == t.id)
                    .unwrap();
                b.plus_one_counters = 0;
                b.minus_one_counters = 0;
                b.charge_counters = 0;
                b.depletion_counters = 0;
                b.mining_counters = 0;
                b.storage_counters = 0;
                b.wish_counters = 0;
                b.ice_counters = 0;
                b.age_counters = 0;
                b.fade_counters = 0;
                b.stun_counters = 0;
                b.shield_counters = 0;
                b.finality_counters = 0;
                b.burden_counters = 0;
                b.loyalty_counters = 0;
            }
            Action::DestroyLand(t) => {
                let board = &mut self.players[t.controller as usize].battlefield;
                let i = board.iter().position(|b| b.id == t.id).unwrap();
                if board[i].would_be_destroyed(true, &mut self.events) {
                    let b = board.remove(i);
                    self.leave_battlefield(t.controller, b, Destination::Graveyard);
                }
                if ability.destruction == Some(LandDestruction::OfferBasic) {
                    let choice = basic_choice.unwrap_or_else(|| {
                        self.choose_basic_land(t.controller)
                            .map_or(BasicSearch::Decline, |i| BasicSearch::Search(Some(i)))
                    });
                    if let BasicSearch::Search(depth) = choice {
                        self.fetch_permanent(t.controller, depth, false);
                    }
                }
            }
            Action::CopyLand(t) => {
                let local_effects_only = self.land_effects.is_empty();
                let mut characteristics = self
                    .permanent_by_ref(t)
                    .unwrap()
                    .copyable_card()
                    .copy_characteristics();
                // A battlefield clone copies only the displayed face into its own current state.
                characteristics.transforming = None;
                let Some(host) = self
                    .player_mut(source.controller)
                    .battlefield
                    .iter_mut()
                    .find(|b| b.id == source.id)
                else {
                    return;
                };
                host.undo_land_type();
                // Ever After adds black and Zombie after copy effects. Only the recipient keeps its own modifier.
                if let Some(colors) = characteristics.colors_before_reanimation.take() {
                    characteristics.colors = colors;
                }
                if host.card.colors_before_reanimation.is_some() {
                    characteristics.colors_before_reanimation = Some(characteristics.colors);
                    characteristics.colors |= 4;
                }
                characteristics.copy_land_cost = ability.copy_cost;
                characteristics.granted_land_copy_abilities = characteristics
                    .granted_land_copy_abilities
                    .saturating_add(1);
                characteristics.owner = host.card.owner;
                characteristics.commander = host.card.commander;
                characteristics.is_token = host.card.is_token;
                characteristics.chosen_mana_colors = host.card.chosen_mana_colors;
                let previous = host.before_temporary_copy.take();
                host.printed_before_copy
                    .get_or_insert_with(|| previous.unwrap_or_else(|| Box::new(host.card.clone())));
                characteristics.game_id = host.card.game_id;
                characteristics.zone_changes = host.card.zone_changes;
                host.card = characteristics;
                if local_effects_only && host.animations.is_some() {
                    host.apply_land_types(&[], Default::default());
                }
                host.summoning_sick = host.entered_since_untap && host.power_toughness().is_some();
                let has_damage_replacement = host.card.has_damage_replacement();
                let seen_damage_rules = host.card.damage_rules != super::DamageRules::default();
                self.player_mut(source.controller).seen_damage_rules |= seen_damage_rules;
                self.player_mut(source.controller).has_damage_replacement |= has_damage_replacement;
                self.player_mut(source.controller).refresh_granted_haste();
                if !self.land_effects.is_empty() {
                    self.refresh_land_types();
                }
                self.refresh_reflected_mana();
            }
        }
    }

    pub(super) fn queue_zero_ice(&mut self) {
        for seat in self.turn_order() {
            let i = seat as usize;
            for b in &self.players[i].battlefield {
                if b.ice_counters == 0 && let Some(effect) = b.card.zero_ice_token
                    && !self.stack.iter().chain(self.pending_triggers[i].iter()).any(|item|
                        matches!(item, StackItem::SacrificeForToken(controller, id, ..) if (*controller, *id) == (seat, b.id))) {
                    self.pending_triggers[i].push(StackItem::SacrificeForToken(seat, b.id, b.card.edition, effect));
                }
            }
        }
    }
}

impl Game<'_> {
    pub fn resolve_land_destruction_search(
        &mut self,
        choice: BasicSearch,
    ) -> Result<(), &'static str> {
        let Some(&StackItem::CounterLandAction(ability)) = self.stack.last() else {
            return Err("expected land destruction");
        };
        let Action::DestroyLand(target) = ability.action else {
            return Err("expected land destruction");
        };
        if self.outcome != Outcome::InProgress
            || ability.destruction != Some(LandDestruction::OfferBasic)
        {
            return Err("no basic search to resolve");
        }
        if self.legal_counter_land_target(ability)
            && let BasicSearch::Search(Some(i)) = choice
            && !self
                .player(target.controller)
                .library
                .iter()
                .rev()
                .nth(i)
                .is_some_and(|c| c.is_land() && c.has_type("Basic"))
        {
            return Err("expected a basic land at this library position");
        }
        self.stack.pop();
        self.resolve_counter_land_action(ability, Some(choice));
        self.check_losses();
        Ok(())
    }
    pub(super) fn destroy_empty_depths_in_response(&mut self) -> Result<bool, &'static str> {
        let Some(&StackItem::SacrificeForToken(controller, id, ..)) = self.stack.last() else {
            return Ok(false);
        };
        let target = PermanentRef { controller, id };
        if !self
            .permanent_by_ref(target)
            .is_some_and(|b| b.card.is_land() && !b.has_indestructible())
        {
            return Ok(false);
        }
        let opponent = controller.opponent();
        let action = Action::DestroyLand(target);
        let source = self
            .player(opponent)
            .battlefield
            .iter()
            .filter(|b| b.card.destroy_land.is_some())
            .map(|b| PermanentRef {
                controller: opponent,
                id: b.id,
            })
            .find(|&source| self.counter_land_payment(source, action).is_some());
        if let Some(source) = source {
            self.activate_permanent_ability(source, action)?;
        }
        Ok(source.is_some())
    }
}
