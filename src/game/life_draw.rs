//! Forge's guard for drawing cards by paying life, including life-paid cycling.
use super::{Card, DrawAbility, DrawCount, Effect, Game, Player, Seat};
use crate::ai_lists::AiLists;

impl DrawAbility {
    pub(super) fn payment(
        self,
        player: &Player,
        source_index: usize,
    ) -> Option<super::PaymentPlan> {
        if self.threshold && player.graveyard.len() < 7
            || self.sacrifice && !player.battlefield[source_index].can_be_sacrificed()
        {
            return None;
        }
        let source = [source_index];
        player.pay_source_ability(
            player.battlefield[source_index].id,
            self.cost,
            0,
            super::Restrictions {
                no_tap: if self.tap { &source } else { &[] },
                no_sacrifice: if self.sacrifice { &source } else { &[] },
                ..Default::default()
            },
        )
    }
    pub(super) fn draw_count(self, player: &Player) -> usize {
        match self.cards {
            DrawCount::Fixed(n) => usize::from(n),
            DrawCount::ControlledColors => player.permanent_colors().count_ones() as usize,
        }
    }
}

fn role(c: &Card, name: &str) -> bool {
    AiLists::bundled().has(name, Some(c.name))
}

fn about_to_win_with_engine(p: &Player) -> bool {
    p.battlefield.iter().any(|b| {
        role(&b.card, "COMBO_ENGINE")
            && !b.has_end_step_cast_trigger()
            && !b
                .card
                .script
                .lines()
                .any(|l| l.starts_with("SVar:EndOfTurnLeavePlay:"))
            && b.power_toughness()
                .is_none_or(|(power, _)| power > 0 && !b.attack_forbidden())
    }) && p.hand.iter().any(|c| {
        !c.is_land()
            && (p.deck_plan.cheat_payoff(c.name)
                || (p.deck_plan.reanimator_key_card(c.name)
                    && c.reanimator_role() == super::reanimation_plan::Role::Target)
                || role(c, "BIG_TARGET")
                || role(c, "CHEAT_TARGET"))
    })
}

fn storm_deck(p: &Player) -> bool {
    let mut spells = 0;
    let (mut storm, mut fuel) = (0, 0);
    for c in p.deck_cards().filter(|c| !c.is_land() && !c.is_token) {
        spells += 1;
        if c.has_type("Creature") {
            continue;
        }
        if (c.keywords.storm || role(c, "STORM_PAYOFF"))
            && !c.spell.iter().any(|e| matches!(e, Effect::Counter(..)))
        {
            storm += 1;
        } else {
            let mv = c.printed_mana_value();
            let mana = c.mana_production().is_some()
                || c.hand_discard_mana.is_some()
                || c.spell.iter().any(|e| matches!(e, Effect::AddMana { .. }));
            let draw =
                c.draw_ability.is_some() || c.spell.iter().any(|e| matches!(e, Effect::Draw(_)));
            if (mv <= 2 && mana) || (mv <= 1 && draw) {
                fuel += 1;
            }
        }
    }
    spells >= 12 && storm >= 2 && fuel >= 8
}

impl Game<'_> {
    pub(super) fn life_draw_problem(
        &self,
        seat: Seat,
        pay: u16,
        cards: usize,
    ) -> Option<&'static str> {
        if pay == 0 || self.loss_prevented(seat) {
            return None;
        }
        let p = self.player(seat);
        let q = self.player(seat.opponent());
        let after = p.life.saturating_sub(i32::from(pay));
        let threat: i64 = q
            .battlefield
            .iter()
            .filter_map(|b| b.power_toughness())
            .map(|(power, _)| i64::from(power))
            .sum();
        let decks =
            !self.library_out_plan(seat).active() && p.library.len() < cards.saturating_add(3);
        let dangerous = after < 8
            || threat >= i64::from(after)
            || crate::duel::next_combat_danger(self, seat) > 0;
        if !decks && !dangerous {
            return None;
        }
        if p.library.len() <= 10 && after > 0 && self.has_doomsday_plan(seat) {
            return None;
        }
        (!self.win_likely_soon(seat)).then_some("life-draw-reckless")
    }
    pub fn win_likely_soon(&self, seat: Seat) -> bool {
        let p = self.player(seat);
        self.player(seat.opponent()).life > 0
            && !self.loss_prevented(seat.opponent())
            && (crate::duel::threatens_unblocked_win(self, seat) || about_to_win_with_engine(p))
            && !storm_deck(p)
    }
    pub fn draw_activation_problem(&self, seat: Seat, source: u64) -> Option<&'static str> {
        let p = self.player(seat);
        let a = p
            .battlefield
            .iter()
            .find(|b| b.id == source)?
            .card
            .draw_ability?;
        self.life_draw_problem(seat, a.life, a.draw_count(p))
    }
    pub fn willing_to_cycle(&self, seat: Seat, index: usize) -> bool {
        let p = self.player(seat);
        let safe_library = p.library.len() > 4 || super::doomsday::draws_through_pile(p, 1);
        safe_library
            && self.cycling_problem(seat, index).is_none()
            && self.can_cycle_hand_card(seat, index)
    }
    pub fn cycling_problem(&self, seat: Seat, index: usize) -> Option<&'static str> {
        let c = self.player(seat).hand.get(index)?;
        c.cycling?;
        if !self.nonmana_activation_allowed(c) {
            return Some("activation-prohibited");
        }
        self.doomsday_cast_problem(seat, c, true)
            .or_else(|| self.life_draw_problem(seat, c.cycling_life, 1))
    }
}
