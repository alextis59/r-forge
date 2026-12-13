use super::{Card, CastCosts, CastFrom, Game, ManaCost, Phase, Player, Seat, SpellMana, Target};
use crate::mana::Color;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct EvokeCost {
    pub mana: ManaCost,
    pub life: u16,
    pub exile_color: Option<Color>,
}
impl EvokeCost {
    pub(crate) fn parse(text: &str) -> Result<Self, String> {
        if let Some(p) = text.strip_prefix("ExileFromHand<1/Card.") {
            let (color, description) = p
                .split_once("+Other/")
                .ok_or("unsupported evoke exile cost")?;
            if !description.ends_with('>') {
                return Err("unclosed evoke exile cost".into());
            }
            let color = match color {
                "White" => Color::White,
                "Blue" => Color::Blue,
                "Black" => Color::Black,
                "Red" => Color::Red,
                "Green" => Color::Green,
                _ => return Err("unknown evoke color".into()),
            };
            return Ok(Self {
                mana: ManaCost::ZERO,
                life: 0,
                exile_color: Some(color),
            });
        }
        let (mana, life) = if let Some((mana, amount)) = text.split_once(" PayLife<") {
            (
                mana,
                amount
                    .strip_suffix('>')
                    .and_then(|n| n.parse().ok())
                    .ok_or("invalid evoke life payment")?,
            )
        } else {
            (text, 0)
        };
        let mana: ManaCost = mana.parse()?;
        Ok(Self {
            mana,
            life,
            exile_color: None,
        })
    }

    fn eligible(self, card: &Card, spell: &Card) -> bool {
        card.game_id.is_some()
            && card.game_id != spell.game_id
            && self
                .exile_color
                .is_some_and(|color| card.colors & (1 << color as u8) != 0)
    }

    pub(super) fn payment(
        self,
        p: &Player,
        card: &Card,
        exile: Option<crate::game::card_identity::CardId>,
    ) -> Result<Option<usize>, &'static str> {
        if !p.can_pay_life(i32::from(self.life)) {
            return Err("cannot pay evoke life");
        }
        match (self.exile_color, exile) {
            (None, None) => Ok(None),
            (Some(_), Some(id)) => p
                .hand
                .iter()
                .position(|c| c.game_id == Some(id) && self.eligible(c, card))
                .map(Some)
                .ok_or("missing eligible card for evoke"),
            _ => Err("invalid exile payment for evoke"),
        }
    }
}

impl<'a> Game<'a> {
    pub(super) fn evoke_costs(&self, seat: Seat, card: &Card) -> Vec<SpellMana> {
        let Some(cost) = card.evoke_cost.as_deref() else {
            return Vec::new();
        };
        if cost.exile_color.is_none() {
            return vec![SpellMana::Evoke(None)];
        }
        self.player(seat)
            .hand
            .iter()
            .filter(|c| cost.eligible(c, card))
            .map(|c| SpellMana::Evoke(c.game_id))
            .collect()
    }
    pub(crate) fn evoke_plays(
        &self,
        seat: Seat,
        source: CastFrom,
        card: &Card,
    ) -> impl Iterator<Item = crate::duel::PriorityPlay> {
        self.evoke_costs(seat, card)
            .into_iter()
            .filter_map(move |mana| {
                let SpellMana::Evoke(exile) = mana else {
                    return None;
                };
                self.payment_for_cast(
                    seat,
                    source,
                    Target::None,
                    CastCosts {
                        mana,
                        ..Default::default()
                    },
                )
                .ok()?;
                Some(crate::duel::PriorityPlay::Evoke { source, exile })
            })
    }

    fn meets_evoke_requirements(&self, seat: Seat, card: &Card) -> bool {
        use crate::ability::svar;
        let has_board = |valid: &str, count: usize| {
            crate::spell_script::board_ability::filter(valid).is_ok_and(|rule| {
                [seat, seat.opponent()]
                    .into_iter()
                    .flat_map(|side| {
                        self.player(side)
                            .battlefield
                            .iter()
                            .filter(move |b| rule.matches(b, side, seat, None, self.turn))
                    })
                    .take(count)
                    .count()
                    == count
            })
        };
        if let Some(valid) =
            svar(card.script, "NeedsToPlayEvoked").or_else(|| svar(card.script, "NeedsToPlay"))
            && !has_board(valid, 1)
        {
            return false;
        }
        let Some(test) = svar(card.script, "NeedsToPlayEvokedVar")
            .or_else(|| svar(card.script, "NeedsToPlayVar"))
        else {
            return true;
        };
        let Some((variable, minimum)) = test
            .split_once(" GE")
            .and_then(|(v, n)| Some((v, n.parse::<usize>().ok()?)))
        else {
            return false;
        };
        match svar(card.script, variable) {
            Some(expr) if expr.starts_with("Count$Valid ") => {
                has_board(&expr["Count$Valid ".len()..], minimum)
            }
            Some("Count$ValidGraveyard Card.OppCtrl") => {
                self.player(seat.opponent()).graveyard.len() >= minimum
            }
            Some(expr) if expr.starts_with("Count$ValidGraveyard Creature.YouCtrl+powerLE") => {
                let max =
                    expr["Count$ValidGraveyard Creature.YouCtrl+powerLE".len()..].parse::<i32>();
                max.is_ok_and(|max| {
                    let creatures = self.player(seat).graveyard.iter().filter(|card| {
                        if let super::Permanent::Creature { power, .. } = card.permanent {
                            i32::from(power) <= max
                        } else {
                            false
                        }
                    });
                    creatures.take(minimum).count() == minimum
                })
            }
            _ => false,
        }
    }

    pub(crate) fn heuristic_evoke(
        &self,
        seat: Seat,
        source: CastFrom,
        card: &Card<'a>,
    ) -> Option<crate::duel::PriorityPlay> {
        if card.ai_never_cast
            || !self.meets_evoke_requirements(seat, card)
            || !self.heuristic_creature_in_main(seat, card)
        {
            return None;
        }
        let p = self.player(seat);
        self.evoke_plays(seat, source, card).find(|play| {
            let crate::duel::PriorityPlay::Evoke { exile, .. } = play else {
                return false;
            };
            exile.is_none_or(|id| {
                p.hand
                    .iter()
                    .any(|c| c.game_id == Some(id) && !p.deck_plan.protects_from_discard(c))
            })
        })
    }

    pub(crate) fn preferred_evoke(&self, seat: Seat) -> Option<crate::duel::PriorityPlay> {
        if seat != self.active || !matches!(self.phase, Phase::Main1 | Phase::Main2) {
            return None;
        }
        self.alternative_cast_sources(seat).find_map(|source| {
            let card = source.card_in(self, seat)?;
            if card.evoke_cost.is_none()
                || self.ai_failed_to_cast(source)
                || self
                    .payment_for_cast(seat, source, Target::None, CastCosts::default())
                    .is_ok()
            {
                return None;
            }
            let play = self.heuristic_evoke(seat, source, card)?;
            let crate::duel::PriorityPlay::Evoke { exile, .. } = play else {
                return None;
            };
            let mut copy = self.sample_hidden_for(seat, self.search_seed());
            copy.cast_from_with_mana(seat, source, Target::None, 0, SpellMana::Evoke(exile))
                .ok()?;
            copy.resolve_stack().ok()?;
            (crate::duel::position_value(&copy, seat) > crate::duel::position_value(self, seat))
                .then_some(play)
        })
    }
}
