//! Land searches, the costs to activate them and the choice of a card on resolution.
use super::{
    BasicLandType, Card, Destination, Game, ManaCost, Outcome, PaymentPlan, Restrictions, Seat,
    StackItem, counters::EntryOrigin,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct BasicLandSearch {
    pub generic: u16,
    pub to_hand: bool,
    pub filter: LandSearchFilter,
    pub tapped: bool,
    pub life: u16,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LandSearchFilter {
    One { basic_only: bool, types: u8 },
    Each([BasicLandType; 2]),
    SharedBasicType,
    UpToTwoBasics,
}

pub(super) const SEARCH_TWO_BASICS_TAPPED: BasicLandSearch = BasicLandSearch {
    generic: 0,
    to_hand: false,
    filter: LandSearchFilter::UpToTwoBasics,
    tapped: true,
    life: 0,
};

impl LandSearchFilter {
    fn basic_only(self) -> bool {
        matches!(
            self,
            Self::One {
                basic_only: true,
                ..
            } | Self::SharedBasicType
                | Self::UpToTwoBasics
        )
    }

    fn accepts(self, card: &Card, slot: usize) -> bool {
        card.is_land()
            && (!self.basic_only() || card.has_type("Basic"))
            && match self {
                Self::One { types, .. } => types == 0 || BasicLandType::on_card(card) & types != 0,
                Self::Each(types) => card.has_type(types[slot].name()),
                Self::SharedBasicType | Self::UpToTwoBasics => true,
            }
    }
}

impl<'a> Game<'a> {
    pub fn land_tutor_fodder(&self, seat: Seat, source: u64) -> Option<&super::InPlay<'_>> {
        let p = self.player(seat);
        crate::state_evaluator::choose_fodder(
            p.battlefield
                .iter()
                .filter(|b| b.id != source && b.card.has_type("Creature")),
        )
    }
    /// Ask the combo guard about the sacrifice the controller would choose for this ability.
    pub fn land_tutor_sacrifice_problem(&self, seat: Seat, source: u64) -> Option<&'static str> {
        let p = self.player(seat);
        if !p
            .battlefield
            .iter()
            .any(|b| b.id == source && b.card.sacrifice_creature_for_land)
        {
            return None;
        }
        p.deck_plan
            .sacrifice_problem(&self.land_tutor_fodder(seat, source)?.card)
    }
    /// Forge's hidden-zone search AI keeps a tap-cost creature available through declare attackers.
    fn waits_to_tap_for_search(&self, seat: Seat, card: &super::Card) -> bool {
        use super::{CombatStep, Phase};
        self.active == seat
            && card.has_type("Creature")
            && (matches!(self.phase, Phase::Upkeep | Phase::Draw | Phase::Main1)
                || self.phase == Phase::Combat
                    && matches!(
                        self.combat_step,
                        CombatStep::Begin | CombatStep::DeclareAttackers
                    ))
            && crate::ability::svar(card.script, "EndOfTurnLeavePlay").is_none()
            && !crate::ability::front(card.script)
                .filter_map(|line| line.strip_prefix("A:"))
                .any(|a| {
                    crate::ability::field(a, "AB") == Some("ChangeZone")
                        && crate::ability::field(a, "ActivationPhases").is_some()
                })
    }
    pub fn sacrifice_land_search_play(&self, seat: Seat) -> Option<(u64, u64)> {
        let p = self.player(seat);
        p.battlefield
            .iter()
            .filter(|b| {
                self.nonmana_activation_allowed(&b.card)
                    && b.card.sacrifice_creature_for_land
                    && b.can_pay_tap_cost()
            })
            .find_map(|source| {
                if self.waits_to_tap_for_search(seat, &source.card) {
                    return None;
                }
                let fodder = self.land_tutor_fodder(seat, source.id)?;
                (p.deck_plan.sacrifice_problem(&fodder.card).is_none()
                    && self.preferred_search_land(seat).is_some())
                .then_some((source.id, fodder.id))
            })
    }
    pub fn activate_sacrifice_land_search(
        &mut self,
        seat: Seat,
        source: u64,
        creature: u64,
    ) -> Result<(), &'static str> {
        self.check_battlefield_activation(seat, source)?;
        if self.outcome != Outcome::InProgress {
            return Err("game over");
        }
        let player = self.player(seat);
        let board = &player.battlefield;
        let offering = board
            .iter()
            .position(|b| b.id == creature && b.card.has_type("Creature") && b.can_be_sacrificed());
        if creature == source || offering.is_none() {
            return Err("sacrifice another controlled creature");
        }
        let index = board
            .iter()
            .position(|b| {
                b.id == source && b.card.sacrifice_creature_for_land && b.can_pay_tap_cost()
            })
            .ok_or("cannot activate land search")?;
        let payment = player
            .pay_activation_surcharge(
                index,
                Restrictions {
                    no_tap: &[index],
                    no_sacrifice: &[index, offering.expect("validated sacrifice")],
                    ..Default::default()
                },
            )
            .ok_or("cannot pay sacrifice land search surcharge")?;
        self.spend_mana_sources(seat, payment);
        let host = self.players[seat as usize]
            .battlefield
            .iter_mut()
            .find(|b| b.id == source)
            .expect("reserved land search source");
        host.set_tapped(true, &mut self.events);
        self.stack.activate(seat, StackItem::FetchLandTapped(seat));
        self.sacrifice_permanent_id(seat, creature);
        self.check_losses();
        Ok(())
    }
    fn search_payment(&self, seat: Seat, id: u64) -> Option<PaymentPlan> {
        let p = self.player(seat);
        let index = p
            .battlefield
            .iter()
            .position(|b| b.id == id && self.nonmana_activation_allowed(&b.card))?;
        let source = &p.battlefield[index];
        let rule = source.card.basic_land_search?;
        if !source.can_pay_tap_cost()
            || !source.can_be_sacrificed()
            || !p.can_pay_life(i32::from(rule.life))
        {
            return None;
        }
        p.pay_source_ability(
            id,
            ManaCost::ZERO,
            u32::from(rule.generic),
            Restrictions {
                reserved_life: i32::from(rule.life),
                ..Restrictions::exclude(&[index])
            },
        )
    }
    pub fn activate_basic_land_search(
        &mut self,
        seat: Seat,
        source: u64,
    ) -> Result<(), &'static str> {
        if self.outcome != Outcome::InProgress {
            return Err("game over");
        }
        let plan = self
            .search_payment(seat, source)
            .ok_or("cannot pay basic land search cost")?;
        self.spend_mana_sources(seat, plan);
        let board = &mut self.player_mut(seat).battlefield;
        let index = board
            .iter()
            .position(|b| b.id == source)
            .expect("reserved source");
        let mut sacrificed = board.remove(index);
        sacrificed.set_tapped(true, &mut self.events);
        let rule = sacrificed.card.basic_land_search.unwrap();
        self.change_life(seat, -i32::from(rule.life));
        let ability = if rule.to_hand {
            StackItem::HandSearch(
                seat,
                super::hand_search::Filter::Type(if rule.filter.basic_only() {
                    "Land.Basic"
                } else {
                    "Land"
                }),
                sacrificed.card.name,
            )
        } else {
            StackItem::FetchLand(seat, rule, 0)
        };
        self.leave_battlefield(seat, sacrificed, Destination::Graveyard);
        self.stack.activate(seat, ability);
        self.check_losses();
        Ok(())
    }
    pub(crate) fn basic_land_search_play(&self, seat: Seat) -> Option<u64> {
        self.basic_land_searches(seat).find_map(|b| {
            let rule = b.card.basic_land_search?;
            if rule.life > 0
                && self.player(seat).life <= i32::from(rule.life)
                && !self.loss_prevented(seat)
            {
                return None;
            }
            self.player(seat)
                .library
                .iter()
                .any(|c| rule.filter.accepts(c, 0) || rule.filter.accepts(c, 1))
                .then_some(b.id)
        })
    }

    pub(crate) fn basic_land_searches(
        &self,
        seat: Seat,
    ) -> impl Iterator<Item = &super::InPlay<'a>> {
        self.player(seat).battlefield.iter().filter(move |b| {
            b.card.basic_land_search.is_some() && self.search_payment(seat, b.id).is_some()
        })
    }
    pub(super) fn choose_basic_land(&self, seat: Seat) -> Option<usize> {
        self.choose_land_matching(seat, |c| c.is_land() && c.has_type("Basic"))
    }
    pub(super) fn choose_land_matching(
        &self,
        seat: Seat,
        eligible: impl Fn(&super::Card) -> bool,
    ) -> Option<usize> {
        self.choose_search_card(seat, |_, card| eligible(card))
    }

    pub(super) fn choose_search_card(
        &self,
        seat: Seat,
        eligible: impl Fn(usize, &Card) -> bool,
    ) -> Option<usize> {
        let chooser = self.library_search_controller(seat);
        let p = self.player(chooser);
        let available = p
            .battlefield
            .iter()
            .filter_map(|b| p.effective_mana(&b.card))
            .fold(0, |colors, mana| colors | mana.colors);
        let needed = p
            .hand
            .iter()
            .fold(0, |colors, c| colors | c.cost.color_profile());
        self.player(seat)
            .library
            .iter()
            .rev()
            .enumerate()
            .filter(|(i, c)| eligible(*i, c))
            .max_by_key(|(i, c)| {
                let new_colors = p.effective_mana(c).map_or(0, |a| a.colors) & !available;
                (
                    (new_colors & needed).count_ones(),
                    new_colors.count_ones(),
                    std::cmp::Reverse(*i),
                )
            })
            .map(|(i, _)| i)
    }

    fn choose_fetch_lands(&self, seat: Seat, filter: LandSearchFilter) -> [Option<usize>; 2] {
        let library = &self.player(seat).library;
        match filter {
            LandSearchFilter::One { .. } => [
                self.choose_land_matching(seat, |c| filter.accepts(c, 0)),
                None,
            ],
            LandSearchFilter::Each(_) => {
                let pick = |slot, except| {
                    self.choose_search_card(seat, |depth, card| {
                        Some(depth) != except && filter.accepts(card, slot)
                    })
                };
                let first = pick(0, None);
                let second = pick(1, first);
                if second.is_none() && first.is_some() {
                    // A dual land might be the only card for the second slot.
                    let other = pick(0, first);
                    if other.is_some() && pick(1, None) == first {
                        return [other, first];
                    }
                }
                [first, second]
            }
            LandSearchFilter::UpToTwoBasics => {
                let first = self.choose_basic_land(seat);
                let second = self.choose_search_card(seat, |depth, card| {
                    Some(depth) != first && filter.accepts(card, 1)
                });
                [first, second]
            }
            LandSearchFilter::SharedBasicType => {
                let mut seen = 0;
                let mut repeated = 0;
                for card in library.iter().filter(|c| filter.accepts(c, 0)) {
                    let types = BasicLandType::on_card(card);
                    repeated |= seen & types;
                    seen |= types;
                }
                let first = self.choose_land_matching(seat, |c| {
                    filter.accepts(c, 0)
                        && (repeated == 0 || BasicLandType::on_card(c) & repeated != 0)
                });
                let second = first.and_then(|depth| {
                    let types = BasicLandType::on_card(&library[library.len() - 1 - depth]);
                    self.choose_search_card(seat, |i, c| {
                        i != depth && filter.accepts(c, 1) && BasicLandType::on_card(c) & types != 0
                    })
                });
                [first, second]
            }
        }
    }
    /// Declining an optional search preserves the library order and skips the shuffle.
    pub fn decline_basic_land_search(&mut self) -> Result<(), &'static str> {
        if !matches!(self.stack.last(),Some(StackItem::Spell(s)) if s.card.spell.iter().any(|effect| matches!(effect, super::Effect::SearchBasicForTargetController { .. })))
            && !matches!(self.stack.last(), Some(StackItem::Entry { trigger, .. }) if trigger.action == super::EntryAction::SearchBasicToHand)
        {
            return Err("expected an optional basic land search");
        }
        self.resolve_top_choices(super::ResolutionChoice::DeclineSearch, None)
    }
    /// Resolve a land search with a depth from the top, or search without finding a card.
    pub fn resolve_basic_land_search(&mut self, depth: Option<usize>) -> Result<(), &'static str> {
        let seat = match self.stack.last() {
            Some(StackItem::FetchLand(
                _,
                BasicLandSearch {
                    filter: LandSearchFilter::One { .. },
                    ..
                },
                _,
            )) => {
                return self.resolve_fetch_land_choices([depth, None]);
            }
            Some(StackItem::FetchLand(..)) => return Err("this search takes two land choices"),
            Some(StackItem::Entry {
                controller,
                trigger,
                ..
            }) if trigger.action == super::EntryAction::SearchBasicToHand => *controller,
            Some(StackItem::Spell(s))
                if s.card.spell.iter().any(|effect| {
                    matches!(effect, super::Effect::SearchBasicForTargetController { .. })
                }) =>
            {
                let super::Target::Creature { controller, .. } = s.target else {
                    return Err("expected creature target");
                };
                controller
            }
            Some(StackItem::Spell(s))
                if s.card
                    .spell
                    .iter()
                    .any(|e| matches!(e, super::Effect::FetchBasicLand { .. })) =>
            {
                s.caster
            }
            _ => return Err("expected a basic land search"),
        };
        if self.outcome != Outcome::InProgress {
            return Err("game over");
        }
        if let Some(i) = depth
            && !self
                .player(seat)
                .library
                .iter()
                .rev()
                .nth(i)
                .is_some_and(|c| c.is_land() && c.has_type("Basic"))
        {
            return Err("the land at this library position does not match the search");
        }
        self.resolve_top_choices(super::ResolutionChoice::Land(depth), None)
    }

    /// Resolve a battlefield fetch using depths in the original library order.
    /// For an "each" search the slots follow the printed types. None fails to find a card.
    pub fn resolve_fetch_land_choices(
        &mut self,
        depths: [Option<usize>; 2],
    ) -> Result<(), &'static str> {
        let (seat, rule) = match self.stack.last() {
            Some(&StackItem::FetchLand(seat, rule, _)) => (seat, rule),
            Some(StackItem::Entry {
                controller,
                trigger,
                ..
            }) if trigger.action == super::EntryAction::SearchTwoBasicsTapped => {
                (*controller, SEARCH_TWO_BASICS_TAPPED)
            }
            _ => return Err("expected a battlefield land search"),
        };
        if self.outcome != Outcome::InProgress {
            return Err("game over");
        }
        if depths[1].is_some()
            && (depths[0] == depths[1] || matches!(rule.filter, LandSearchFilter::One { .. }))
        {
            return Err("unexpected second land choice");
        }
        let library = &self.player(seat).library;
        let mut common_types = crate::mana::COLORS;
        for (slot, depth) in depths.into_iter().enumerate() {
            if let Some(i) = depth {
                let card = library
                    .iter()
                    .rev()
                    .nth(i)
                    .filter(|c| rule.filter.accepts(c, slot))
                    .ok_or("the land at this library position does not match the search")?;
                if rule.filter == LandSearchFilter::SharedBasicType {
                    common_types &= BasicLandType::on_card(card);
                }
            }
        }
        if depths.iter().all(Option::is_some) && common_types == 0 {
            return Err("the two cards must share a land type");
        }
        self.resolve_top_choices(super::ResolutionChoice::FetchedLands(depths), None)
    }

    pub(super) fn resolve_fetch_lands(&mut self, seat: Seat, rule: BasicLandSearch) {
        let choices = self.choose_fetch_lands(seat, rule.filter);
        self.fetch_lands(seat, choices, rule.tapped);
    }

    pub(super) fn fetch_lands(&mut self, seat: Seat, depths: [Option<usize>; 2], tapped: bool) {
        let [Some(a), Some(b)] = depths else {
            self.fetch_permanent(seat, depths[0].or(depths[1]), tapped);
            return;
        };
        let restrictions = self.graveyard_and_library_entries();
        let library = &mut self.player_mut(seat).library;
        let mut selected = [a.max(b), a.min(b)]
            .into_iter()
            .filter_map(|depth| {
                let index = library.len() - 1 - depth;
                restrictions
                    .allows(&library[index])
                    .then(|| library.remove(index))
            })
            .collect::<Vec<_>>();
        if a < b {
            selected.reverse();
        }
        if !self.divert_search_results(seat, &mut selected) {
            let mut entering: [Vec<Card<'a>>; Seat::MAX] = Default::default();
            entering[seat as usize] = selected;
            self.enter_simultaneously(entering, [EntryOrigin::Library; Seat::MAX], tapped);
        }
        self.shuffle_library(seat);
    }
    pub(super) fn fetch_permanent(&mut self, seat: Seat, depth: Option<usize>, tapped: bool) {
        if let Some(i) = depth {
            let restrictions = self.graveyard_and_library_entries();
            let library = &mut self.player_mut(seat).library;
            let index = library.len() - 1 - i;
            if restrictions.allows(&library[index]) {
                let card = library.remove(index);
                if let Some(card) = self.divert_search_result(seat, card) {
                    self.enter_permanents(seat, card, tapped, 1, EntryOrigin::Library);
                }
            }
        }
        self.shuffle_library(seat);
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum SacrificeKind {
    Land,
    Artifact,
    Bargain,
}
impl super::Card<'_> {
    pub(super) fn sacrifice_kind(&self) -> Option<SacrificeKind> {
        if self
            .spell
            .contains(&super::Effect::SearchLandSacrificingLand)
        {
            Some(SacrificeKind::Land)
        } else if self
            .spell
            .contains(&super::Effect::SearchArtifactSacrificingArtifact)
        {
            Some(SacrificeKind::Artifact)
        } else {
            None
        }
    }
}
impl super::Player<'_> {
    pub(super) fn sacrifice_payment(
        &self,
        card: &super::Card,
        cost: ManaCost,
        extra: u32,
        policy: super::PaymentPolicy,
        (kind, chosen): (SacrificeKind, Option<u64>),
        spell_limits: Restrictions,
    ) -> Option<PaymentPlan> {
        let (cost, extra) = self.adjusted_spell_cost(card, cost, extra, spell_limits)?;
        let (cost, extra, delved) = self.apply_delve(card, cost, extra, spell_limits)?;
        let mut best = None;
        let protected_hand_card = spell_limits
            .protected_hand_card
            .or_else(|| self.hand.iter().position(|c| std::ptr::eq(c, card)));
        for (i, b) in self.battlefield.iter().enumerate().filter(|(_, b)| {
            b.can_be_sacrificed()
                && (match kind {
                    SacrificeKind::Bargain => b.bargain_fodder(),
                    SacrificeKind::Land => b.card.is_land(),
                    SacrificeKind::Artifact => b.card.has_type("Artifact"),
                })
                && chosen.is_none_or(|id| b.id == id)
        }) {
            if spell_limits.no_sacrifice.contains(&i) {
                continue;
            }
            let reserved: Vec<_> = spell_limits
                .no_sacrifice
                .iter()
                .copied()
                .chain([i])
                .collect();
            let limits = Restrictions {
                spell: Some(card),
                no_sacrifice: &reserved,
                protected_hand_card,
                respect_reservations: matches!(
                    policy,
                    super::PaymentPolicy::AiBeforeCombat | super::PaymentPolicy::AiOther
                ),
                ..spell_limits
            };
            let units: Vec<_> = self
                .mana_sources()
                .filter(|s| !(s.index == i && s.sacrifices))
                .collect();
            let Some(mut payment) = self.plan_sources(cost, extra, 0, false, &units, limits) else {
                continue;
            };
            payment.delve_exiles.clone_from(&delved);
            let tapped = b.tapped || payment.iter().any(|a| a.index == i && a.taps);
            let rank = (
                kind == SacrificeKind::Artifact && b.card.vault_piece(),
                kind == SacrificeKind::Artifact
                    && matches!(
                        b.card.name,
                        "Black Lotus"
                            | "Mox Pearl"
                            | "Mox Sapphire"
                            | "Mox Ruby"
                            | "Mox Emerald"
                            | "Mox Jet"
                            | "Lotus Petal"
                    )
                    && !b.card.is_token,
                if kind == SacrificeKind::Artifact && !b.card.is_token {
                    b.card.printed_mana_value().saturating_add(1)
                } else {
                    0
                },
                self.deck_plan.dark_depths
                    && matches!(
                        b.card.opening.depths_piece,
                        super::depths::Piece::Depths | super::depths::Piece::Stage
                    ),
                payment.hand_exiles.len() + payment.iter().filter(|a| a.sacrifices).count(),
                !tapped,
                crate::state_evaluator::sacrifice_value(b),
            );
            if best.as_ref().is_some_and(|(r, _)| *r <= rank) {
                continue;
            }
            payment.actions.push(super::Payment {
                index: i,
                taps: false,
                untaps: false,
                sacrifices: true,
                convoked: false,
                improvised: false,
                mana_spent: 0,
                sacrifice_outlet: None,
            });
            best = Some((rank, payment));
        }
        best.map(|(_, payment)| payment)
    }
}

impl Game<'_> {
    pub fn cast_sacrificing_land(
        &mut self,
        seat: Seat,
        hand_index: usize,
        id: u64,
    ) -> Result<(), &'static str> {
        self.commit_cast(
            seat,
            super::CastFrom::Hand(hand_index),
            super::Target::None,
            super::CastCosts {
                sacrifice: Some((SacrificeKind::Land, id)),
                ..Default::default()
            },
            |_, _| {},
        )
    }
    pub(crate) fn land_search_sacrifices(
        &self,
        caster: Seat,
        source: super::CastFrom,
    ) -> impl Iterator<Item = super::card_identity::CardId> + '_ {
        self.player(caster).battlefield.iter().filter_map(move |b| {
            if !b.card.is_land() {
                return None;
            }
            self.payment_for_cast(
                caster,
                source,
                super::Target::None,
                super::CastCosts {
                    sacrifice: Some((SacrificeKind::Land, b.id)),
                    ..Default::default()
                },
            )
            .ok()?;
            b.card.game_id
        })
    }

    /// The search preference belongs to this spell. The player can still choose any legal land at resolution.
    pub fn cast_with_land_search_plan(
        &mut self,
        caster: Seat,
        source: super::CastFrom,
        sacrifice: super::card_identity::CardId,
        find: super::card_identity::CardId,
    ) -> Result<(), &'static str> {
        if !source
            .card_in(self, caster)
            .is_some_and(|c| c.spell.contains(&super::Effect::SearchLandSacrificingLand))
        {
            return Err("spell cannot search for a land");
        }
        let p = self.player(caster);
        if !p
            .library
            .iter()
            .any(|c| c.game_id == Some(find) && c.is_land())
        {
            return Err("planned land is unavailable");
        }
        let land = p
            .battlefield
            .iter()
            .find(|b| b.card.game_id == Some(sacrifice) && b.card.is_land())
            .ok_or("missing land to sacrifice")?
            .id;
        self.commit_cast(
            caster,
            source,
            super::Target::None,
            super::CastCosts {
                sacrifice: Some((SacrificeKind::Land, land)),
                preferred_land: Some(find),
                ..Default::default()
            },
            |_, _| {},
        )
    }

    pub fn preferred_search_land(&self, seat: Seat) -> Option<usize> {
        let p = self.player(seat);
        let desired = p.depths_search_land();
        p.library
            .iter()
            .rev()
            .enumerate()
            .filter(|(_, c)| c.is_land())
            .max_by_key(|(depth, c)| {
                (
                    Some(c.name) == desired,
                    c.mana_production().is_some(),
                    std::cmp::Reverse(*depth),
                )
            })
            .map(|(depth, _)| depth)
    }
    pub fn resolve_land_tutor(&mut self, depth: Option<usize>) -> Result<(), &'static str> {
        let (seat, activated) = match self.stack.last() {
            Some(&StackItem::FetchLandTapped(seat)) => (seat, true),
            Some(StackItem::Spell(s))
                if s.card.spell.iter().any(|effect| {
                    matches!(effect, super::Effect::SearchBasicForTargetController { .. })
                }) =>
            {
                let super::Target::Creature { controller, .. } = s.target else {
                    return Err("expected creature target");
                };
                (controller, true)
            }
            Some(StackItem::Spell(s))
                if s.card
                    .spell
                    .contains(&super::Effect::SearchLandSacrificingLand) =>
            {
                (s.caster, false)
            }
            _ => return Err("expected land search"),
        };
        if self.outcome != Outcome::InProgress {
            return Err("game over");
        }
        if let Some(i) = depth
            && !self
                .player(seat)
                .library
                .iter()
                .rev()
                .nth(i)
                .is_some_and(|c| c.is_land())
        {
            return Err("expected a land at this library position");
        }
        if activated {
            self.stack.pop();
            self.fetch_permanent(seat, depth, true);
            self.check_losses();
            Ok(())
        } else {
            self.resolve_top_choices(super::ResolutionChoice::Land(depth), None)
        }
    }
}
