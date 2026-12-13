//! Forge's simulation score for the currently supported battlefield characteristics.
use crate::{
    duel::PositionScore,
    game::{Card, Game, InPlay, Phase, Player, Seat},
    mana_sources::{Source, analyze},
};

fn mana_abilities(player: &Player, card: &Card) -> impl Iterator<Item = (u8, i64)> {
    use crate::mana::DynamicMana;
    // GameStateEvaluator reads AbilityManaPart.mana and amountOfManaGenerated.
    // These can differ from the mana that activation can actually produce.
    let primary = match card.dynamic_mana {
        Some(DynamicMana::OpposingLandColors | DynamicMana::ControlledLandManaTypes) => {
            Some((0, 1))
        } // the printed part is "1"
        Some(DynamicMana::CommanderIdentity) => Some((player.commander_color_identity(), 1)),
        Some(DynamicMana::LandDrop { before, after }) => Some((
            before | after,
            i64::from(player.lands_played_this_turn == 0),
        )),
        _ => player
            .effective_mana(card)
            .map(|a| (a.colors & 63, i64::from(a.amount))),
    };
    primary.into_iter().chain(
        card.additional_mana_abilities()
            .map(|a| (a.colors & 63, i64::from(a.amount))),
    )
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ManaDemand {
    max_cost: i64,
    pips: [i64; 6],
}
impl ManaDemand {
    pub(crate) fn read<'c, 'a: 'c>(cards: impl Iterator<Item = &'c Card<'a>>) -> Self {
        let mut max_cost = 0;
        let mut pips = [0i64; 6];
        for c in cards.filter(|c| !c.is_land() && !c.is_token) {
            max_cost = max_cost.max(i64::from(c.printed_mana_value()));
            let mut counts = [0i64; 6];
            for symbol in c
                .script
                .lines()
                .find_map(|s| s.strip_prefix("ManaCost:"))
                .unwrap_or("")
                .bytes()
            {
                if let Some(i) = b"WUBRGC".iter().position(|&c| c == symbol) {
                    counts[i] += 1;
                }
            }
            for (max, count) in pips.iter_mut().zip(counts) {
                *max = (*max).max(count);
            }
        }
        Self { max_cost, pips }
    }
}

// Counts are per ability, since two different mana abilities can contribute the same color.
fn mana_score(player: &Player, include_phased: bool, demand: ManaDemand) -> i64 {
    let ManaDemand { max_cost, pips } = demand;
    let board: Vec<_> = player
        .battlefield
        .iter()
        .chain(
            player
                .normally_returning_permanents()
                .filter(|_| include_phased),
        )
        .collect();
    let locked = if board
        .iter()
        .any(|b| b.card.mana_filters.iter().any(|f| f.fee.remaining() > 0))
    {
        let sources = board
            .iter()
            .map(|b| {
                Source::parse_on_board(
                    b.card.script,
                    player.commander_color_identity(),
                    Some((player, &b.card)),
                )
                .unwrap_or_default()
            })
            .collect::<Vec<_>>();
        analyze(&sources, true).locked
    } else {
        Vec::new()
    };
    let mut total = 0;
    let mut counts = [0i64; 6];
    for (index, body) in board.into_iter().enumerate() {
        let mut most = 0;
        let mut add = |colors, net| {
            most = most.max(net);
            for (i, n) in counts.iter_mut().enumerate() {
                if colors & (1u8 << i) != 0 {
                    *n += 1;
                }
            }
        };
        for (mask, output) in mana_abilities(player, &body.card) {
            add(mask, output);
        }
        let free = mana_abilities(player, &body.card).count();
        for (j, f) in body.card.mana_filters.iter().enumerate() {
            if !locked.contains(&(index, free + j)) {
                let output = player.mana_filter_output(f);
                add(
                    output.colors(),
                    output.amount() as i64 - i64::from(f.fee.remaining()),
                );
            }
        }
        total += most;
    }
    let colors = counts
        .into_iter()
        .zip(pips)
        .map(|(have, need)| have.min(need))
        .sum::<i64>();
    100 * (colors + total.min(max_cost)) + 5 * (total - max_cost).max(0)
}

pub fn land_value(player: &Player, card: &Card) -> i64 {
    let mut max = 0;
    let mut colors = 0u8;
    let mut other_colors = 0u8;
    let mut rainbow = false;
    for (mask, amount) in mana_abilities(player, card).chain(card.mana_filters.iter().map(|f| {
        let output = player.mana_filter_output(f);
        (
            output.colors(),
            output.amount() as i64 - i64::from(f.fee.remaining()),
        )
    })) {
        colors |= mask;
        if mask == crate::mana::COLORS {
            rainbow = true;
        } else {
            other_colors |= mask;
        }
        max = max.max(amount);
    }
    // AbilityManaPart.mana yields the empty string for that land. Java counts
    // it once in the land's distinct outputs, but it never satisfies a color pip.
    let noncolor_part = matches!(
        card.dynamic_mana,
        Some(
            crate::mana::DynamicMana::OpposingLandColors
                | crate::mana::DynamicMana::ControlledLandManaTypes
        )
    ) || card.dynamic_mana == Some(crate::mana::DynamicMana::CommanderIdentity)
        && player.commander_color_identity() == 0;
    let mut value = 3 + 100 * max + 50 * i64::from(card.granted_land_copy_abilities);
    // Morph supplies two non-mana abilities, casting the face-down spell and turning it up.
    value += 50 * i64::from(card.morph.is_some());
    value += 6
        * (i64::from(card.keywords.flying)
            + i64::from(card.keywords.vigilance)
            + i64::from(card.keywords.hexproof));
    let mut printed_any = false;
    for line in card.script.lines() {
        // Forge includes hand, graveyard and face-down activated abilities when
        // valuing the land, even though it currently occupies the battlefield.
        if line.strip_prefix("K:").is_some_and(|kw| {
            matches!(
                kw.split(':').next(),
                Some("Cycling" | "TypeCycling" | "Transmute" | "Reinforce" | "Unearth")
            )
        }) {
            value += 25;
        }
        if rainbow
            && let Some(a) = line.strip_prefix("A:")
            && crate::ability::field(a, "AB") == Some("Mana")
            && let Some(produced) = crate::ability::field(a, "Produced")
        {
            // Forge's distinct parts contain the literal "Any" alongside explicit
            // colors. The evaluator assigns a minimum of five to that set.
            if produced == "Any" {
                printed_any = true;
            } else if let Some(mask) = crate::mana::production_mask(produced) {
                other_colors |= mask;
            }
        }
        if line.starts_with("S:") {
            value += 6;
        }
        if let Some(a) = line.strip_prefix("A:")
            && let Some(op) = crate::ability::field(a, "AB")
            && !matches!(op, "Mana" | "ManaReflected")
        {
            let cost = crate::ability::field(a, "Cost").unwrap_or("");
            value += if !cost.split_whitespace().any(|s| s == "T") {
                25
            } else if cost.contains("Sac<") {
                10
            } else {
                50
            };
        }
    }
    let distinct = if printed_any {
        (other_colors.count_ones() + 1).max(5)
    } else {
        colors.count_ones()
    };
    value + 3 * (i64::from(distinct) + i64::from(noncolor_part))
}

fn card_value(player: &Player, body: &InPlay) -> i64 {
    let card = &body.card;
    if let Some(v) = super::creature(body) {
        return v;
    }
    if card.is_land() {
        return land_value(player, card);
    }
    if card.has_type("Aura") && body.attached_to.is_some() {
        return 0;
    }
    50 + 30 * i64::from(card.printed_mana_value())
        + if body.is_planeswalker() {
            2 * i64::from(body.loyalty_counters)
        } else {
            0
        }
}

fn hand_value(player: &Player) -> i64 {
    let cards = player.hand.len() as i64;
    let full_value = if cards <= 7 || player.has_unlimited_hand() {
        cards
    } else {
        7
    };
    cards + 4 * full_value
}

fn resources(game: &Game, seat: Seat) -> i64 {
    if game.seats().len() == 2 {
        let own = game.player(seat);
        let opponent = game.player(seat.opponent());
        return hand_value(own) - 4 * opponent.hand.len() as i64
            + 2 * (i64::from(own.life) - i64::from(opponent.life));
    }
    let mut hands = 0;
    let (mut teammates, mut team_life) = (0, 0);
    let (mut opponents, mut opponent_life) = (0, 0);
    for side in game.playing_seats() {
        let player = game.player(side);
        if game.allied(seat, side) {
            hands += hand_value(player);
            teammates += 1;
            team_life += i64::from(player.life);
        } else {
            hands -= 4 * player.hand.len() as i64;
            opponents += 1;
            opponent_life += i64::from(player.life);
        }
    }
    hands + 2 * team_life / teammates - 2 * opponent_life / opponents.max(1)
}

pub fn game_position(game: &Game, seat: Seat) -> PositionScore {
    if let Some(v) = super::terminal(game, seat).map(i64::from) {
        return PositionScore {
            strategic: v,
            available: v,
        };
    }
    let own = game.player(seat);
    let resources = resources(game, seat);
    let demand = own
        .registered_mana_demand
        .unwrap_or_else(|| ManaDemand::read(own.deck_cards()));
    let available_mana = mana_score(own, false, demand);
    let strategic_mana = if own
        .normally_returning_permanents()
        .any(|b| own.effective_mana(&b.card).is_some() || !b.card.mana_filters.is_empty())
    {
        mana_score(own, true, demand)
    } else {
        available_mana
    };
    let mut score = PositionScore {
        strategic: resources + strategic_mana,
        available: resources + available_mana,
    };
    for side in game.playing_seats() {
        let p = game.player(side);
        let allied = game.allied(seat, side);
        let signed = |b: &InPlay| {
            let value = card_value(p, b);
            if !allied && !b.card.gifted_to(seat, side) {
                -value
            } else {
                value
            }
        };
        for b in &p.battlefield {
            let value = signed(b);
            score.strategic += value;
            if side != seat
                || matches!(game.phase, Phase::Main2 | Phase::End)
                || b.power_toughness().is_none()
                || !b.summoning_sick
                || b.has_haste()
            {
                score.available += value;
            }
        }
        score.strategic += p.normally_returning_permanents().map(signed).sum::<i64>();
    }
    score
}
