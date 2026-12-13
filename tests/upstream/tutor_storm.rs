use super::{evaluation_card, installed_card, tournament_player};
use forge_native::{
    duel::choose_main_cast,
    game::{
        Card, CastFrom, Game, Phase, Player,
        Seat::{One, Two},
        Target,
    },
    opening_hand::Archetype,
};
const DECK: &str = r"1 Ad Nauseam
2 Beseech the Mirror
2 Burning Wish
4 Chrome Mox
1 City of Traitors
4 Dark Ritual
2 Duress
1 Gaea's Will
4 Giant's Boulder
4 Infernal Tutor
4 Lion's Eye Diamond
4 Lotus Petal
4 Mox Opal
1 Skateboard
1 Song of Creation
3 Spire of Industry
1 Tendrils of Agony
4 Thoughtseize
4 Urza's Saga
4 Vault of Whispers
2 Veil of Summer
3 Wishclaw Talisman
";

fn take(p: &mut Player<'static>, name: &str) {
    let i = p.library.iter().position(|c| c.name == name).unwrap();
    let printed = p.library.remove(i);
    p.hand
        .push(forge_native::duel::parse_card(printed.script).unwrap_or(printed));
}
fn board(hand: &[&str], lands: usize, life: i32) -> Game<'static> {
    setup(hand, lands, life, |_| {})
}
fn setup(
    hand: &[&str],
    lands: usize,
    life: i32,
    edit: impl FnOnce(&mut Player<'static>),
) -> Game<'static> {
    let mut p = tournament_player(DECK);
    for c in &mut p.library {
        if let Ok(playable) = forge_native::duel::parse_card(c.script) {
            *c = playable;
        }
    }
    for n in hand {
        take(&mut p, n);
    }
    for _ in 0..lands {
        p.put_in_play(installed_card("Swamp"));
    }
    edit(&mut p);
    let mut opp = Player::default();
    opp.life = life;
    opp.hand = vec![installed_card("Memnite"); 10];
    let mut g = Game::new([p, opp]);
    g.phase = Phase::Main1;
    g
}
fn add_storm(g: &mut Game<'static>, count: usize) {
    for _ in 0..count {
        g.cast_without_paying(Two, 0, Target::None).unwrap();
        g.resolve_stack().unwrap();
    }
}
#[test]
fn beseechStormIsReadAsATutorStormCombo() {
    let plan = tournament_player(DECK).deck_plan;
    assert_eq!(plan.archetype, Archetype::Combo);
    assert!(plan.engines.tutor_storm.strength > 0);
    for n in [
        "Tendrils of Agony",
        "Infernal Tutor",
        "Beseech the Mirror",
        "Burning Wish",
        "Wishclaw Talisman",
        "Dark Ritual",
        "Lotus Petal",
        "Lion's Eye Diamond",
        "Chrome Mox",
        "Gaea's Will",
    ] {
        assert!(plan.registered_piece(n), "{n}");
    }
}
#[test]
fn ordinaryDecksAreNotTutorStormDecks() {
    let p = tournament_player(
        "4 Lightning Bolt\n4 Goblin Guide\n4 Monastery Swiftspear\n4 Chain Lightning\n16 Mountain",
    );
    assert_eq!(p.deck_plan.engines.tutor_storm.strength, 0);
}
#[test]
fn tendrilsIsLethalOnlyWhenTheStormCountIsHighEnough() {
    for (life, last) in [(20, 9), (12, 5)] {
        let mut g = board(&["Tendrils of Agony"], 0, life);
        for storm in 0..=last {
            assert_eq!(
                g.storm_is_lethal(One, &g.player(One).hand[0]),
                storm == last,
                "life {life}, storm {storm}"
            );
            add_storm(&mut g, 1);
        }
    }
}
#[test]
fn notLethalTendrilsIsHeldAndLethalTendrilsIsCast() {
    let mut g = board(&["Tendrils of Agony", "Duress"], 5, 20);
    add_storm(&mut g, 3);
    assert_ne!(choose_main_cast(&g), Some(CastFrom::Hand(0)));
    add_storm(&mut g, 6);
    assert_eq!(choose_main_cast(&g), Some(CastFrom::Hand(0)));
}
#[test]
fn progressGrowsWithManaAndStormAndVanishesWithTheFinisher() {
    let with_mana = |p: &mut Player<'static>| {
        for _ in 0..3 {
            p.put_in_play(installed_card("Lotus Petal"));
        }
    };
    let bare = board(&["Tendrils of Agony"], 0, 20).storm_progress(One);
    let mut g = setup(&["Tendrils of Agony"], 0, 20, with_mana);
    let mana = g.storm_progress(One);
    assert!(mana > bare);
    add_storm(&mut g, 5);
    assert!(g.storm_progress(One) > mana);
    let mut g = setup(&["Tendrils of Agony"], 0, 20, |p| {
        with_mana(p);
        let c = p.hand.remove(0);
        p.exile.push(c);
    });
    add_storm(&mut g, 5);
    assert_eq!(g.storm_progress(One), 0);
}
#[test]
fn theMulliganKeepsHandsThatCanActAndSendsBackSlowOnes() {
    let slow = [
        "Vault of Whispers",
        "Thoughtseize",
        "Duress",
        "Veil of Summer",
        "Veil of Summer",
        "Thoughtseize",
        "Duress",
    ]
    .map(evaluation_card);
    let fast = [
        "Vault of Whispers",
        "Beseech the Mirror",
        "Lotus Petal",
        "Dark Ritual",
        "Duress",
        "Chrome Mox",
        "Infernal Tutor",
    ]
    .map(evaluation_card);
    let keep = |hand: &[Card], size| {
        forge_native::game::storm::keeps_hand(
            hand.iter().map(|c| (c.is_land(), c.storm_role())),
            size,
        )
    };
    assert!(!keep(&slow, 7));
    assert!(keep(&fast, 7));
    assert!(keep(&slow, 5));
}

fn pick(g: &Game, names: &[&str], free: bool) -> Option<String> {
    let choices: Vec<_> = names
        .iter()
        .map(|name| {
            g.player(One)
                .library
                .iter()
                .find(|c| c.name == *name)
                .unwrap()
        })
        .collect();
    g.storm_tutor_pick(One, choices.iter().copied(), free)
        .map(|i| choices[i].name.to_owned())
}
#[test]
fn aTutorDoesNotFetchTheFinisherBeforeTheSetupIsComplete() {
    assert_eq!(
        pick(
            &board(&[], 5, 20),
            &["Tendrils of Agony", "Dark Ritual", "Thoughtseize"],
            false
        )
        .as_deref(),
        Some("Dark Ritual")
    );
}
#[test]
fn aTutorFindsManaWhenThereIsNoneAndNoFinisherYet() {
    assert_eq!(
        pick(
            &board(&[], 0, 20),
            &["Tendrils of Agony", "Dark Ritual", "Thoughtseize", "Duress"],
            false
        )
        .as_deref(),
        Some("Dark Ritual")
    );
}
#[test]
fn aTutorFindsTheFinisherWhenThereIsManaForIt() {
    let mut g = board(&[], 5, 20);
    add_storm(&mut g, 9);
    assert_eq!(
        pick(
            &g,
            &[
                "Gaea's Will",
                "Tendrils of Agony",
                "Dark Ritual",
                "Thoughtseize"
            ],
            false
        )
        .as_deref(),
        Some("Tendrils of Agony")
    );
}
#[test]
fn beseechFindsTheEngineWhenTheGraveyardHasSpellsToCastAgain() {
    let g = setup(&[], 0, 20, |p| {
        p.graveyard
            .extend(["Dark Ritual", "Lotus Petal", "Chrome Mox"].map(evaluation_card))
    });
    assert_eq!(
        pick(
            &g,
            &[
                "Gaea's Will",
                "Tendrils of Agony",
                "Dark Ritual",
                "Thoughtseize"
            ],
            true
        )
        .as_deref(),
        Some("Gaea's Will")
    );
}
#[test]
fn cheapFodderIsHeldUnlessTheBargainNeedsIt() {
    let mut p = tournament_player(DECK);
    take(&mut p, "Giant's Boulder");
    take(&mut p, "Duress");
    assert!(p.wastes_storm_fodder(&p.hand[0]));
    take(&mut p, "Beseech the Mirror");
    assert!(!p.wastes_storm_fodder(&p.hand[0]));
    p.put_in_play(installed_card("Lotus Petal"));
    assert!(p.wastes_storm_fodder(&p.hand[0]));
}

#[test]
fn theSolverFindsAWinningLineAndFollowsIt() {
    let g = board(&["Tendrils of Agony", "Lotus Petal", "Lotus Petal"], 3, 4);
    let line = g
        .solve_storm(200, std::time::Duration::from_secs(20))
        .unwrap();
    assert_eq!(line.steps.first().unwrap().name, "Lotus Petal");
    assert_eq!(line.steps.last().unwrap().name, "Tendrils of Agony");
    let first = g.next_storm_cast().unwrap();
    assert_eq!(first.0.card(g.player(One)).unwrap().name, "Lotus Petal");
}
#[test]
fn theSolverFindsNothingWhenThereIsNoWin() {
    let g = board(&["Tendrils of Agony"], 4, 20);
    assert!(
        g.solve_storm(50, std::time::Duration::from_secs(5))
            .is_none()
    );
    assert!(g.next_storm_cast().is_none());
}
#[test]
fn theSolverFindsTheBeseechLine() {
    let g = setup(
        &["Beseech the Mirror", "Dark Ritual", "Tendrils of Agony"],
        6,
        8,
        |p| p.put_in_play(evaluation_card("Wishclaw Talisman")),
    );
    let line = g
        .solve_storm(400, std::time::Duration::from_secs(20))
        .unwrap();
    assert_eq!(line.steps.last().unwrap().name, "Tendrils of Agony");
}
