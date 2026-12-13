use forge_native::{
    ai_timeout::Sessions,
    catalog::Catalog,
    deck_plan::{DeckPlan, Setting},
    duel::{AiPolicy, main_phase_with_limit, parse_card, play_ai_phase},
    game::{Game, Outcome, Phase, Player, Seat::Two},
    monte_carlo::Config,
};
use std::time::Duration;

fn policy() -> AiPolicy {
    AiPolicy {
        attack_search: Some(Config::default()),
        spell_search: Some(Config::default()),
        decision_time: Duration::from_secs(10),
        ..AiPolicy::default()
    }
}

pub fn first_main_to_end(g: &mut Game<'_>) -> Result<(), String> {
    let sessions = Sessions::default();
    g.phase = Phase::Main1;
    g.check_state_effects();
    for _ in 0..600 {
        if g.outcome != Outcome::InProgress || g.active != Two || g.phase == Phase::End {
            return Ok(());
        }
        if g.phase == Phase::Main2 {
            // The upstream loop stops on entering the end step, with its triggers on the stack.
            let policy = policy();
            sessions.with_session(Two as u64, policy.decision_time, || {
                main_phase_with_limit(g, policy, usize::MAX)
            })?;
            if g.outcome == Outcome::InProgress {
                g.advance()?;
            }
        } else {
            play_ai_phase(g, &sessions, &[policy(); 2], 42)?;
        }
    }
    Err("AI turn failed to reach the end step".into())
}

pub fn airbend_game(catalog: &Catalog, doc: bool, monument: bool) -> Result<Game<'_>, String> {
    let card = |n: &str| parse_card(catalog.get(n).ok_or_else(|| format!("missing {n}"))?);
    let mut ai = Player::default();
    let mut opp = Player::default();
    let mut cards = vec!["Forest", "Plains", "Island"];
    if !monument {
        cards.push("Llanowar Elves");
    }
    cards.extend([
        "Aang, Swift Savior",
        "Appa, Steadfast Guardian",
        "Doc Aurlock, Grizzled Genius",
    ]);
    if monument {
        cards.push("Bontu's Monument");
    }
    ai.library = cards
        .iter()
        .cycle()
        .take(20)
        .map(|name| card(name))
        .collect::<Result<Vec<_>, _>>()?
        .into_iter()
        .rev()
        .collect();
    opp.library = vec![card("Mountain")?; 20];
    for name in ["Plains", "Island", "Forest"] {
        ai.put_in_play(card(name)?);
    }
    if doc {
        ai.put_in_play(card("Doc Aurlock, Grizzled Genius")?);
    }
    ai.put_in_play(card("Appa, Steadfast Guardian")?);
    if monument {
        ai.put_in_play(card("Bontu's Monument")?);
    }
    ai.hand.push(card("Aang, Swift Savior")?);
    ai.deck_plan = DeckPlan::read(
        ai.library
            .iter()
            .chain(&ai.hand)
            .chain(ai.battlefield.iter().map(|b| &b.card)),
        Setting::Auto,
    );
    for b in &mut ai.battlefield {
        b.summoning_sick = true;
    }
    Ok(Game::before_first_upkeep([opp, ai], Two))
}

pub fn drum_game(catalog: &Catalog) -> Result<Game<'_>, String> {
    let card = |n: &str| parse_card(catalog.get(n).ok_or("missing Drum scenario card")?);
    let mut ai = Player::default();
    let mut opp = Player::default();
    ai.library = [
        "Plains",
        "Momo, Friendly Flier",
        "Starfield Shepherd",
        "Springleaf Drum",
    ]
    .into_iter()
    .cycle()
    .take(20)
    .map(card)
    .collect::<Result<Vec<_>, _>>()?
    .into_iter()
    .rev()
    .collect();
    opp.library = vec![card("Mountain")?; 20];
    for _ in 0..4 {
        ai.put_in_play(card("Plains")?);
    }
    ai.put_in_play(card("Momo, Friendly Flier")?);
    ai.battlefield.last_mut().unwrap().summoning_sick = true;
    ai.hand.push(card("Springleaf Drum")?);
    Ok(Game::before_first_upkeep([opp, ai], Two))
}
