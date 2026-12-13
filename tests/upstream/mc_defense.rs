use super::{installed_card as card, player};
use forge_native::{
    duel::{AiPolicy, PriorityPlay, choose_priority_play},
    game::{
        Attack, CastFrom, Game, Phase, Player, Seat,
        Seat::{One, Two},
        Target,
    },
    monte_carlo::Config,
};

fn participant(
    lands: usize,
    land: &str,
    body: Option<&str>,
    hand: Option<&str>,
) -> Player<'static> {
    let mut p = player();
    p.library = vec![card("Runeclaw Bear"); 20];
    for _ in 0..lands {
        p.put_in_play(card(land));
    }
    if let Some(name) = body {
        p.put_in_play(card(name));
        p.battlefield.last_mut().unwrap().summoning_sick = false;
    }
    if let Some(name) = hand {
        p.hand.push(card(name));
    }
    p
}
fn blocked(attacker: &str, blocker: &str) -> Game<'static> {
    let a = participant(0, "", Some(attacker), None);
    let b = participant(1, "Forest", Some(blocker), Some("Giant Growth"));
    let mut g = Game::with_starting_player([a, b], One);
    g.phase = Phase::Combat;
    g.declare_attackers(&[0], |_| true).unwrap();
    g.declare_blocks(&[Attack {
        attacker: 0,
        blockers: vec![1],
    }])
    .unwrap();
    g
}
fn next(g: &mut Game) -> Option<PriorityPlay> {
    choose_priority_play(
        g,
        Two,
        AiPolicy {
            spell_search: Some(Config::default()),
            ..Default::default()
        },
    )
}
#[test]
fn theBlockerIsPumpedAfterTheBlock() {
    let mut g = blocked("Hill Giant", "Grizzly Bears");
    let target = Target::Creature {
        controller: Two,
        id: g.player(Two).battlefield[1].id,
    };
    assert_eq!(
        next(&mut g),
        Some(PriorityPlay::Cast(CastFrom::Hand(0), target))
    );
}
#[test]
fn theTrickIsKeptWhenTheBlockerWinsAnyway() {
    assert_eq!(next(&mut blocked("Grizzly Bears", "Craw Wurm")), None);
}
fn needless(attacker: &str, blocker: &str) -> bool {
    let g = blocked(attacker, blocker);
    g.needless_combat_pump(Two, &g.player(Two).hand[0])
}
#[test]
fn aTrickIsNeedlessWhenTheFightIsWonAnyway() {
    assert!(needless("Grizzly Bears", "Craw Wurm"));
}
#[test]
fn aTrickIsNeededWhenTheBlockerWouldDie() {
    assert!(!needless("Hill Giant", "Grizzly Bears"));
}
#[test]
fn aTrickIsNeededWhenTheOpposingCreatureWouldLive() {
    assert!(!needless("Hill Giant", "Hill Giant"));
}

fn hand_entry(
    ability: &str,
    held: &str,
    active: Seat,
    phase: Phase,
    attacker: Option<&str>,
) -> Option<&'static str> {
    let (lands, land) = if ability == "Sneak Attack" {
        (1, "Mountain")
    } else {
        (4, "Plains")
    };
    let p = participant(lands, land, Some(ability), Some(held));
    let q = participant(0, "", attacker, None);
    let mut g = Game::with_starting_player([q, p], active);
    g.phase = phase;
    if attacker.is_some() {
        g.declare_attackers(&[0], |_| true).unwrap();
    }
    match next(&mut g) {
        Some(PriorityPlay::HandEntry(id)) => Some(
            g.player(Two)
                .battlefield
                .iter()
                .find(|c| c.id == id)
                .unwrap()
                .card
                .name,
        ),
        Some(PriorityPlay::Cast(src, _)) => Some(src.card(g.player(Two)).unwrap().name),
        None => None,
        other => panic!("unexpected play {other:?}"),
    }
}
#[test]
fn anAmuletPutsABlockerInAfterTheAttack() {
    assert_eq!(
        hand_entry(
            "Quicksilver Amulet",
            "Hill Giant",
            One,
            Phase::Combat,
            Some("Grizzly Bears")
        ),
        Some("Quicksilver Amulet")
    );
}
#[test]
fn anAmuletDoesNotBlockAFlyerWithABear() {
    assert_eq!(
        hand_entry(
            "Quicksilver Amulet",
            "Hill Giant",
            One,
            Phase::Combat,
            Some("Serra Angel")
        ),
        None
    );
}
#[test]
fn anAmuletComesInAtTheEndOfTheOpponentsTurn() {
    assert_eq!(
        hand_entry("Quicksilver Amulet", "Craw Wurm", One, Phase::End, None),
        Some("Quicksilver Amulet")
    );
}
#[test]
fn anAmuletWaitsInTheMainPhase() {
    assert_ne!(
        hand_entry("Quicksilver Amulet", "Craw Wurm", Two, Phase::Main2, None),
        Some("Quicksilver Amulet")
    );
}
#[test]
fn sneakAttackBeforeTheAttackForAHastyBeast() {
    assert_eq!(
        hand_entry("Sneak Attack", "Craw Wurm", Two, Phase::Main1, None),
        Some("Sneak Attack")
    );
}
