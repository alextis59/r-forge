use super::{
    Game, Seat, StackItem,
    control::Visit,
    counters::{Counters, Recipient},
    depths::PermanentRef,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Loot {
    pub draw: u16,
    pub discard: u16,
    pub stun: u16,
}
#[derive(Clone, Copy, Debug)]
pub(super) struct Entry {
    pub seat: Seat,
    pub source: Visit,
    pub colors: u8,
    pub rule: Loot,
}
#[derive(Clone, Debug)]
pub(super) struct Targets {
    entry: Entry,
    maximum: usize,
    pub(super) chosen: Vec<Visit>,
}

impl Game<'_> {
    fn legal_stun_target(&self, entry: Entry, target: PermanentRef) -> bool {
        let colors = entry.source.source_colors(self, entry.colors);
        self.permanent_by_ref(target).is_some_and(|b| {
            b.power_toughness().is_some()
                && b.permanent_targetable_from(entry.seat, target.controller, colors)
        })
    }

    pub(super) fn loot_and_stun(
        &mut self,
        entry: Entry,
        choose: impl FnOnce(&Self, usize) -> Vec<usize>,
    ) -> Result<(), &'static str> {
        let maximum = self.draw_then_discard(
            entry.seat,
            entry.rule.draw,
            entry.rule.discard,
            false,
            choose,
        )?;
        if maximum > 0 {
            let opponent = entry.seat.opponent();
            let mut candidates = self
                .player(opponent)
                .battlefield
                .iter()
                .filter(|b| {
                    self.legal_stun_target(
                        entry,
                        PermanentRef {
                            controller: opponent,
                            id: b.id,
                        },
                    )
                })
                .filter_map(|b| Some((crate::state_evaluator::creature(b)?, Visit::of(b)?)))
                .collect::<Vec<_>>();
            candidates.sort_by_key(|(score, _)| std::cmp::Reverse(*score));
            let chosen = candidates
                .into_iter()
                .take(maximum)
                .map(|(_, v)| v)
                .collect();
            self.pending_triggers[entry.seat as usize].push(StackItem::StunTargets(Targets {
                entry,
                maximum,
                chosen,
            }));
        }
        Ok(())
    }

    /// Choose zero through the number of nonland cards discarded for this reflexive trigger.
    pub fn choose_stun_targets(&mut self, chosen: &[PermanentRef]) -> Result<(), &'static str> {
        let Some(StackItem::StunTargets(reflexive)) = self.stack.announced() else {
            return Err("expected a stun trigger");
        };
        if chosen.len() > reflexive.maximum {
            return Err("too many stun targets");
        }
        let mut visits = Vec::new();
        for &r in chosen {
            if !self.legal_stun_target(reflexive.entry, r) {
                return Err("illegal stun target");
            }
            let visit = self
                .permanent_by_ref(r)
                .and_then(Visit::of)
                .ok_or("missing stun target")?;
            if visits.contains(&visit) {
                return Err("duplicate stun target");
            }
            visits.push(visit);
        }
        self.stack.revise_targets(|item| {
            let StackItem::StunTargets(reflexive) = item else {
                unreachable!()
            };
            reflexive.chosen = visits;
        });
        Ok(())
    }
    pub(super) fn resolve_stun_targets(&mut self, pending: Targets) {
        for visit in pending.chosen {
            let Some(r) = visit.find(self) else { continue };
            if !self.legal_stun_target(pending.entry, r) {
                continue;
            }
            let p = self.player(r.controller);
            let i = p.battlefield.iter().position(|b| b.id == r.id).unwrap();
            let amount = self
                .replace_counters(
                    r.controller,
                    Recipient::Card(&p.battlefield[i].card, Some(r.id)),
                    Counters {
                        stun: pending.entry.rule.stun,
                        ..Default::default()
                    },
                    true,
                )
                .stun;
            let b = &mut self.players[r.controller as usize].battlefield[i];
            b.set_tapped(true, &mut self.events);
            b.stun_counters = b.stun_counters.saturating_add(amount);
        }
    }
}
