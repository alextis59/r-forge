//! Targeted hand disruption with the caster's selection made at resolution.
use super::{Card, Effect, Game, Player, ResolutionChoice, Seat, StackItem, Target};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum HandFilter<'a> {
    Nonland { max_value: Option<u32> },
    NoncreatureNonland,
    Types(&'a str),
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RevealDiscard<'a> {
    pub filter: HandFilter<'a>,
    pub opponents_only: bool,
    pub(crate) required_mana: Option<crate::mana::ManaSpentCondition>,
}
impl HandFilter<'_> {
    pub fn eligible(self, c: &Card) -> bool {
        match self {
            HandFilter::Nonland { max_value } => {
                !c.is_land() && max_value.is_none_or(|mv| c.printed_mana_value() <= mv)
            }
            HandFilter::NoncreatureNonland => !c.is_land() && !c.has_type("Creature"),
            HandFilter::Types(list) => list.split(',').any(|t| match t {
                "Land.Basic" => c.is_land() && c.has_type("Basic"),
                "Creature.withFlying" => c.has_type("Creature") && c.keywords.flying,
                _ => c.has_type(t),
            }),
        }
    }

    pub(super) fn choose(self, p: &Player, self_target: bool) -> Option<usize> {
        p.hand
            .iter()
            .enumerate()
            .filter(|(_, c)| self.eligible(c))
            .max_by_key(|(i, c)| {
                let value = crate::state_evaluator::deploy_value(c);
                let preferred = if self_target
                    && c.reanimator_role() == super::reanimation_plan::Role::Target
                {
                    1000 + value
                } else if self_target {
                    -value
                } else {
                    value
                };
                (preferred, std::cmp::Reverse(*i))
            })
            .map(|(i, _)| i)
    }
}
impl RevealDiscard<'_> {
    pub(crate) fn reveals(self, spent: crate::mana::SpentMana) -> bool {
        self.required_mana
            .is_none_or(|condition| condition.matches(spent))
    }

    pub fn eligible(self, c: &Card) -> bool {
        self.filter.eligible(c)
    }
}
impl<'a> Card<'a> {
    pub(crate) fn reveal_discard(&self) -> Option<RevealDiscard<'a>> {
        self.spell.iter().find_map(|e| {
            if let Effect::RevealDiscard(rule) = e {
                Some(*rule)
            } else {
                None
            }
        })
    }
}
impl Game<'_> {
    pub fn reveal_discard_target(&self, caster: Seat, card: &Card) -> Option<Target> {
        let rule = card.reveal_discard()?;
        let p = self.player(caster);
        if !rule.opponents_only
            && p.wants_reanimator_self_discard()
            && p.hand.iter().any(|c| {
                c.reanimator_role() == super::reanimation_plan::Role::Target && rule.eligible(c)
            })
        {
            return Some(Target::Player(caster));
        }
        self.opponents(caster)
            .find(|&seat| self.legal_discard_target(seat) && !self.player(seat).hand.is_empty())
            .map(Target::Player)
    }
    pub fn resolve_revealed_discard(&mut self, choice: Option<usize>) -> Result<(), &'static str> {
        let (rule, seat) = match self.stack.last() {
            Some(StackItem::Spell(s)) => {
                let Target::Player(seat) = s.target else {
                    return Err("expected a player target");
                };
                (
                    s.card
                        .reveal_discard()
                        .filter(|rule| rule.reveals(s.card.cast_mana))
                        .ok_or("expected a revealed discard")?,
                    seat,
                )
            }
            Some(&StackItem::RevealDiscard { victim, rule, .. }) => (rule, victim),
            _ => return Err("expected a revealed discard"),
        };
        if self.player(seat).protected_until_next_turn {
            return self.resolve_top();
        }
        let hand = &self.player(seat).hand;
        let valid = match choice {
            Some(i) => hand.get(i).is_some_and(|c| rule.eligible(c)),
            None => !hand.iter().any(|c| rule.eligible(c)),
        };
        if !valid {
            return Err("choose one eligible card in the revealed hand");
        }
        self.resolve_top_choices(ResolutionChoice::RevealedDiscard(choice), None)
    }
    pub(super) fn revealed_discard(
        &mut self,
        caster: Seat,
        target: Seat,
        rule: RevealDiscard,
        selected: Option<Option<usize>>,
    ) -> Result<(), &'static str> {
        let viewer = if caster == target {
            target.opponent()
        } else {
            caster
        };
        self.reveal_hand(viewer, target);
        if let Some(index) =
            selected.unwrap_or_else(|| rule.filter.choose(self.player(target), target == caster))
        {
            self.discard_cards(target, 1, &[index])?;
        }
        Ok(())
    }

    pub(super) fn reveal_hand(&mut self, viewer: Seat, target: Seat) {
        self.priority_barrier("Information revealed");
        let turn = self.turn;
        let p = &mut self.players[target as usize];
        for c in &mut p.hand {
            c.seen_in_hand_by = Some((viewer, turn));
            c.revealed_in_hand = true;
            self.log.push(super::GameLogEntry::Revealed {
                player: target,
                name: c.name.into(),
            });
        }
    }
}
