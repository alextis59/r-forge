//! Ordering of approved spell abilities in the heuristic picker.
use crate::{
    ability::{field, front, svar},
    game::{Card, CastFrom, Game},
    mana::ManaCost,
};

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum CastRank {
    Spell {
        fuel: bool,
        early: bool,
        zero_mana: bool,
        free_spell: bool,
        score: i64,
    },
    Combo,
    Immediate,
}

impl CastRank {
    fn with_creature_evaluation(self, card: &Card) -> Self {
        let Self::Spell {
            fuel,
            early,
            zero_mana,
            free_spell,
            score,
        } = self
        else {
            return self;
        };
        let eval = crate::state_evaluator::creature_score(card, None).unwrap_or(0)
            - 5 * i64::from(card.printed_mana_value());
        let bonus = (eval as f32 / (10.5 + score.abs() as f32) + 0.5).floor() as i64;
        Self::Spell {
            fuel,
            early,
            zero_mana,
            free_spell,
            score: score + bonus,
        }
    }

    pub(super) fn spell(game: &Game, source: CastFrom, card: &Card, fuel: bool) -> Self {
        Self::with_cost(
            game,
            source,
            card,
            source.mana_cost(card).unwrap_or_default(),
            fuel,
        )
    }

    pub(super) fn with_cost(
        game: &Game,
        source: CastFrom,
        card: &Card,
        cost: ManaCost,
        fuel: bool,
    ) -> Self {
        let p = game.player(game.active);
        // Forge sorts the abilities before announcing X or paying cost increases/reductions.
        let cmc = cost.remaining();
        let mut score = i64::from(cmc) + i64::from(card.has_type("Creature"));
        score -= 10 * i64::from(card.ai_hints().ai);
        score += svar(card.script, "AIPriorityModifier")
            .and_then(|v| v.parse::<i32>().ok())
            .map(i64::from)
            .unwrap_or(0);
        if matches!(source, CastFrom::Hand(_)) && p.hand.len() > 7 && !p.has_unlimited_hand() {
            score += p
                .hand
                .iter()
                .filter(|c| svar(c.script, "DiscardMe").is_none())
                .count()
                .saturating_sub(7) as i64;
        }
        if card.has_type("Equipment")
            && !p.battlefield.iter().any(|b| b.power_toughness().is_some())
        {
            score -= 9;
        }
        let spell = front(card.script)
            .filter_map(|line| line.strip_prefix("A:"))
            .find(|line| field(line, "SP").is_some());
        if let Some(line) = spell {
            score += 4 * i64::from(field(line, "SP") == Some("DestroyAll"));
            score += 9 * i64::from(field(line, "AILogic") == Some("ManaRitual"));
        }
        Self::Spell {
            fuel,
            early: spell.is_none_or(|line| field(line, "AIActivateLast").is_none()),
            zero_mana: cmc == 0,
            free_spell: svar(card.script, "FreeSpellAI").is_some(),
            score,
        }
    }
}

/// Forge sorts all abilities first, then reorders only the slots occupied by creature spells.
pub(super) fn sort_approved<T: Clone>(
    game: &Game,
    choices: &mut [(T, CastRank)],
    source: impl Fn(&T) -> CastFrom,
) {
    use std::cmp::Reverse;
    choices.sort_by_key(|(_, rank)| Reverse(*rank));
    if choices.len() < 2 {
        return;
    }
    let mut creatures = Vec::new();
    for (slot, (action, rank)) in choices.iter().enumerate() {
        let Some(card) = source(action).card_in(game, game.active) else {
            continue;
        };
        if card.has_type("Creature") && !matches!(rank, CastRank::Immediate | CastRank::Combo) {
            creatures.push((slot, rank.with_creature_evaluation(card)));
        }
    }
    if creatures.len() < 2 {
        return;
    }
    let slots: Vec<_> = creatures.iter().map(|(slot, _)| *slot).collect();
    creatures.sort_by_key(|(_, rank)| Reverse(*rank));
    let ordered: Vec<_> = creatures
        .into_iter()
        .map(|(slot, _)| choices[slot].clone())
        .collect();
    for (slot, choice) in slots.into_iter().zip(ordered) {
        choices[slot] = choice;
    }
}
