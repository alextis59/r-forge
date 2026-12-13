//! Self-animation until end of turn and Forge's timing decision for a prospective attacker or blocker.
use super::{
    Card, Game, InPlay, Keywords, ManaCost, Outcome, Permanent, Phase, Restrictions, Seat,
    StackItem, depths::PermanentRef,
};
use std::{
    collections::HashSet,
    sync::{Arc, LazyLock},
};

pub(crate) fn creature_type(name: &str) -> bool {
    canonical_creature_type(name).is_some()
}
pub(crate) fn canonical_creature_type(name: &str) -> Option<&'static str> {
    static TYPES: LazyLock<HashSet<&'static str>> = LazyLock::new(|| {
        crate::deck_hints::creature_type_names(include_str!("../../resources/lists/TypeLists.txt"))
            .collect()
    });
    TYPES.get(name).copied()
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Animation<'a> {
    pub cost: ManaCost,
    pub power: u16,
    pub toughness: u16,
    pub types: &'a str,
    pub name: Option<&'a str>,
    pub permanent: bool,
    pub colors: Option<u8>,
    pub all_types: bool,
    pub types_only: bool,
    pub remove_types: bool,
    pub remove_card_types: bool,
    pub keywords: Keywords,
    pub lifelink: bool,
    pub deathtouch: bool,
}

#[derive(PartialEq, Clone, Debug)]
pub(super) struct TimedAnimation<'a> {
    pub stamp: u64,
    pub rule: Arc<Animation<'a>>,
    expiration: Expiration,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Expiration {
    Cleanup,
    StartOfTurn(Seat),
    Never,
}

impl<'a> Animation<'a> {
    pub(super) fn apply(&self, card: &mut Card<'a>) {
        self.apply_types(card);
        self.apply_values(card, true);
    }
    pub(super) fn apply_types(&self, card: &mut Card<'a>) {
        if self.types_only {
            card.all_creature_types |=
                self.all_types && (card.has_type("Creature") || card.has_type("Kindred"));
            return;
        }
        if let Some(name) = self.name {
            card.name = name;
        }
        let mut types: Vec<_> = card
            .current_types()
            .split_whitespace()
            .filter(|t| {
                !self.remove_card_types
                    || matches!(
                        *t,
                        "Basic" | "Elite" | "Host" | "Legendary" | "Snow" | "Ongoing" | "World"
                    )
                    || creature_type(t)
            })
            .filter(|t| !self.remove_types || !creature_type(t))
            .collect();
        for ty in self.types.split([',', '&']).map(str::trim) {
            if !types.contains(&ty) {
                types.push(ty);
            }
        }
        let types = types.join(" ");
        card.legendary |= self
            .types
            .split([',', '&'])
            .map(str::trim)
            .any(|ty| ty == "Legendary");
        card.battlefield_types = Some(types.into());
        if self.remove_types {
            card.all_creature_types = false;
        }
        card.all_creature_types |= self.all_types;
        card.wall = card.has_type("Wall");
        card.mana_ability = card.mana_production();
        if !matches!(card.permanent, Permanent::Creature { .. }) {
            card.permanent = Permanent::Creature {
                power: 0,
                toughness: 0,
                lifelink: false,
                deathtouch: false,
            };
        }
    }
    pub(super) fn apply_values(&self, card: &mut Card, later_than_forest_effect: bool) {
        if self.types_only {
            return;
        }
        if later_than_forest_effect {
            card.defined_stats = None;
        }
        if later_than_forest_effect && let Some(colors) = self.colors {
            card.colors = colors;
        }
        if let Permanent::Creature {
            power,
            toughness,
            lifelink,
            deathtouch,
        } = &mut card.permanent
        {
            if later_than_forest_effect {
                *power = self.power;
                *toughness = self.toughness;
            }
            *lifelink |= self.lifelink;
            *deathtouch |= self.deathtouch;
        }
        let k = &mut card.keywords;
        let add = self.keywords;
        k.flying |= add.flying;
        k.reach |= add.reach;
        k.haste |= add.haste;
        k.trample |= add.trample;
        k.vigilance |= add.vigilance;
        k.menace |= add.menace;
        k.infect |= add.infect;
        k.hexproof |= add.hexproof;
        k.indestructible |= add.indestructible;
        k.first_strike |= add.first_strike;
        k.double_strike |= add.double_strike;
        k.unblockable |= add.unblockable;
    }
}

impl InPlay<'_> {
    pub(super) fn expire_animations(&mut self, expiration: Expiration) -> bool {
        let Some(active) = &self.animations else {
            return false;
        };
        if active.iter().all(|effect| effect.expiration != expiration) {
            return false;
        }
        let surviving: Vec<_> = active
            .iter()
            .filter(|effect| effect.expiration != expiration)
            .cloned()
            .collect();
        self.animations = (!surviving.is_empty()).then(|| surviving.into());
        true
    }
}

impl<'a> Game<'a> {
    /// Evaluate the timing separately from the ability's actual activation costs.
    pub fn animation_problem(&self, ai: Seat, source: PermanentRef) -> Option<&'static str> {
        if ai != source.controller {
            return None;
        }
        let host = self.permanent_by_ref(source)?;
        let animation = host.card.self_animation.as_deref()?;
        if host.card.has_type("Creature") && !host.card.is_land() {
            return None;
        }
        self.animation_wasted(ai, host, animation)
            .then_some("manland-wasted")
    }
    pub(super) fn animation_wasted(&self, ai: Seat, host: &InPlay, animation: &Animation) -> bool {
        if host.power_toughness().is_some() || host.tapped {
            true
        } else if self.active == ai {
            !(self.phase == Phase::Main1
                || self.phase == Phase::Combat && self.combat_step == super::CombatStep::Begin)
                || (host.summoning_sick || host.entered_since_untap)
                    && !(animation.keywords.haste || host.has_haste())
        } else if self.phase != Phase::Combat
            || self.combat_step != super::CombatStep::DeclareAttackers
        {
            true
        } else {
            let mut blocker = host.clone();
            animation.apply(&mut blocker.card);
            let defender = self.player(ai);
            !self.player(self.active).battlefield.iter().any(|attacker| {
                attacker.declared_attacker
                    && !attacker.removed_from_combat()
                    && attacker.power_toughness().is_some()
                    && (defender.landwalk_qualities() & attacker.keywords().landwalk) == 0
                    && blocker.legal_blocker_for(attacker, self.blocking_power_limit())
            })
        }
    }

    fn animation_mana(
        &self,
        source: PermanentRef,
        keep_untapped: bool,
    ) -> Option<super::PaymentPlan> {
        if self.outcome != Outcome::InProgress {
            return None;
        }
        let p = self.player(source.controller);
        let i = p
            .battlefield
            .iter()
            .position(|b| b.id == source.id && self.nonmana_activation_allowed(&b.card))?;
        let rule = p.battlefield[i].card.self_animation.as_deref()?;
        let reserved = [i];
        let limits = if keep_untapped {
            Restrictions::exclude(&reserved)
        } else {
            Restrictions {
                no_sacrifice: &reserved,
                ..Default::default()
            }
        };
        p.pay_source_ability(source.id, rule.cost, 0, limits)
    }

    pub fn activate_animation(&mut self, source: PermanentRef) -> Result<(), &'static str> {
        let payment = self
            .animation_mana(source, true)
            .or_else(|| self.animation_mana(source, false))
            .ok_or("cannot pay animation cost")?;
        let rule = Arc::clone(
            self.permanent_by_ref(source)
                .unwrap()
                .card
                .self_animation
                .as_ref()
                .unwrap(),
        );
        self.spend_mana_sources(source.controller, payment);
        self.stack
            .activate(source.controller, StackItem::Animate(source, rule));
        self.check_losses();
        self.stack_pending_triggers();
        Ok(())
    }

    pub(crate) fn animation_plays(&self, seat: Seat) -> impl Iterator<Item = PermanentRef> + '_ {
        self.player(seat)
            .battlefield
            .iter()
            .filter(|b| b.card.self_animation.is_some())
            .map(move |b| PermanentRef {
                controller: seat,
                id: b.id,
            })
            .filter(move |&src| {
                if self
                    .stack
                    .iter()
                    .any(|item| matches!(item,StackItem::Animate(source,_) if *source==src))
                {
                    return false;
                }
                let host = self.permanent_by_ref(src).unwrap();
                if !host.card.is_land() && host.power_toughness().is_some() {
                    let mut projected = host.clone();
                    host.card
                        .self_animation
                        .as_ref()
                        .unwrap()
                        .apply(&mut projected.card);
                    if crate::state_evaluator::creature(&projected)
                        <= crate::state_evaluator::creature(host)
                    {
                        return false;
                    }
                }
                self.animation_problem(seat, src).is_none()
                    && self.animation_mana(src, true).is_some()
            })
    }
    pub(super) fn resolve_animation(&mut self, source: PermanentRef, rule: Arc<Animation<'a>>) {
        let expiration = if rule.permanent {
            Expiration::Never
        } else {
            Expiration::Cleanup
        };
        self.add_animation(source, rule, expiration);
    }

    pub(super) fn animate_until_next_turn(
        &mut self,
        target: PermanentRef,
        rule: Animation<'a>,
        seat: Seat,
    ) {
        self.animations_until_next_turn[seat as usize] = true;
        self.add_animation(target, rule.into(), Expiration::StartOfTurn(seat));
    }

    pub(super) fn expire_turn_animations(&mut self, seat: Seat) {
        if !std::mem::take(&mut self.animations_until_next_turn[seat as usize]) {
            return;
        }
        let mut changed = false;
        for player in &mut self.players {
            for body in player
                .battlefield
                .iter_mut()
                .chain(player.phased.iter_mut().map(|p| &mut p.body))
            {
                if body.expire_animations(Expiration::StartOfTurn(seat)) {
                    body.apply_land_types(&self.land_effects, self.land_animation_stamps);
                    changed = true;
                }
            }
        }
        if changed {
            self.refresh_land_types();
        }
    }

    pub(super) fn expire_absent_players_animations(&mut self, outgoing: Seat, incoming: Seat) {
        if self.table.is_none() || !self.animations_until_next_turn.iter().any(|&active| active) {
            return;
        }
        for seat in self
            .seat_order_from(outgoing)
            .skip(1)
            .take_while(|&s| s != incoming)
        {
            if self.player_result(seat) == Some(super::PlayerResult::Lost) {
                self.expire_turn_animations(seat);
            }
        }
    }

    fn add_animation(
        &mut self,
        source: PermanentRef,
        rule: Arc<Animation<'a>>,
        expiration: Expiration,
    ) {
        let Some(body) = self.players[source.controller as usize]
            .battlefield
            .iter_mut()
            .find(|b| b.id == source.id)
        else {
            return;
        };
        let mut rules = body.animations.as_deref().unwrap_or_default().to_vec();
        self.last_effect_timestamp += 1;
        // Earlier animations can make the permanent eligible for an intervening subtype effect.
        rules.push(TimedAnimation {
            rule,
            stamp: self.last_effect_timestamp,
            expiration,
        });
        body.animations = Some(rules.into());
        if self.land_effects.len() > 1 {
            self.refresh_land_types();
        } else {
            body.apply_land_types(&self.land_effects, self.land_animation_stamps);
        }
        self.player_mut(source.controller).refresh_granted_haste();
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TimedKind {
    Animation,
    Tap(super::tap_creatures::Kind),
}
impl Card<'_> {
    /// Identify the particular printed ability. A land's mana and animation abilities differ.
    pub fn timed_kind(&self, definition: &str) -> Option<TimedKind> {
        if let Some(keyword) = definition.strip_prefix("K:") {
            let ability = self.tap_creatures.as_deref()?;
            let name = keyword.split_once(':')?.0;
            let matches = matches!(
                (name, ability.kind),
                ("Crew", super::tap_creatures::Kind::Crew)
                    | ("Saddle", super::tap_creatures::Kind::Saddle)
                    | ("Station", super::tap_creatures::Kind::Station)
            );
            return matches.then_some(TimedKind::Tap(ability.kind));
        }
        let raw = definition.strip_prefix("A:")?;
        (self.self_animation.is_some()
            && (self.is_land() || !self.has_type("Creature"))
            && crate::ability::field(raw, "AB") == Some("Animate")
            && crate::ability::field(raw, "Defined").unwrap_or("Self") == "Self"
            && crate::ability::field(raw, "ValidTgts").is_none()
            && crate::ability::field(raw, "Duration") != Some("Permanent"))
        .then_some(TimedKind::Animation)
    }
}
