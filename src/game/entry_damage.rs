//! Single-target damage triggers from battlefield permanents and command-zone emblems.
use super::{
    BasicLandType, Game, InPlay, Player, Seat, StackItem, Target, control::Visit,
    damage::DamageSource, depths::PermanentRef,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Amount {
    Fixed(u16),
    SourcePower,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Targets {
    players: u8,
    creatures: PermanentControllers,
    walkers: PermanentControllers,
    battles: PermanentControllers,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
struct PermanentControllers {
    others: u8,
    source: u8,
}

impl PermanentControllers {
    const ANY: Self = Self {
        others: 7,
        source: 7,
    };

    fn allow(&mut self, who: u8, other: bool) {
        self.others |= who;
        if !other {
            self.source |= who;
        }
    }

    fn accepts(self, who: u8, source: bool) -> bool {
        (if source { self.source } else { self.others }) & who != 0
    }
}

impl Targets {
    pub(super) const OPPONENT: Self = Self {
        players: 2,
        creatures: PermanentControllers {
            others: 0,
            source: 0,
        },
        walkers: PermanentControllers {
            others: 0,
            source: 0,
        },
        battles: PermanentControllers {
            others: 0,
            source: 0,
        },
    };
    const ANY: Self = Self {
        players: 7,
        creatures: PermanentControllers::ANY,
        walkers: PermanentControllers::ANY,
        battles: PermanentControllers::ANY,
    };
    pub(crate) fn parse(text: &str) -> Result<Self, String> {
        let mut rule = Self {
            players: 0,
            creatures: Default::default(),
            walkers: Default::default(),
            battles: Default::default(),
        };
        for part in text.split(',') {
            let (kind, who) = part
                .strip_suffix(".OppCtrl")
                .map_or((part, 7), |kind| (kind, 2));
            let (kind, other) = kind
                .strip_suffix(".Other")
                .map_or((kind, false), |kind| (kind, true));
            match kind {
                "Any" if text == "Any" => {
                    return Ok(Self::ANY);
                }
                "Opponent" if !other => rule.players |= 2,
                "Player" if !other => rule.players |= who,
                "Creature" => rule.creatures.allow(who, other),
                "Planeswalker" => rule.walkers.allow(who, other),
                "Battle" => rule.battles.allow(who, other),
                _ => return Err(format!("unsupported entry damage target {part}")),
            }
        }
        Ok(rule)
    }

    pub(super) fn accepts(
        self,
        g: &Game,
        actor: Seat,
        target: Target,
        source: Option<Visit>,
    ) -> bool {
        let mask = |s| {
            if s == actor {
                1
            } else if g.allied(s, actor) {
                4
            } else {
                2
            }
        };
        match target {
            Target::Player(s) => {
                g.player_result(s) == Some(super::PlayerResult::Playing)
                    && self.players & mask(s) != 0
            }
            Target::Creature { controller, id } => g
                .permanent_by_ref(PermanentRef { controller, id })
                .is_some_and(|b| {
                    let is_source = source.is_some() && source == Visit::of(b);
                    let who = mask(controller);
                    b.power_toughness().is_some() && self.creatures.accepts(who, is_source)
                        || b.is_planeswalker() && self.walkers.accepts(who, is_source)
                        || b.is_battle() && self.battles.accepts(who, is_source)
                }),
            _ => false,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Pending<'a> {
    actor: Seat,
    amount: Amount,
    targets: Targets,
    pub(super) last_power: u16,
    pub target: Target,
    pub source: DamageSource,
    pub(super) optional: bool,
    prevent_life_gain: bool,
    land_threshold: Option<(LandThreshold, Visit)>,
    pub(super) amass: Option<(super::amass::Amass, &'a str)>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Rule {
    pub(crate) targets: Targets,
    pub(crate) amount: Amount,
    pub(crate) amass: Option<super::amass::Amass>,
}

impl Rule {
    pub(super) fn pending<'a>(self, controller: Seat, source: &InPlay<'a>) -> Pending<'a> {
        let mut pending = Pending::new(controller, source, self.targets, self.amount);
        pending.amass = self.amass.map(|rule| (rule, source.card.edition));
        pending
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct LandThreshold {
    pub(crate) kind: BasicLandType,
    pub(crate) other_lands: u16,
}

impl LandThreshold {
    pub(super) fn has_enough(self, player: &Player, entering: Option<Visit>) -> bool {
        let minimum = usize::from(self.other_lands) + usize::from(entering.is_none());
        player
            .battlefield
            .iter()
            .filter(|b| {
                b.card.has_type(self.kind.name())
                    && entering.is_none_or(|visit| Visit::of(b) != Some(visit))
            })
            .take(minimum)
            .count()
            == minimum
    }
}

impl Pending<'_> {
    pub(super) fn any_target(actor: Seat, source: DamageSource, amount: u16) -> Self {
        Self::fixed(actor, source, Targets::ANY, amount)
    }
    pub(super) fn fixed(actor: Seat, source: DamageSource, targets: Targets, amount: u16) -> Self {
        Self {
            actor,
            source,
            targets,
            amount: Amount::Fixed(amount),
            last_power: 0,
            target: Target::None,
            optional: false,
            prevent_life_gain: false,
            land_threshold: None,
            amass: None,
        }
    }
    pub(super) fn new(actor: Seat, body: &InPlay, targets: Targets, amount: Amount) -> Self {
        Self {
            actor,
            amount,
            targets,
            last_power: body.power_toughness().map_or(0, |(p, _)| p),
            target: Target::None,
            source: DamageSource::permanent(actor, body),
            optional: false,
            prevent_life_gain: false,
            land_threshold: None,
            amass: None,
        }
    }
    pub(super) fn with_optional_choice(mut self, optional: bool) -> Self {
        self.optional = optional;
        self
    }

    pub(super) fn with_life_gain_restriction(mut self, prevent_life_gain: bool) -> Self {
        self.prevent_life_gain = prevent_life_gain;
        self
    }

    pub(super) fn with_land_threshold(
        mut self,
        threshold: Option<LandThreshold>,
        entering: &InPlay,
    ) -> Self {
        self.land_threshold = threshold.map(|rule| (rule, Visit::of(entering).unwrap()));
        self
    }

    pub(super) fn accepts_resolution(self, game: &Game, choice: super::ResolutionChoice) -> bool {
        if let Some((threshold, entering)) = self.land_threshold
            && !threshold.has_enough(game.player(self.actor), Some(entering))
        {
            return false;
        }
        !self.optional
            || match choice {
                super::ResolutionChoice::OptionalPermanentTrigger(choice) => choice,
                _ => match self.target {
                    Target::Player(seat)
                    | Target::Creature {
                        controller: seat, ..
                    } => !game.allied(self.actor, seat),
                    _ => false,
                },
            }
    }
    pub(super) fn entering_power(controller: Seat, body: &InPlay) -> Self {
        Self::new(controller, body, Targets::ANY, Amount::SourcePower)
    }
    pub(super) fn amount(self, g: &Game) -> u16 {
        match self.amount {
            Amount::Fixed(n) => n,
            Amount::SourcePower => self
                .source
                .battlefield_source(g)
                .map_or(self.last_power, |(_, b)| {
                    b.power_toughness().map_or(0, |(p, _)| p)
                }),
        }
    }
    pub(super) fn legal(self, g: &Game, t: Target) -> bool {
        self.targets.accepts(g, self.actor, t, self.source.visit())
            && self.source.legal_ability_target(g, t)
    }
    pub(super) fn choose(self, g: &Game) -> Option<Target> {
        let n = self.amount(g);
        let source = self.source.at_resolution(g);
        g.damage_targets(self.actor, source.colors)
            .filter(|&t| {
                self.targets.accepts(g, self.actor, t, source.visit())
                    && !g.protected_against(t, source.protection_source)
            })
            .max_by_key(|&t| match t {
                Target::Player(s) if !g.allied(s, self.actor) => {
                    let p = g.player(s);
                    if !p.life_total_frozen()
                        && !g.loss_prevented(s)
                        && g.life_loss_from_damage(s, u32::from(n)) >= i64::from(p.life)
                    {
                        (5, 0)
                    } else {
                        (2, 0)
                    }
                }
                Target::Creature { controller, id } => {
                    let b = g.permanent_by_ref(PermanentRef { controller, id }).unwrap();
                    if b.is_battle() && g.allied(controller, self.actor) {
                        return (if n >= b.defense_counters { 3 } else { 1 }, 0);
                    }
                    let value = crate::state_evaluator::creature(b)
                        .unwrap_or(i64::from(b.loyalty_counters));
                    let kills = b.power_toughness().is_some_and(|(_, t)| {
                        b.damage.saturating_add(u32::from(n)) >= u32::from(t)
                            && !b.has_indestructible()
                            && b.regeneration_shields() == 0
                    }) || b.is_planeswalker() && n >= b.loyalty_counters;
                    if !g.allied(controller, self.actor) {
                        (if kills { 4 } else { 1 }, value)
                    } else {
                        (if kills { -2 } else { -1 }, -value)
                    }
                }
                _ => (-3, 0),
            })
    }
}

impl<'a> Game<'a> {
    pub(super) fn resolve_targeted_damage(
        &mut self,
        pending: Pending<'a>,
        selection: super::ResolutionChoice<'_, '_>,
    ) -> Result<(), &'static str> {
        if !pending.legal(self, pending.target) || !pending.accepts_resolution(self, selection) {
            return Ok(());
        }
        let amount = pending.amount(self);
        if pending.prevent_life_gain {
            self.deal_damage_restricting_life_gain(
                pending.actor,
                pending.target,
                amount,
                pending.source,
            );
        } else {
            self.deal_damage(pending.target, amount, true, pending.source);
        }
        if let Some((amass, edition)) = pending.amass {
            self.amass(pending.actor, edition, amass, selection)?;
        }
        Ok(())
    }

    /// Set the target of the newly announced trigger before either player responds.
    pub fn choose_entry_damage_target(&mut self, target: Target) -> Result<(), &'static str> {
        self.choose_triggered_damage_target(target)
    }

    pub fn choose_triggered_damage_target(&mut self, target: Target) -> Result<(), &'static str> {
        let Some(&StackItem::EntryDamage(pending)) = self.stack.announced() else {
            return Err("expected a targeted damage trigger");
        };
        if !pending.legal(self, target) {
            return Err("invalid damage trigger target");
        }
        self.stack.revise_targets(|item| {
            let StackItem::EntryDamage(p) = item else {
                unreachable!()
            };
            p.target = target;
        });
        Ok(())
    }
}
