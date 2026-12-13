//! Effects that put cards from hand directly onto the battlefield.
use super::{Card, Effect, Game, ResolutionChoice, Seat, StackItem, counters::EntryOrigin};
use crate::{ability::field, ai_lists::AiLists, state_evaluator};

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) enum Role {
    #[default]
    Other,
    Enabler,
    Payoff,
}
impl Role {
    pub(crate) fn read(name: &str, types: &str, script: &str, mana_value: u32) -> Self {
        let has = |ty| types.split_whitespace().any(|t| t == ty);
        if has("Land") {
            return Self::Other;
        }
        let ai = AiLists::bundled();
        if ai.has("CHEAT_SPELL", Some(name))
            || !has("Creature")
                && script.contains("Battlefield")
                && super::dredge::has_linked_effect(script, true, |op, a| {
                    op == "ChangeZone"
                        && field(a, "Origin") == Some("Hand")
                        && field(a, "Destination") == Some("Battlefield")
                        && field(a, "ChangeType").is_some_and(|v| v.contains("Creature"))
                })
        {
            return Self::Enabler;
        }
        if has("Creature") && (mana_value >= 7 || ai.has("CHEAT_TARGET", Some(name))) {
            Self::Payoff
        } else {
            Self::Other
        }
    }
}
impl Card<'_> {
    pub(crate) fn cheat_role(&self) -> Role {
        self.opening.cheat.unwrap_or_else(|| {
            Role::read(
                self.name,
                self.types,
                self.script,
                self.printed_mana_value(),
            )
        })
    }
    fn show_eligible(&self) -> bool {
        !self.is_token
            && ["Artifact", "Creature", "Enchantment", "Land"]
                .iter()
                .any(|t| self.has_type(t))
    }
}
impl<'a> Game<'a> {
    fn working_copy(&self, seat: Seat, card: &Card) -> bool {
        self.player(seat).battlefield.iter().any(|b| {
            b.card.name == card.name
                && !std::ptr::eq(&b.card, card)
                && !self.end_sacrifices.contains(&(seat, b.id))
                && b.power_toughness()
                    .is_none_or(|(power, _)| power > 0 && !b.attack_forbidden())
        })
    }
    fn duplicate_piece(&self, seat: Seat, card: &Card) -> bool {
        self.duplicates_working_legend(seat, card)
            || (AiLists::bundled().has("COMBO_ENGINE", Some(card.name))
                || self.player(seat).deck_plan.cheat_payoff(card.name))
                && self.working_copy(seat, card)
    }
    pub(crate) fn cheat_value(&self, seat: Seat, c: &Card) -> Option<i64> {
        if c.is_land() || c.has_type("Land") {
            return Some(-1);
        }
        if self.duplicate_piece(seat, c) {
            return None;
        }
        let p = self.player(seat);
        let big = c.reanimator_role() == super::reanimation_plan::Role::Target;
        let payoff = p.deck_plan.cheat_payoff(c.name)
            || p.deck_plan.reanimator && big && p.deck_plan.reanimator_key_card(c.name);
        Some(state_evaluator::deploy_value(c) + 1000 * i64::from(payoff) + 300 * i64::from(big))
    }
    pub fn hand_entry_choice<'c>(
        &self,
        seat: Seat,
        options: impl IntoIterator<Item = &'c Card<'a>>,
    ) -> Option<usize>
    where
        'a: 'c,
    {
        options
            .into_iter()
            .enumerate()
            .filter(|(_, c)| c.show_eligible())
            .filter_map(|(i, c)| Some((i, self.cheat_value(seat, c)?)))
            .max_by_key(|(i, value)| (*value, std::cmp::Reverse(*i)))
            .map(|(i, _)| i)
    }
    pub fn cheat_cast_problem(&self, seat: Seat, card: &Card) -> Option<&'static str> {
        let p = self.player(seat);
        if card.spell.contains(&Effect::ShowAndTell)
            && !p.hand.iter().any(|c| {
                !std::ptr::eq(c, card)
                    && c.show_eligible()
                    && !c.has_type("Land")
                    && !self.duplicate_piece(seat, c)
            })
        {
            return Some("cheat-redundant");
        }
        if !card.has_type("Land")
            && AiLists::bundled().has("COMBO_ENGINE", Some(card.name))
            && self.working_copy(seat, card)
        {
            return Some("duplicate-engine");
        }
        None
    }
    pub fn cheat_progress(&self, seat: Seat) -> i64 {
        let p = self.player(seat);
        if !p.deck_plan.cheat_fatty {
            return 0;
        }
        let lands = p.battlefield.iter().filter(|b| b.card.is_land()).count();
        let enabler = p
            .battlefield
            .iter()
            .any(|b| p.deck_plan.cheat_enabler(b.card.name))
            || p.hand.iter().any(|c| {
                p.deck_plan.cheat_enabler(c.name) && c.printed_mana_value() as usize <= lands + 1
            });
        let payoff = p
            .hand
            .iter()
            .any(|c| p.deck_plan.cheat_payoff(c.name) && !self.duplicate_piece(seat, c));
        match (enabler, payoff) {
            (true, true) => 150,
            (false, false) => 0,
            _ => 20,
        }
    }
    pub fn resolve_show_and_tell(
        &mut self,
        indices: [Option<usize>; 2],
    ) -> Result<(), &'static str> {
        if !matches!(self.stack.last(),Some(StackItem::Spell(s)) if s.card.spell.contains(&Effect::ShowAndTell))
        {
            return Err("expected a hand entry spell");
        }
        for (seat, index) in [Seat::One, Seat::Two].into_iter().zip(indices) {
            if let Some(i) = index
                && !self
                    .player(seat)
                    .hand
                    .get(i)
                    .is_some_and(Card::show_eligible)
            {
                return Err("choose an artifact, creature, enchantment or land card");
            }
        }
        self.resolve_top_choices(ResolutionChoice::ShowAndTell(indices), None)
    }
    pub(super) fn show_and_tell(&mut self, chosen: Option<[Option<usize>; 2]>) {
        let seats = [Seat::One, Seat::Two];
        let indices = chosen
            .unwrap_or_else(|| seats.map(|s| self.hand_entry_choice(s, &self.player(s).hand)));
        let cards = seats.map(|s| {
            indices[s as usize]
                .filter(|&i| self.can_enter_attached(s, &self.player(s).hand[i]))
                .map(|i| self.player_mut(s).hand.remove(i))
                .into_iter()
                .collect()
        });
        self.enter_simultaneously(cards, [EntryOrigin::Hand; 2], false);
    }
}
