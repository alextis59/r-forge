//! Activations that sacrifice a permanent of a specified type to grow the source.
use super::{
    Game, InPlay, ManaCost, Outcome, PaymentPlan, Restrictions, Seat, StackItem,
    depths::PermanentRef,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Ability<'a> {
    pub cost: ManaCost,
    pub selector: &'a str,
    pub count: u16,
    pub gain_life: u16,
}

impl Ability<'_> {
    fn accepts(&self, source: u64, victim: &InPlay) -> bool {
        victim.can_be_sacrificed()
            && self.selector.split(';').any(|clause| {
                let other = clause.strip_suffix(".Other");
                let ty = other.unwrap_or(clause);
                (other.is_none() || source != victim.id)
                    && (matches!(ty, "Permanent" | "Card") || victim.card.has_type(ty))
            })
    }
}

impl InPlay<'_> {
    pub(super) fn valuable_sacrifice(&self) -> bool {
        !self.card.is_token
            && !self.card.marked_for_sacrifice
            && !self.persist_sacrifice_preferred
            && crate::state_evaluator::creature(self).is_some_and(|v| v > 140)
    }
}

impl Game<'_> {
    pub fn set_sacrifice_preference(
        &mut self,
        victim: PermanentRef,
        preferred: bool,
    ) -> Result<(), &'static str> {
        let b = self
            .player_mut(victim.controller)
            .battlefield
            .iter_mut()
            .find(|b| b.id == victim.id)
            .ok_or("missing sacrifice candidate")?;
        b.persist_sacrifice_preferred = preferred;
        Ok(())
    }

    pub fn sacrifice_counter_problem(&self, seat: Seat, source: u64) -> Option<&'static str> {
        let board = &self.player(seat).battlefield;
        let rule = board
            .iter()
            .find(|b| b.id == source)?
            .card
            .sacrifice_counters
            .as_ref()?;
        let mut legal = board.iter().filter(|b| rule.accepts(source, b)).peekable();
        if legal.peek().is_none() {
            return Some("cost-unpayable");
        }
        legal
            .all(InPlay::valuable_sacrifice)
            .then_some("valuable-sacrifice")
    }

    fn sacrifice_counter_payment(
        &self,
        seat: Seat,
        source: u64,
        victim: u64,
    ) -> Option<PaymentPlan> {
        if self.outcome != Outcome::InProgress {
            return None;
        }
        let p = self.player(seat);
        let host = p
            .battlefield
            .iter()
            .find(|b| b.id == source && self.nonmana_activation_allowed(&b.card))?;
        let rule = host.card.sacrifice_counters.as_ref()?;
        let i = p
            .battlefield
            .iter()
            .position(|b| b.id == victim && rule.accepts(source, b))?;
        p.pay_source_ability(
            source,
            rule.cost,
            0,
            Restrictions {
                no_sacrifice: &[i],
                ..Default::default()
            },
        )
    }

    pub fn activate_sacrifice_counters(
        &mut self,
        seat: Seat,
        source: u64,
        victim: u64,
    ) -> Result<(), &'static str> {
        let plan = self
            .sacrifice_counter_payment(seat, source, victim)
            .ok_or("cannot pay for sacrifice counters")?;
        let rule = self
            .player(seat)
            .battlefield
            .iter()
            .find(|b| b.id == source)
            .unwrap()
            .card
            .sacrifice_counters
            .as_ref()
            .unwrap();
        let host = PermanentRef {
            controller: seat,
            id: source,
        };
        let item = StackItem::SacrificeForCounters {
            host,
            count: rule.count,
            activator: seat,
            gain_life: rule.gain_life,
        };
        self.stack.activate(seat, item);
        self.spend_mana_sources(seat, plan);
        self.sacrifice_permanent_id(seat, victim);
        self.check_losses();
        Ok(())
    }

    pub(crate) fn preferred_sacrifice_counters(&self, seat: Seat) -> Option<(u64, u64)> {
        let mut plays = self.sacrifice_counter_plays(seat).peekable();
        plays.peek()?;
        let score = |state: &Self| crate::duel::position_value(state, seat);
        let baseline = if self.stack_size() == 0 {
            score(self)
        } else {
            score(&self.simulate_play(true, |_| Ok(())).ok()?)
        };
        let mut best = baseline;
        let mut play = None;
        for (host, victim) in plays {
            let Ok(after) =
                self.simulate_play(true, |g| g.activate_sacrifice_counters(seat, host, victim))
            else {
                continue;
            };
            let value = score(&after);
            if value > best {
                best = value;
                play = Some((host, victim));
            }
        }
        play
    }

    pub(crate) fn sacrifice_counter_plays(
        &self,
        seat: Seat,
    ) -> impl Iterator<Item = (u64, u64)> + '_ {
        let p = self.player(seat);
        p.battlefield
            .iter()
            .filter(|b| b.card.sacrifice_counters.is_some())
            .flat_map(move |host| {
                let mut candidates: Vec<_> = p
                    .battlefield
                    .iter()
                    .filter_map(|b| {
                        let plan = self.sacrifice_counter_payment(seat, host.id, b.id)?;
                        self.approves_ability_payment(seat, &host.card, &plan)
                            .then_some((crate::state_evaluator::sacrifice_value(b), b.id))
                    })
                    .collect();
                candidates.sort_unstable();
                candidates.into_iter().map(move |(_, id)| (host.id, id))
            })
    }
}
