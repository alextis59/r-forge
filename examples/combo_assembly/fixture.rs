use forge_native::{
    ai_timeout::Sessions,
    combo_catalog::Entry,
    duel::{AiPolicy, play_ai_phase},
    game::{
        Card, Game, Outcome, Phase, Player,
        Seat::{One, Two},
    },
};

const FINISHERS: &[&str] = &[
    "Stroke of Genius",
    "Brain Freeze",
    "Retraction Helix",
    "Chain of Smog",
    "Peer into the Abyss",
    "Unburial Rites",
    "Scapeshift",
];

pub(crate) fn play<'a>(
    entry: &Entry,
    pieces: &[Card<'a>],
    basics: &[Card<'a>],
) -> Result<(), String> {
    let mut ai = Player::default();
    ai.library = vec![basics[0].clone(); 20];
    for c in basics {
        for _ in 0..5 {
            ai.put_in_play(c.clone());
        }
    }
    let mut dealt_land = false;
    for c in pieces {
        if c.name == "Worldgorger Dragon" {
            ai.graveyard.push(c.clone());
        } else if c.is_land() && std::mem::replace(&mut dealt_land, true) {
            ai.put_in_play(c.clone());
        } else {
            ai.hand.push(c.clone());
        }
    }
    let mut g = Game::with_starting_player([Player::default(), ai], Two);
    g.phase = Phase::Main1;
    g.check_state_effects();
    let policy = AiPolicy {
        spell_search: Some(Default::default()),
        ..Default::default()
    };
    let sessions = Sessions::default();
    while g.outcome == Outcome::InProgress && g.active == Two && g.phase != Phase::End {
        play_ai_phase(&mut g, &sessions, &[policy; 2], 42)?;
    }
    let p = g.player(Two);
    if entry.name == "Worldgorger Dragon + Animate Dead" {
        return if [One, Two].iter().any(|&s| {
            g.player(s)
                .battlefield
                .iter()
                .any(|b| b.card.name == "Animate Dead")
        }) {
            Err("Animate Dead started the loop without an outlet".into())
        } else {
            Ok(())
        };
    }
    let mut stuck = Vec::new();
    for c in pieces {
        if !FINISHERS.contains(&c.name)
            && !p
                .battlefield
                .iter()
                .map(|b| &b.card)
                .chain(&p.graveyard)
                .chain(&p.exile)
                .chain(g.stack_cards_of(Two))
                .any(|seen| seen.name == c.name)
        {
            stuck.push(c.name);
        }
    }
    if stuck.is_empty() {
        Ok(())
    } else {
        Err(format!("unplayed: {}", stuck.join(", ")))
    }
}
