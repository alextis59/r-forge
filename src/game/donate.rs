//! Donate targets both a recipient and a permanent the caster currently controls.
use super::{
    Card, Effect, Game, Player, Seat, Target,
    depths::PermanentRef,
    spell_cost::{Amount, Caster, Spells},
};
use crate::mana::{Color, SacrificeCost};

impl Card<'_> {
    pub(crate) fn gift_recipient_rule(&self) -> Option<bool> {
        self.spell.iter().find_map(|e| match e {
            Effect::GiveControl { opponent_only } => Some(*opponent_only),
            _ => None,
        })
    }

    fn gift_priority(&self) -> Option<i32> {
        self.script
            .lines()
            .find_map(|line| line.strip_prefix("SVar:DonateMe:")?.trim().parse().ok())
    }

    fn blue_reduction(&self) -> usize {
        self.spell_cost_rules
            .iter()
            .filter(|r| {
                !r.increase
                    && r.caster != Caster::Opponent
                    && (r.spells == Spells::Any
                        || r.spells == Spells::Color(1 << Color::Blue as u8))
            })
            .map(|r| match r.amount {
                Amount::Fixed(n) => usize::from(n),
                _ => 1,
            })
            .sum()
    }

    pub fn discoverable_cost_reducer(&self) -> bool {
        if self.is_land() || self.spell_cost_rules.is_empty() {
            return false;
        }
        let h = self.ai_hints();
        (h.ai || h.random)
            && self
                .spell_cost_rules
                .iter()
                .any(|r| !r.increase && r.caster != Caster::Opponent)
    }
}

impl Player<'_> {
    /// Count reusable battlefield sources even if they are currently tapped or summoning sick.
    pub fn next_turn_mana_sources(&self) -> impl Iterator<Item = &super::InPlay<'_>> {
        self.battlefield.iter().filter(|b| {
            b.card
                .mana_abilities()
                .any(|a| a.sacrifice == SacrificeCost::None)
                || !b.card.mana_filters.is_empty()
                || b.card.dynamic_mana.is_some()
        })
    }

    pub fn donate_cast_problem(&self, card: &Card) -> Option<&'static str> {
        if let Some(preference) = card.partner_cast_preference {
            let param = |name| crate::ability::field(preference, name);
            let number = |name| param(name).and_then(|v| v.parse::<usize>().ok());
            if param("AlwaysCastIfLifeBelow")
                .and_then(|v| v.parse::<i32>().ok())
                .is_some_and(|n| self.life < n)
            {
                return None;
            }
            if card.name == "Illusions of Grandeur"
                && self.hand.iter().any(|c| c.blue_reduction() > 0)
            {
                return Some("donate-setup-first");
            }
            if param("MustHaveInHand").is_some_and(|name| !self.hand.iter().any(|c| c.name == name))
                || number("MaxControlled").is_some_and(|n| {
                    self.battlefield
                        .iter()
                        .filter(|b| b.card.name == card.name)
                        .count()
                        >= n
                })
                || number("NumManaSourcesNextTurn").is_some_and(|n| {
                    let land = usize::from(self.hand.iter().any(Card::is_land));
                    let discount = if card.name == "Illusions of Grandeur" {
                        self.battlefield
                            .iter()
                            .map(|b| b.card.blue_reduction())
                            .sum::<usize>()
                            .min(2)
                    } else {
                        0
                    };
                    self.next_turn_mana_sources().count() + land + discount < n
                })
            {
                return Some("donate-combo-incomplete");
            }
        }
        if card.gift_recipient_rule() == Some(false)
            && !self
                .battlefield
                .iter()
                .any(|b| b.card.gift_priority().is_some())
        {
            return Some("donate-nothing-to-give");
        }
        None
    }
}

impl Game<'_> {
    pub(crate) fn gifted_removal_rank(&self, caster: Seat, controller: Seat, c: &Card) -> i32 {
        let p = self.player(controller);
        if c.name != "Illusions of Grandeur"
            || !c.gifted_to(caster, controller)
            || p.life_total_frozen()
            || self.loss_prevented(controller)
        {
            return 0;
        }
        if p.life <= 20 { 50_000 } else { 20_000 }
    }

    pub(super) fn gift_legality(&self, caster: Seat, card: &Card, target: Target) -> (bool, bool) {
        let Target::Gift {
            recipient,
            permanent,
        } = target
        else {
            return (false, false);
        };
        let player = !self.player(recipient).protected_until_next_turn
            && (recipient != caster || card.gift_recipient_rule() == Some(false));
        let body = permanent.controller == caster
            && self.permanent_by_ref(permanent).is_some_and(|b| {
                b.permanent_targetable_by_source(
                    caster,
                    permanent.controller,
                    super::protection::Source::spell(card, card.x_paid),
                )
            });
        (player, body)
    }

    pub(crate) fn gift_target(&self, caster: Seat, card: &Card) -> Option<Target> {
        self.player(caster)
            .battlefield
            .iter()
            .filter_map(|b| {
                let priority = b.card.gift_priority()?;
                let target = Target::Gift {
                    recipient: caster.opponent(),
                    permanent: PermanentRef {
                        controller: caster,
                        id: b.id,
                    },
                };
                (self.gift_legality(caster, card, target) == (true, true))
                    .then_some((priority, target))
            })
            .max_by_key(|&(priority, _)| priority)
            .map(|(_, t)| t)
    }
}
