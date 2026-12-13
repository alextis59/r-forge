//! Activated counters that discard a card with the mana value of the targeted spell.
use super::{Card, Controller, Game, Outcome, Player, Seat, StackItem, Target};
use crate::duel::PriorityPlay;

fn is_key_card(p: &Player, c: &Card) -> bool {
    p.deck_plan.archetype == crate::opening_hand::Archetype::Ramp && c.printed_mana_value() >= 6
        || p.deck_plan.registered_piece(c.name)
        || p.commander_plan
            .as_ref()
            .is_some_and(|plan| plan.key_card(c.name))
}

fn spell_value(c: &Card, mv: u32) -> i64 {
    crate::state_evaluator::creature_score(c, None).unwrap_or_else(|| {
        if c.has_type("Instant") || c.has_type("Sorcery") {
            40 + 12 * i64::from(mv)
        } else {
            50 + 30 * i64::from(mv)
        }
    })
}

fn hand_value(p: &Player, c: &Card) -> i64 {
    if crate::ability::svar(c.script, "DiscardMe").is_some() {
        return 0;
    }
    let base = if c.is_land() {
        let lands = p.battlefield.iter().filter(|b| b.card.is_land()).count();
        let value = match lands {
            0..4 => 120,
            4..7 => 50,
            _ => 8,
        };
        if p.hand.iter().filter(|c| c.is_land()).take(2).count() > 1 {
            value / 2
        } else {
            value
        }
    } else {
        spell_value(c, c.printed_mana_value())
    };
    base + i64::from(crate::ability::svar(c.script, "DoNotDiscardIfAble").is_some()) * 100
        + i64::from(is_key_card(p, c)) * 150
}

fn threatens_board(spell: &super::Spell, seat: Seat, p: &Player) -> bool {
    use super::modal::ModeAction;
    let friendly_card = |t| {
        matches!(t, Target::Creature { controller, .. } if controller == seat)
            || matches!(t, Target::HandCard { controller, .. } if controller == seat)
            || matches!(t, Target::Graveyard { owner, .. } if owner == seat)
    };
    if spell.recipients().any(friendly_card) {
        return true;
    }
    let has_board = p
        .battlefield
        .iter()
        .filter(|b| b.power_toughness().is_some())
        .take(2)
        .count()
        == 2;
    if let Some(spec) = spell.card.modal.as_deref() {
        return spell.modes.iter().any(|choice| {
            let mode = &spec.modes[choice.index];
            let aimed = choice
                .targets
                .iter()
                .any(|(t, _)| *t == Target::Player(seat));
            mode.actions.iter().any(|a| match a {
                ModeAction::DamageCreatures(_) | ModeAction::DamageOpponents(_) => has_board,
                ModeAction::MappedDamage(_)
                | ModeAction::LoseLife(_)
                | ModeAction::Destroy { .. } => aimed,
                _ => false,
            })
        });
    }
    let script = spell.card.script;
    let mut rule = script
        .lines()
        .filter_map(|line| line.strip_prefix("A:"))
        .find(|a| crate::ability::field(a, "SP").is_some());
    let mut visited = Vec::new();
    let target_player = spell.recipients().any(|t| t == Target::Player(seat));
    while let Some(line) = rule {
        if visited.contains(&line) {
            break;
        }
        visited.push(line);
        let api = crate::ability::field(line, "SP").or_else(|| crate::ability::field(line, "DB"));
        if has_board
            && matches!(
                api,
                Some("DestroyAll" | "DamageAll" | "ChangeZoneAll" | "SacrificeAll" | "Sacrifice")
            )
            || target_player
                && crate::ability::field(line, "ValidTgts").is_some()
                && matches!(api, Some("DealDamage" | "LoseLife" | "Discard" | "Destroy"))
        {
            return true;
        }
        rule = crate::ability::field(line, "SubAbility")
            .and_then(|name| crate::ability::svar(script, name));
    }
    false
}

impl Game<'_> {
    pub fn targeted_spell_mana_value(&self, target: Target) -> Option<u32> {
        let Target::Spell(id) = target else {
            return None;
        };
        let c = &self.spell(id)?.card;
        Some(c.mana_value_on_stack())
    }

    pub fn choose_mv_discard(
        &self,
        seat: Seat,
        target: Target,
        count: usize,
        excluded: &[usize],
    ) -> Option<Vec<usize>> {
        let value = self.targeted_spell_mana_value(target)?;
        let p = self.player(seat);
        let mut choices: Vec<_> = p
            .hand
            .iter()
            .enumerate()
            .filter(|(i, c)| c.printed_mana_value() == value && !excluded.contains(i))
            .map(|(i, c)| (hand_value(p, c), i))
            .collect();
        if choices.len() < count {
            return None;
        }
        choices.sort_unstable();
        Some(choices.into_iter().take(count).map(|(_, i)| i).collect())
    }

    pub fn may_consider_discard_counter(&self, seat: Seat, host: &Card, discovery: bool) -> bool {
        if !self.nonmana_activation_allowed(host) {
            return false;
        }
        host.discard_counter.is_some_and(|rule| {
            !rule.guarded
                || self.player(seat).controller == Controller::Ai
                    && (discovery || is_key_card(self.player(seat), host))
        })
    }

    pub fn activate_discard_counter(
        &mut self,
        seat: Seat,
        source: u64,
        target: Target,
        discard: usize,
    ) -> Result<(), &'static str> {
        let p = self.player(seat);
        let mv = self
            .targeted_spell_mana_value(target)
            .ok_or("expected a spell on the stack")?;
        let index = p
            .battlefield
            .iter()
            .position(|b| {
                b.id == source
                    && self.nonmana_activation_allowed(&b.card)
                    && b.card.discard_counter.is_some()
            })
            .ok_or("cannot pay discard counter cost")?;
        if self.outcome != Outcome::InProgress
            || p.hand
                .get(discard)
                .is_none_or(|c| c.printed_mana_value() != mv)
        {
            return Err("cannot pay discard counter cost");
        }
        let Target::Spell(id) = target else {
            unreachable!()
        };
        let payment = p
            .pay_activation_surcharge(
                index,
                super::Restrictions {
                    protected_hand_card: Some(discard),
                    ..Default::default()
                },
            )
            .ok_or("cannot pay discard counter surcharge")?;
        let discard = discard - payment.exiles_before(discard);
        self.spend_mana_sources(seat, payment);
        self.stack.activate(seat, StackItem::Counter(id));
        let card = self.player_mut(seat).hand.remove(discard);
        self.discard_one(seat, card);
        self.stack_pending_triggers();
        self.check_losses();
        Ok(())
    }

    pub(crate) fn discard_counter_response(
        &self,
        seat: Seat,
        discovery: bool,
    ) -> Option<(PriorityPlay, super::card_identity::CardId)> {
        let StackItem::Spell(spell) = self.stack.last()? else {
            return None;
        };
        let target = Target::Spell(spell.id);
        let p = self.player(seat);
        if spell.caster == seat || !self.target_can_be_countered(target) {
            return None;
        }
        let source = p
            .battlefield
            .iter()
            .find(|b| self.may_consider_discard_counter(seat, &b.card, discovery))?;
        let discard = self
            .choose_mv_discard(seat, target, 1, &[])?
            .first()
            .copied()?;
        let threatened = threatens_board(spell, seat, p);
        let worth = spell_value(&spell.card, self.targeted_spell_mana_value(target)?)
            + i64::from(threatened) * 90;
        (worth >= hand_value(p, &p.hand[discard]) + 40).then_some((
            PriorityPlay::DiscardCounter {
                source: source.id,
                target,
                discard,
            },
            source.card.game_id?,
        ))
    }
}
