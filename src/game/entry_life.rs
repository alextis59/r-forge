use super::{Card, CastFrom, Effect, Game, Permanent, Phase, Seat, Target};

impl Game<'_> {
    pub(super) fn pay_entry_life(&mut self, seat: Seat, card: &Card, cost: u16) -> bool {
        let p = self.player_mut(seat);
        let can_pay = p.can_pay_life(i32::from(cost));
        // An impossible explicit payment stays in the queue so with_entry_choices rolls back.
        let choice = p.entry_life_choices.pop_front_if(|pay| !*pay || can_pay);
        if can_pay && choice.unwrap_or_else(|| self.wants_entry_life_payment(seat, card, cost)) {
            self.change_life(seat, -i32::from(cost));
            true
        } else {
            false
        }
    }

    pub(super) fn wants_entry_life_payment(&self, seat: Seat, entering: &Card, cost: u16) -> bool {
        let p = self.player(seat);
        if p.life <= i32::from(cost) + 1 {
            return false;
        }
        let land_count = p.battlefield.iter().filter(|b| b.card.is_land()).count() + 1;
        let colors = |c: &Card| {
            c.mana_abilities()
                .chain(p.effective_mana(c))
                .fold(0, |mask, a| mask | a.colors)
                | c.mana_filters
                    .iter()
                    .fold(0, |mask, f| mask | p.mana_filter_output(f).colors())
        };
        let available = p
            .battlefield
            .iter()
            .filter(|b| !b.tapped)
            .fold(colors(entering), |m, b| m | colors(&b.card));
        let controls_creature = |player| {
            self.player(player)
                .battlefield
                .iter()
                .any(|b| b.card.has_type("Creature"))
        };
        p.hand.iter().enumerate().any(|(i, c)| {
            if !c.is_castable_spell()
                || c.printed_mana_value() as usize != land_count
                || !c.cost.payable_with_colors(available)
            {
                return false;
            }
            if c.spell.iter().any(|e| matches!(e, Effect::Counter(..))) {
                return true;
            }
            if c.ai_never_cast || !self.permits_spell(seat, c, CastFrom::Hand(i)) {
                return false;
            }
            let instant = c.has_type("Instant") || self.spell_has_flash(seat, c);
            if !(instant || self.main_with_priority_for(seat)) {
                return false;
            }
            if self.is_player_turn(seat)
                && matches!(
                    self.phase,
                    Phase::Upkeep | Phase::Draw | Phase::Main1 | Phase::Combat
                )
                && c.spell.iter().any(|e| matches!(e, Effect::MoveCreature(_)))
                && !controls_creature(seat)
            {
                return false;
            }
            if c.permanent != Permanent::Plain
                && self.phase == Phase::Main1
                && !c.keywords.haste
                && c.equipment.is_none()
                && c.anthems.is_empty()
                && !c.script.lines().any(|s| {
                    s.strip_prefix("SVar:PlayMain1:").is_some_and(|v| match v {
                        "ALWAYS" => true,
                        "OPPONENTCREATURES" => self.opponents(seat).any(controls_creature),
                        _ => controls_creature(seat),
                    })
                })
            {
                return false;
            }
            self.valid_target(seat, c, Target::None)
                || self.opponents(seat).any(|opponent| {
                    self.valid_target(seat, c, Target::Player(opponent))
                        || self.player(opponent).battlefield.iter().any(|b| {
                            c.prefers_ai_target(b, self.revolt(seat))
                                && self.valid_target(
                                    seat,
                                    c,
                                    Target::Creature {
                                        controller: opponent,
                                        id: b.id,
                                    },
                                )
                        })
                })
        })
    }
}
