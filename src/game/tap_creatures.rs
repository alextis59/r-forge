//! Crew, saddle and station share a cost paid by tapping other creatures.
use super::{
    Game, InPlay, Outcome, Phase, Seat, StackItem, TokenEffect, animation::Animation,
    depths::PermanentRef,
};
use std::sync::Arc;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Kind {
    Crew,
    Saddle,
    Station,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PowerSubject {
    SelfOnly,
    YourCreatures,
    YourCreaturesWithHigherToughness,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PowerValue {
    Add(i32),
    TwicePower,
    Toughness,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum StationPower {
    None,
    Any,
    Spacecraft,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PowerRule {
    pub subject: PowerSubject,
    pub value: PowerValue,
    pub crew: bool,
    pub saddle: bool,
    pub station: StationPower,
}

impl PowerRule {
    fn matches(self, host: &InPlay, kind: Kind) -> bool {
        match kind {
            Kind::Crew => self.crew && host.card.has_type("Vehicle"),
            Kind::Saddle => self.saddle && host.card.has_type("Mount"),
            Kind::Station => match self.station {
                StationPower::None => false,
                StationPower::Any => true,
                StationPower::Spacecraft => host.card.has_type("Spacecraft"),
            },
        }
    }
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Ability<'a> {
    pub kind: Kind,
    pub requirement: u16,
    pub form: Option<Arc<Animation<'a>>>,
    pub station_threshold: Option<u16>,
    pub attack_loot: bool,
    pub block_loot: bool,
    pub saddled_token: Option<TokenEffect<'a>>,
}

impl<'a> Ability<'a> {
    pub fn new(kind: Kind, requirement: u16) -> Self {
        Self {
            kind,
            requirement,
            form: None,
            station_threshold: None,
            attack_loot: false,
            block_loot: false,
            saddled_token: None,
        }
    }
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Activation {
    pub source: PermanentRef,
    pub creatures: Vec<u64>,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct StationPayment {
    pub host: PermanentRef,
    pub tapped: PermanentRef,
    pub last_power: u16,
}

impl<'a> InPlay<'a> {
    pub(super) fn station_form(&self) -> Option<&Arc<Animation<'a>>> {
        let a = self.copyable_card().tap_creatures.as_deref()?;
        if self.charge_counters < a.station_threshold? {
            return None;
        }
        a.form.as_ref()
    }
}

impl<'a> Game<'a> {
    pub(super) fn tap_power(
        &self,
        seat: Seat,
        host: &InPlay,
        kind: Kind,
        body: &InPlay,
    ) -> Option<i64> {
        let (power, toughness) = body.signed_power_toughness()?;
        let mut total = power;
        for source in &self.player(seat).battlefield {
            let Some(rule) = source.card.tap_power else {
                continue;
            };
            let matches = match rule.subject {
                PowerSubject::SelfOnly => source.id == body.id,
                PowerSubject::YourCreatures => true,
                PowerSubject::YourCreaturesWithHigherToughness => power < toughness,
            };
            if matches && rule.matches(host, kind) {
                match rule.value {
                    PowerValue::Toughness => return Some(toughness.max(0)),
                    PowerValue::Add(modifier) => total += i64::from(modifier),
                    PowerValue::TwicePower => total += power * 2,
                }
            }
        }
        Some(total.max(0))
    }

    pub fn tap_creatures_problem(&self, ai: Seat, source: PermanentRef) -> Option<&'static str> {
        if source.controller != ai {
            return None;
        }
        let host = self.permanent_by_ref(source)?;
        let a = host.card.tap_creatures.as_deref()?;
        match a.kind {
            Kind::Crew => self
                .animation_wasted(ai, host, a.form.as_deref()?)
                .then_some("crew-wasted"),
            Kind::Saddle => (self.active != ai
                || self.phase != Phase::Main1
                || !self.stack.is_empty()
                || host.tapped
                || host.saddled
                || host.summoning_sick
                || host.entered_since_untap)
                .then_some("saddle-wasted"),
            Kind::Station => {
                if self.active != ai || !self.main_with_priority() {
                    return Some("station-wasted");
                }
                let charge = host.charge_counters;
                let threshold = a.station_threshold.unwrap_or(a.requirement.max(1));
                let weakest = self
                    .player(ai)
                    .battlefield
                    .iter()
                    .filter(|b| b.id != host.id && !b.tapped)
                    .filter_map(|b| self.tap_power(ai, host, a.kind, b))
                    .filter(|&p| p > 0)
                    .min();
                (charge >= threshold
                    || weakest.is_none_or(|p| {
                        self.phase == Phase::Main1 && i64::from(charge) + p < i64::from(threshold)
                    }))
                .then_some("station-wasted")
            }
        }
    }
    fn preferred_tappers(&self, source: PermanentRef, ability: &Ability) -> Option<Vec<u64>> {
        self.check_battlefield_activation(source.controller, source.id)
            .ok()?;
        let host = self.permanent_by_ref(source)?;
        let mut costs: Vec<_> = self
            .player(source.controller)
            .battlefield
            .iter()
            .filter(|b| b.id != source.id && !b.tapped)
            .filter_map(|b| {
                self.tap_power(source.controller, host, ability.kind, b)
                    .filter(|&power| power > 0)
                    .map(|power| (b, power))
            })
            .collect();
        if ability.kind == Kind::Station {
            return costs
                .into_iter()
                .min_by_key(|(b, p)| (*p, b.id))
                .map(|(b, _)| vec![b.id]);
        }
        costs.sort_by_key(|(b, _)| {
            (
                !b.summoning_sick,
                crate::state_evaluator::creature(b).unwrap_or_default(),
                b.id,
            )
        });
        let mut ids = Vec::new();
        let mut power = 0;
        for (b, p) in costs {
            if power >= i64::from(ability.requirement) {
                break;
            }
            ids.push(b.id);
            power += p;
        }
        (power >= i64::from(ability.requirement)).then_some(ids)
    }
    pub(crate) fn tap_creature_plays(&self, seat: Seat) -> impl Iterator<Item = Activation> + '_ {
        self.player(seat).battlefield.iter().filter_map(move |b| {
            let ability = b.card.tap_creatures.as_deref()?;
            let source = PermanentRef {
                controller: seat,
                id: b.id,
            };
            if self.tap_creatures_problem(seat, source).is_some() {
                return None;
            }
            Some(Activation {
                source,
                creatures: self.preferred_tappers(source, ability)?,
            })
        })
    }
    pub fn activate_tapping_creatures(&mut self, action: &Activation) -> Result<(), &'static str> {
        let source = action.source;
        let host = self
            .nonmana_source(source.controller, source.id)
            .ok_or("missing tap ability")?;
        let ability = host
            .card
            .tap_creatures
            .as_ref()
            .ok_or("missing tap ability")?
            .clone();
        if self.outcome != Outcome::InProgress
            || ability.kind != Kind::Crew
                && (self.active != source.controller || !self.main_with_priority())
        {
            return Err("cannot activate at this time");
        }
        let board = &self.player(source.controller).battlefield;
        let mut total = 0i64;
        for (i, &id) in action.creatures.iter().enumerate() {
            if id == source.id || action.creatures[..i].contains(&id) {
                return Err("tap distinct other creatures");
            }
            let power = board
                .iter()
                .find(|b| b.id == id && !b.tapped)
                .and_then(|b| self.tap_power(source.controller, host, ability.kind, b))
                .ok_or("expected an untapped controlled creature")?;
            total += power;
        }
        if (ability.kind == Kind::Station && action.creatures.len() != 1)
            || (ability.kind != Kind::Station && total < i64::from(ability.requirement))
        {
            return Err("insufficient crew, saddle or station payment");
        }
        let item = match ability.kind {
            Kind::Crew => StackItem::Animate(
                source,
                ability
                    .form
                    .as_ref()
                    .ok_or("missing vehicle characteristics")?
                    .clone(),
            ),
            Kind::Saddle => StackItem::Saddle(source),
            Kind::Station => StackItem::Station(StationPayment {
                host: source,
                tapped: PermanentRef {
                    controller: source.controller,
                    id: action.creatures[0],
                },
                last_power: total.clamp(0, i64::from(u16::MAX)) as u16,
            }),
        };
        let player = self.player(source.controller);
        let index = player
            .battlefield
            .iter()
            .position(|b| b.id == source.id)
            .expect("validated tap ability source");
        let reserved: Vec<_> = player
            .battlefield
            .iter()
            .enumerate()
            .filter(|(_, b)| action.creatures.contains(&b.id))
            .map(|(i, _)| i)
            .collect();
        let payment = player
            .pay_activation_surcharge(index, super::Restrictions::exclude(&reserved))
            .ok_or("cannot pay tap ability surcharge")?;
        self.spend_mana_sources(source.controller, payment);
        for b in &mut self.players[source.controller as usize].battlefield {
            if action.creatures.contains(&b.id) {
                b.set_tapped(true, &mut self.events);
            }
        }
        self.stack.activate(source.controller, item);
        self.check_losses();
        self.stack_pending_triggers();
        Ok(())
    }

    pub(super) fn refresh_stations(&mut self) {
        for player in &mut self.players {
            for b in &mut player.battlefield {
                if (b.station_active
                    || b.card
                        .tap_creatures
                        .as_deref()
                        .is_some_and(|a| a.kind == Kind::Station))
                    && b.station_active != b.station_form().is_some()
                {
                    b.apply_land_types(&self.land_effects, self.land_animation_stamps);
                }
            }
        }
    }

    pub(super) fn optional_loot(
        &mut self,
        seat: Seat,
        discard: Option<usize>,
    ) -> Result<(), &'static str> {
        self.draw_cards(seat, 1);
        if !self.player(seat).hand.is_empty() {
            let selected = discard
                .map(|i| vec![i])
                .unwrap_or_else(|| self.choose_discards(seat, 1));
            self.discard_cards(seat, 1, &selected)?;
        }
        Ok(())
    }
    /// Choose whether to draw. The discard index refers to the hand after drawing.
    pub fn resolve_combat_loot(
        &mut self,
        draw: bool,
        discard: Option<usize>,
    ) -> Result<(), &'static str> {
        let Some(&StackItem::CombatLoot(seat)) = self.stack.last() else {
            return Err("expected combat loot trigger");
        };
        if let Some(i) = discard {
            if !draw {
                return Err("cannot discard when declining to draw");
            }
            let mut preview = self.clone();
            preview.draw_cards(seat, 1);
            if i >= preview.player(seat).hand.len() {
                return Err("invalid loot discard");
            }
        }
        self.stack.pop();
        if draw {
            self.optional_loot(seat, discard)?;
        }
        self.check_losses();
        self.stack_pending_triggers();
        Ok(())
    }
}
