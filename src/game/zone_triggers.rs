//! Static abilities filter the causes of zone-change triggers before additional instances are counted.
use super::{Game, InPlay, Seat, StatCounter, control::Visit, depths::PermanentRef};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct LifeChange<'a> {
    pub amount: i32,
    pub unless_controls: Option<&'a str>,
}

impl LifeChange<'_> {
    pub(super) fn resolve(self, game: &mut Game, seat: Seat) {
        if self.unless_controls.is_none_or(|ty| {
            !game
                .player(seat)
                .battlefield
                .iter()
                .any(|b| b.card.has_type(ty))
        }) {
            game.change_life_from_ability(seat, self.amount, seat);
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Event {
    Entry,
    Death,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Host {
    Any,
    ControlledPermanent,
    OpposingPermanent,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Rule<'a> {
    pub event: Event,
    pub disable: bool,
    pub host: Host,
    pub causes: &'a str,
}
impl Rule<'_> {
    fn applies_to(self, owner: Seat, controller: Seat, battlefield: bool) -> bool {
        match self.host {
            Host::Any => true,
            Host::ControlledPermanent => battlefield && owner == controller,
            Host::OpposingPermanent => battlefield && owner != controller,
        }
    }
    fn matches(self, owner: Seat, seat: Seat, cause: &InPlay) -> bool {
        self.causes.split(',').any(|clause| {
            let (ty, own) = clause
                .strip_suffix(".YouCtrl")
                .map_or((clause, false), |ty| (ty, true));
            (!own || seat == owner)
                && match ty {
                    "Permanent" => true,
                    "Creature" => cause.power_toughness().is_some(),
                    _ => cause.card.has_type(ty),
                }
        })
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct DeathTokens<'a> {
    pub effect: super::TokenEffect<'a>,
    pub(crate) subject: DeathTokenSubject<'a>,
    pub(crate) counter_amount: Option<super::characteristic_amount::Counter>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum DeathTokenSubject<'a> {
    This,
    ThisAndOtherControlled(&'a str),
    OpposingCreature,
    ControlledNontokenWithCounters,
}

impl DeathTokenSubject<'_> {
    fn nontoken_with_counters(body: &InPlay) -> bool {
        body.power_toughness().is_some() && !body.card.is_token && body.total_counter_count() > 0
    }

    pub(super) fn matches_source(self, body: &InPlay) -> bool {
        match self {
            Self::This | Self::ThisAndOtherControlled(_) => true,
            Self::OpposingCreature => false,
            Self::ControlledNontokenWithCounters => Self::nontoken_with_counters(body),
        }
    }

    pub(super) fn matches_other_controlled(self, body: &InPlay) -> bool {
        match self {
            Self::ThisAndOtherControlled(kind) => body.card.has_type(kind),
            Self::ControlledNontokenWithCounters => Self::nontoken_with_counters(body),
            _ => false,
        }
    }
}

impl<'a> DeathTokens<'a> {
    pub(super) fn on_death(
        self,
        controller: Seat,
        edition: &'a str,
        body: &InPlay,
    ) -> super::StackItem<'a> {
        if let Some(counter) = self.counter_amount {
            super::StackItem::CountedTokens(
                controller,
                edition,
                self.effect,
                counter.count(body) as usize,
            )
        } else {
            super::StackItem::Tokens(controller, edition, self.effect, 0)
        }
    }
}

#[derive(Default)]
pub(super) struct Modifiers<'a> {
    causes: Vec<(Seat, Rule<'a>)>,
    pub(super) sources: super::trigger_sources::Sources<'a>,
}
impl<'a> Game<'a> {
    pub(super) fn zone_trigger_modifiers(
        &self,
        event: Event,
        departing: &[(Seat, InPlay<'a>)],
    ) -> Modifiers<'a> {
        let mut rules = Vec::new();
        if self.players.iter().any(|p| p.seen_zone_trigger_rule) {
            for &seat in self.seats() {
                for b in self
                    .player(seat)
                    .battlefield
                    .iter()
                    .chain(departing.iter().filter(|(s, _)| *s == seat).map(|(_, b)| b))
                {
                    rules.extend(
                        b.card
                            .zone_trigger_rules
                            .iter()
                            .filter(|r| r.event == event)
                            .map(|&r| (seat, r)),
                    );
                }
            }
        }
        Modifiers {
            causes: rules,
            sources: self.source_trigger_modifiers(departing),
        }
    }
}
impl Modifiers<'_> {
    fn allowed(&self, host: Seat, battlefield: bool, seat: Seat, body: &InPlay) -> bool {
        !self.causes.iter().any(|&(owner, r)| {
            r.disable && r.applies_to(owner, host, battlefield) && r.matches(owner, seat, body)
        })
    }
    /// For ChangesZoneAll, disabling one cause does not change TriggerCount$Amount.
    pub(super) fn instances<'b, 'c: 'b>(
        &self,
        host: Seat,
        battlefield: bool,
        seat: Seat,
        causes: impl Iterator<Item = &'b InPlay<'c>> + Clone,
    ) -> usize {
        self.mixed_instances(host, battlefield, causes.map(|b| (seat, b)))
    }
    pub(super) fn mixed_instances<'b, 'c: 'b>(
        &self,
        host: Seat,
        battlefield: bool,
        causes: impl Iterator<Item = (Seat, &'b InPlay<'c>)> + Clone,
    ) -> usize {
        let allowed = causes.filter(|&(seat, b)| self.allowed(host, battlefield, seat, b));
        if allowed.clone().next().is_none() {
            return 0;
        }
        1 + self
            .causes
            .iter()
            .filter(|&&(owner, r)| {
                !r.disable
                    && r.applies_to(owner, host, battlefield)
                    && allowed.clone().any(|(seat, b)| r.matches(owner, seat, b))
            })
            .count()
    }
    pub(super) fn single(
        &self,
        host: Seat,
        battlefield: bool,
        seat: Seat,
        cause: &InPlay,
    ) -> usize {
        if self.causes.is_empty() {
            return 1;
        }
        self.instances(host, battlefield, seat, std::iter::once(cause))
    }

    pub(super) fn include_source(&self, count: usize, controller: Seat, source: &InPlay) -> usize {
        Self::with_source_count(count, self.sources.count(controller, source))
    }

    pub(super) fn with_source_count(count: usize, source_count: usize) -> usize {
        if count == 0 {
            0
        } else {
            count + source_count - 1
        }
    }

    pub(super) fn single_for(
        &self,
        controller: Seat,
        source: &InPlay,
        seat: Seat,
        cause: &InPlay,
    ) -> usize {
        self.include_source(
            self.single(controller, true, seat, cause),
            controller,
            source,
        )
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LandGraveyard {
    Draw(u16),
    GainLife(u16),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct GraveyardCounterRemoval {
    pub threshold: u16,
    pub amount: u16,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct GraveyardMoves {
    pub(super) lands: [bool; Seat::MAX],
    permanents: [Vec<Option<PermanentRef>>; Seat::MAX],
}

impl super::Card<'_> {
    pub(crate) fn on_land_graveyard(&self) -> Option<LandGraveyard> {
        self.land_graveyard_trigger.or(self
            .draw_on_land_graveyard
            .then_some(LandGraveyard::Draw(1)))
    }
}

impl Game<'_> {
    pub(super) fn queue_land_grave_triggers(&mut self, owner: Seat, copies: usize) {
        let triggers = self.players[owner as usize]
            .battlefield
            .iter()
            .filter_map(|b| b.card.on_land_graveyard())
            .flat_map(|effect| {
                std::iter::repeat_n(
                    match effect {
                        LandGraveyard::Draw(n) => super::StackItem::Draw(owner, n),
                        LandGraveyard::GainLife(n) => {
                            super::StackItem::ChangeLife(owner, i32::from(n))
                        }
                    },
                    copies,
                )
            });
        self.pending_triggers[owner as usize].extend(triggers);
    }
    pub(super) fn group_graveyard_moves<T>(&mut self, action: impl FnOnce(&mut Self) -> T) -> T {
        if self.graveyard_moves.is_some()
            || !self
                .players
                .iter()
                .any(|p| p.seen_land_graveyard_trigger || p.seen_owned_graveyard_counter_removal)
        {
            return action(self);
        }
        self.graveyard_moves = Some(GraveyardMoves::default());
        let result = action(self);
        let moves = self.graveyard_moves.take().unwrap();
        for &seat in self.seats() {
            if moves.lands[seat as usize] {
                self.queue_land_grave_triggers(seat, 1);
            }
            self.queue_owned_graveyard_counters(seat, &moves.permanents[seat as usize]);
        }
        result
    }

    pub(super) fn record_owned_permanent_graveyard_move(
        &mut self,
        owner: Seat,
        departed: Option<PermanentRef>,
    ) {
        if !self.player(owner).seen_owned_graveyard_counter_removal {
            return;
        }
        if let Some(moves) = &mut self.graveyard_moves {
            moves.permanents[owner as usize].push(departed);
        } else {
            self.queue_owned_graveyard_counters(owner, &[departed]);
        }
    }

    fn queue_owned_graveyard_counters(&mut self, owner: Seat, moved: &[Option<PermanentRef>]) {
        if moved.is_empty() {
            return;
        }
        // An any-origin ability uses the current battlefield, including for battlefield departures.
        let modifiers = self.zone_trigger_modifiers(Event::Death, &[]);
        let causes = self.graveyard_entries_this_turn().filter(|(seat, b)| {
            moved.contains(&Some(PermanentRef {
                controller: *seat,
                id: b.id,
            }))
        });
        let death_copies = modifiers.mixed_instances(owner, true, causes);
        let copies = death_copies.max(usize::from(moved.contains(&None)));
        let player = &self.players[owner as usize];
        let triggers = player.battlefield.iter().flat_map(|body| {
            let rule = body.card.remove_counters_on_owned_graveyard.filter(|rule| {
                !body.card.intrinsic_abilities_removed && body.minus_one_counters >= rule.threshold
            });
            let item = rule.zip(Visit::of(body)).map(|(rule, visit)| {
                let action =
                    super::StackItem::RemoveStatCounters(visit, StatCounter::Minus, rule.amount)
                        .with_permanent_source(body);
                std::iter::repeat_n(action, modifiers.include_source(copies, owner, body))
            });
            item.into_iter().flatten()
        });
        self.pending_triggers[owner as usize].extend(triggers);
    }
    /// Choose a land to sacrifice during upkeep, or decline and sacrifice the source.
    pub fn resolve_upkeep_land(&mut self, land: Option<u64>) -> Result<(), &'static str> {
        let Some(&super::StackItem::SacrificeUnlessLand(seat, source)) = self.stack.last() else {
            return Err("expected upkeep land sacrifice");
        };
        if land.is_some_and(|id| {
            !self
                .player(seat)
                .battlefield
                .iter()
                .any(|b| b.id == id && b.card.is_land())
        }) {
            return Err("choose a controlled land");
        }
        self.stack.pop();
        self.sacrifice_land_or_source(seat, source, land)?;
        self.check_losses();
        Ok(())
    }
    pub(super) fn sacrifice_land_or_source(
        &mut self,
        seat: Seat,
        source: u64,
        land: Option<u64>,
    ) -> Result<(), &'static str> {
        let id = land.unwrap_or(source);
        if self.player(seat).battlefield.iter().any(|b| b.id == id) {
            self.move_from_battlefield(seat, id, super::Destination::Graveyard)?;
        }
        Ok(())
    }
}
