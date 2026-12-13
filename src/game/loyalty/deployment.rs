use super::{DamageSource, Effect, Game, InPlay, Pending, Seat, StackItem, Target, Visit};
use crate::game::{ResolutionChoice, counters::EntryOrigin};

impl Game<'_> {
    /// Forge scores the printed mana value plus one for each permanent, then subtracts X.
    /// Only a new mana-value threshold can make a larger X improve that score.
    pub(super) fn preferred_color_exile_x(&self, seat: Seat, host: &InPlay) -> Option<u16> {
        let opponent = seat.opponent();
        let mut thresholds = std::collections::BTreeMap::<u16, (i64, Vec<&InPlay>)>::new();
        for controller in [seat, opponent] {
            for b in &self.player(controller).battlefield {
                let value = b.card.printed_mana_value();
                if b.card.colors == 0 || value >= u32::from(host.loyalty_counters) {
                    continue;
                }
                let (net, opponents) = thresholds.entry(value as u16).or_default();
                let worth = i64::from(value) + 1;
                if controller == opponent {
                    *net += worth;
                    opponents.push(b);
                } else {
                    *net -= worth;
                }
            }
        }
        let (mut net, mut best, mut choice) = (0, 0, None);
        let mut theirs = Vec::new();
        for (x, (change, mut more)) in thresholds {
            net += change;
            theirs.append(&mut more);
            if net - i64::from(x) > best {
                best = net - i64::from(x);
                choice = Some((
                    x,
                    if theirs.len() == 1 {
                        Some(theirs[0])
                    } else {
                        None
                    },
                ));
            }
        }
        let (x, single) = choice?;
        if let Some(b) = single {
            let target = Target::Creature {
                controller: opponent,
                id: b.id,
            };
            let source = DamageSource::permanent(seat, host);
            if source.legal_ability_target(self, target)
                && (b.is_planeswalker() || b.power_toughness().is_some())
                && crate::ability::svar(b.card.script, "SacMe").is_none()
            {
                let visit = Visit::of(b)?;
                let mut next = self.clone();
                next.deal_damage(target, 3, true, source);
                next.check_losses();
                // The +2 already removes this sole opposing permanent. Save the loyalty.
                visit.find(&next)?;
            }
        }
        Some(x)
    }

    /// Choose indices in the hand as it stands after the ultimate's draws.
    pub fn resolve_loyalty_hand_permanents(
        &mut self,
        choose: impl Fn(&[crate::game::Card<'_>], usize) -> Vec<usize>,
    ) -> Result<(), &'static str> {
        if !matches!(
            self.stack.last(),
            Some(StackItem::Loyalty(Pending {
                effect: Effect::GainDrawDeploy { .. },
                ..
            }))
        ) {
            return Err("expected a loyalty ability deploying cards from hand");
        }
        let mut next = self.clone();
        next.resolve_top_choices(ResolutionChoice::HandPermanents(&choose), None)?;
        self.commit_game_copy(next);
        Ok(())
    }

    pub(super) fn deploy_hand_permanents(
        &mut self,
        seat: Seat,
        maximum: u16,
        choice: ResolutionChoice,
    ) -> Result<(), &'static str> {
        let p = self.player(seat);
        let mut selected = match choice {
            ResolutionChoice::HandPermanents(choose) => {
                let indices = choose(&p.hand, usize::from(maximum));
                if indices.len() > usize::from(maximum)
                    || indices.iter().enumerate().any(|(i, &n)| {
                        indices[..i].contains(&n)
                            || p.hand
                                .get(n)
                                .is_none_or(|c| !self.eligible_hand_permanent(seat, c, u32::MAX))
                    })
                {
                    return Err("choose distinct permanent cards from hand up to the maximum");
                }
                indices
            }
            ResolutionChoice::Auto => {
                let mut options: Vec<_> = p
                    .hand
                    .iter()
                    .enumerate()
                    .filter(|(_, c)| self.eligible_hand_permanent(seat, c, u32::MAX))
                    .collect();
                options.sort_by_key(|(_, c)| {
                    std::cmp::Reverse((
                        crate::state_evaluator::deploy_value(c),
                        c.printed_mana_value(),
                    ))
                });
                options
                    .into_iter()
                    .take(usize::from(maximum))
                    .map(|(i, _)| i)
                    .collect()
            }
            _ => return Err("expected cards from hand"),
        };
        selected.sort_unstable();
        let mut cards = [Vec::new(), Vec::new()];
        for i in selected.into_iter().rev() {
            cards[seat as usize].push(self.player_mut(seat).hand.remove(i));
        }
        cards[seat as usize].reverse();
        self.enter_simultaneously(cards, [EntryOrigin::Hand; 2], false);
        Ok(())
    }
}
