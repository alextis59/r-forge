//! Mana-producing activations that use the stack. Their library costs are paid on announcement.
use super::{
    Color, Destination, Game, ManaCost, Outcome, PaymentPlan, Restrictions, Seat, StackItem,
};
use crate::mana::ManaOutput;
use std::sync::Arc;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LibraryMana {
    pub fee: ManaCost,
    pub output: Production,
    pub mill: u16,
    pub draw: u16,
    pub sacrifice: bool,
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Production {
    Printed(ManaOutput),
    MilledSymbols,
    Parley,
}
#[derive(Clone, Debug)]
pub(super) struct Pending {
    seat: Seat,
    rule: Arc<LibraryMana>,
    snow: bool,
    milled_symbols: Vec<u8>,
}
impl Game<'_> {
    fn library_mana_payment(
        &self,
        seat: Seat,
        source: u64,
    ) -> Result<(usize, PaymentPlan), &'static str> {
        if self.outcome != Outcome::InProgress {
            return Err("game over");
        }
        let p = self.player(seat);
        let i = p
            .battlefield
            .iter()
            .position(|b| {
                b.id == source && self.nonmana_activation_allowed(&b.card) && b.can_pay_tap_cost()
            })
            .ok_or("unavailable mana source")?;
        let rule = p.battlefield[i]
            .card
            .library_mana
            .as_ref()
            .ok_or("missing library-moving mana activation")?;
        if rule.sacrifice && !p.battlefield[i].can_be_sacrificed() {
            return Err("the mana source cannot be sacrificed");
        }
        if p.library.len() < usize::from(rule.mill) {
            return Err("not enough cards to mill for the cost");
        }
        let plan = p
            .pay_source_ability(source, rule.fee, 0, Restrictions::exclude(&[i]))
            .ok_or("cannot pay activation cost")?;
        Ok((i, plan))
    }
    pub fn activate_library_mana(&mut self, seat: Seat, source: u64) -> Result<(), &'static str> {
        let (i, plan) = self.library_mana_payment(seat, source)?;
        let body = &self.player(seat).battlefield[i];
        let rule = body.card.library_mana.clone().unwrap();
        let snow = body.card.has_type("Snow");
        let milled_symbols = if rule.output == Production::MilledSymbols {
            self.player(seat)
                .library
                .iter()
                .rev()
                .take(usize::from(rule.mill))
                .flat_map(|c| c.cost.colored_symbols())
                .collect()
        } else {
            Vec::new()
        };
        self.players[seat as usize].battlefield[i].set_tapped(true, &mut self.events);
        self.stack.activate(
            seat,
            StackItem::LibraryMana(Pending {
                seat,
                rule: rule.clone(),
                snow,
                milled_symbols,
            }),
        );
        self.spend_mana_sources(seat, plan);
        if rule.mill > 0 {
            self.mill(seat, usize::from(rule.mill));
        }
        if rule.sacrifice {
            let board = &mut self.player_mut(seat).battlefield;
            let index = board
                .iter()
                .position(|b| b.id == source)
                .expect("source excluded from payment");
            let body = board.remove(index);
            self.leave_battlefield(seat, body, Destination::Graveyard);
        }
        self.check_losses();
        Ok(())
    }
    /// For Charmed Pendant, select one legal color for each colored symbol in Forge shard order.
    pub fn resolve_library_mana(&mut self, colors: &[Color]) -> Result<(), &'static str> {
        let Some(StackItem::LibraryMana(pending)) = self.stack.last() else {
            return Err("expected mana-producing activation");
        };
        let units: Vec<_> = colors.iter().map(|&c| 1 << c as u8).collect();
        let valid = match &pending.rule.output {
            Production::Printed(output) => output.permits(&units),
            Production::MilledSymbols => {
                pending.milled_symbols.len() == units.len()
                    && pending
                        .milled_symbols
                        .iter()
                        .zip(&units)
                        .all(|(mask, c)| mask & c != 0)
            }
            Production::Parley => units == vec![1 << Color::Green as u8; self.parley_nonlands()],
        };
        if !valid {
            return Err("invalid mana output");
        }
        let Some(StackItem::LibraryMana(pending)) = self.stack.pop() else {
            unreachable!()
        };
        self.finish_library_mana(pending, Some(units));
        self.check_losses();
        Ok(())
    }
    pub(super) fn finish_library_mana(&mut self, pending: Pending, units: Option<Vec<u8>>) {
        let parley = pending.rule.output == Production::Parley;
        let nonlands = if parley { self.parley_nonlands() } else { 0 };
        let units = units.unwrap_or_else(|| {
            if parley {
                return vec![1 << Color::Green as u8; nonlands];
            }
            let mut demand = [0usize; 6];
            for card in &self.player(pending.seat).hand {
                for (d, more) in demand.iter_mut().zip(card.cost.color_demand()) {
                    *d += more;
                }
            }
            if pending.rule.output == Production::MilledSymbols {
                return pending
                    .milled_symbols
                    .iter()
                    .map(|mask| {
                        let i = (0..5)
                            .filter(|i| mask & (1 << i) != 0)
                            .max_by_key(|&i| (demand[i], std::cmp::Reverse(i)))
                            .unwrap();
                        1 << i
                    })
                    .collect();
            }
            let Production::Printed(output) = &pending.rule.output else {
                unreachable!()
            };
            let mut best = (0usize, Vec::new());
            output.find::<()>(|units| {
                let score = units
                    .iter()
                    .map(|bit| demand[bit.trailing_zeros() as usize])
                    .sum();
                if best.1.is_empty() || score > best.0 {
                    best = (score, units.to_vec());
                }
                None
            });
            best.1
        });
        self.player_mut(pending.seat).mana_pool.extend(
            units
                .into_iter()
                .map(|c| u16::from(c) | if pending.snow { 64 } else { 0 }),
        );
        if parley {
            self.change_life_from_ability(pending.seat, nonlands as i32, pending.seat);
            let order = [self.active, self.active.opponent()];
            let shown = order.map(|seat| {
                self.player(seat)
                    .library
                    .last()
                    .map(|c| (c.game_id, c.name))
            });
            for (seat, card) in order.into_iter().zip(shown) {
                if let Some((_, name)) = card {
                    self.log_reveal(super::GameLogEntry::Revealed {
                        player: seat,
                        name: name.to_owned(),
                    });
                }
            }
            for (seat, card) in order.into_iter().zip(shown) {
                self.draw_cards(seat, 1);
                if let Some((Some(id), _)) = card {
                    let turn = self.turn;
                    if let Some(c) = self
                        .player_mut(seat)
                        .hand
                        .iter_mut()
                        .find(|c| c.game_id == Some(id))
                    {
                        c.seen_in_hand_by = Some((seat.opponent(), turn));
                    }
                }
            }
        } else {
            self.draw_cards(pending.seat, pending.rule.draw);
        }
    }
    fn parley_nonlands(&self) -> usize {
        self.players
            .iter()
            .filter(|p| p.library.last().is_some_and(|c| !c.is_land()))
            .count()
    }
    pub(crate) fn legal_library_mana(&self, seat: Seat) -> impl Iterator<Item = u64> + '_ {
        self.player(seat).battlefield.iter().filter_map(move |b| {
            (b.card.library_mana.is_some() && self.library_mana_payment(seat, b.id).is_ok())
                .then_some(b.id)
        })
    }
    pub(crate) fn preferred_library_mana(&self, seat: Seat) -> Option<u64> {
        let p = self.player(seat);
        self.legal_library_mana(seat).find(|&id| {
            let body = p.battlefield.iter().find(|b| b.id == id).unwrap();
            let rule = body.card.library_mana.as_ref().unwrap();
            if rule.output == Production::Parley {
                return !p.library.is_empty();
            }
            if rule.draw > 0 {
                return p.library.len() >= usize::from(rule.draw);
            }
            if p.hand.is_empty() {
                return false;
            }
            self.simulate_play(true, |g| g.activate_library_mana(seat, id))
                .is_ok_and(|next| {
                    p.hand.iter().filter(|c| !c.is_land()).any(|c| {
                        p.plan_spell_payment(c, c.cost, 0).is_none()
                            && next.player(seat).plan_spell_payment(c, c.cost, 0).is_some()
                    })
                })
        })
    }
}
