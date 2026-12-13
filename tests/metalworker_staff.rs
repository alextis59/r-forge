use forge_native::{
    ai_timeout::Sessions,
    catalog::Catalog,
    duel::{AiPolicy, parse_card, play_ai_phase},
    game::{
        Card, Game, Outcome, Phase, Player,
        Seat::{One, Two},
        Target,
        board_ability::{Play, Targets},
        card_identity::PlayerZone,
        depths::PermanentRef,
    },
    mana::{Color, ManaCost},
};
use std::sync::OnceLock;

const WORKER: &str = "Metalworker";
const STAFF: &str = "Staff of Domination";

fn card(name: &str) -> Card<'static> {
    static CATALOG: OnceLock<Catalog> = OnceLock::new();
    let catalog = CATALOG.get_or_init(|| Catalog::installed().unwrap());
    parse_card(catalog.get(name).unwrap()).unwrap_or_else(|error| panic!("{name}: {error}"))
}

fn game(hand: &[&str], with_staff: bool) -> Game<'static> {
    let mut actor = Player::default();
    actor.library = vec![card("Forest"); 12];
    actor.hand = hand.iter().map(|name| card(name)).collect();
    actor.put_in_play(card(WORKER));
    if with_staff {
        actor.put_in_play(card(STAFF));
    }
    let mut foe = Player::default();
    foe.library = actor.library.clone();
    foe.put_in_play(card("Grizzly Bears"));
    let mut game = Game::new([actor, foe]);
    game.phase = Phase::Main1;
    game
}

fn worker(game: &Game) -> u64 {
    game.player(One).battlefield[0].id
}

fn staff(game: &Game) -> PermanentRef {
    PermanentRef {
        controller: One,
        id: game.player(One).battlefield[1].id,
    }
}

fn play_staff(game: &mut Game, ability: usize, targets: Targets) {
    game.activate_board_ability(Play {
        source: staff(game),
        ability,
        targets,
    })
    .unwrap();
    game.resolve_top().unwrap();
}

fn cycle(game: &mut Game, worker: PermanentRef) {
    game.activate_mana(One, worker.id, Color::Colorless, None)
        .unwrap();
    play_staff(game, 2, Targets::One(worker));
    play_staff(game, 0, Targets::All);
}

fn trace(game: &Game, mode: &str, step: &str) {
    let p = game.player(One);
    let staff_tapped = p
        .battlefield
        .iter()
        .find(|b| b.card.name == STAFF)
        .is_some_and(|b| b.tapped);
    println!(
        "TRACE metalworker-staff|{mode}|{step}|{}|{}|{}|{}|{}|{}|{}",
        p.mana_pool.len(),
        p.battlefield[0].tapped,
        staff_tapped,
        p.hand.len(),
        p.life,
        game.player(Two).battlefield[0].tapped,
        game.stack_size()
    );
}

#[test]
fn metalworker_staff_trace() {
    for (label, selection, amount) in [
        ("empty", &[][..], 0),
        ("subset", &[1][..], 2),
        ("all", &[0, 1, 3][..], 6),
    ] {
        let mut game = game(&["Memnite", "Sol Ring", "Forest", "Ornithopter"], false);
        assert!(
            game.activate_artifact_reveal_mana(One, worker(&game), &[1, 1])
                .is_err()
        );
        assert!(
            game.activate_artifact_reveal_mana(One, worker(&game), &[2])
                .is_err()
        );
        assert!(!game.player(One).battlefield[0].tapped);
        game.activate_artifact_reveal_mana(One, worker(&game), selection)
            .unwrap();
        assert_eq!(game.player(One).mana_pool.len(), amount);
        assert!(game.player(One).mana_pool.iter().all(|&m| m == 32));
        assert_eq!(
            game.player(One)
                .hand
                .iter()
                .enumerate()
                .filter(|(_, c)| c.revealed_in_hand)
                .map(|(i, _)| i)
                .collect::<Vec<_>>(),
            selection
        );
        trace(&game, "reveal", label);
    }

    let mut game = game(&["Memnite", "Sol Ring", "Ornithopter"], true);
    let worker = PermanentRef {
        controller: One,
        id: worker(&game),
    };
    for _ in 0..5 {
        let old = game.player(One).mana_pool.len();
        cycle(&mut game, worker);
        assert_eq!(game.player(One).mana_pool.len(), old + 2);
    }
    trace(&game, "loop", "five-cycles");
    play_staff(&mut game, 1, Targets::All);
    trace(&game, "loop", "life");
    assert_eq!(game.player(One).life, 21);
    play_staff(&mut game, 0, Targets::All);
    let enemy = PermanentRef {
        controller: Two,
        id: game.player(Two).battlefield[0].id,
    };
    play_staff(&mut game, 3, Targets::One(enemy));
    trace(&game, "loop", "tap");
    assert!(game.player(Two).battlefield[0].tapped);
    play_staff(&mut game, 0, Targets::All);
    game.activate_mana(One, worker.id, Color::Colorless, None)
        .unwrap();
    game.activate_draw(One, staff(&game).id).unwrap();
    game.resolve_top().unwrap();
    trace(&game, "loop", "draw");
    assert_eq!(game.player(One).hand.len(), 4);
}

#[test]
fn automatic_payment_excludes_the_announced_artifact() {
    let mut game = game(&[STAFF, "Memnite"], false);
    assert!(game.cast_main(0, Target::None).is_err());
    assert!(!game.player(One).battlefield[0].tapped);
    game.add_card_to_zone(One, PlayerZone::Battlefield, card("Forest"));
    game.cast_main(0, Target::None).unwrap();
    game.resolve_top().unwrap();
    assert!(game.player(One).mana_pool.is_empty());
    assert!(game.player(One).hand[0].revealed_in_hand);
    assert_eq!(
        game.game_log(forge_native::game::GameLogVerbosity::High)
            .filter_map(|entry| match entry {
                forge_native::game::GameLogEntry::Revealed { name, .. } => Some(name.as_str()),
                _ => None,
            })
            .collect::<Vec<_>>(),
        ["Memnite"]
    );
}

#[test]
fn manual_payment_cannot_reveal_the_announced_spell_and_can_use_other_artifacts() {
    for explicit in [false, true] {
        let mut game = game(&[STAFF, "Memnite", "Sol Ring"], false);
        let source = worker(&game);
        let mut payer = game.begin_spell_payment(One, 0).unwrap();
        assert!(
            payer
                .activate_artifact_reveal_mana(One, source, &[0, 1])
                .is_err()
        );
        let units = if explicit {
            payer
                .activate_artifact_reveal_mana(One, source, &[1, 2])
                .unwrap()
        } else {
            payer.activate(One, source, Color::Colorless, None).unwrap()
        };
        assert_eq!(units.len(), 4);
        assert!(units.iter().all(|&u| !payer.from_undoable_ability(u)));
        payer.pay(&units[..3]).unwrap();
        payer.cast(Target::None, 0).unwrap();
        game.resolve_top().unwrap();
        assert_eq!(game.player(One).mana_pool.len(), 1);
        assert_eq!(game.player(One).battlefield[1].card.name, STAFF);
    }
}

#[test]
fn cycling_an_artifact_can_use_mana_from_revealing_that_card() {
    let cycling_artifact = Card {
        cycling: Some(ManaCost::generic(2)),
        ..card("Sol Ring")
    };
    let mut game = game(&[], false);
    game.add_card_to_zone(One, PlayerZone::Hand, cycling_artifact);
    game.cycle(One, 0).unwrap();
    game.resolve_top().unwrap();
    assert!(game.player(One).mana_pool.is_empty());
    assert_eq!(game.player(One).graveyard[0].name, "Sol Ring");
    assert_eq!(game.player(One).hand[0].name, "Forest");
}

#[test]
fn activation_restrictions_and_summoning_sickness_apply_to_metalworker() {
    let mut game = game(&["Memnite"], true);
    game.add_card_to_zone(Two, PlayerZone::Battlefield, card("Null Rod"));
    assert!(
        game.activate_mana(One, worker(&game), Color::Colorless, None)
            .is_err()
    );
    assert!(
        game.activate_artifact_reveal_mana(One, worker(&game), &[0])
            .is_err()
    );
    assert!(game.activate_draw(One, staff(&game).id).is_err());

    let mut game = Game::new([Player::default(), Player::default()]);
    game.add_card_to_zone(One, PlayerZone::Hand, card("Memnite"));
    game.add_card_to_zone(One, PlayerZone::Hand, card(WORKER));
    game.phase = Phase::Main1;
    game.cast_without_paying(One, 1, Target::None).unwrap();
    game.resolve_top().unwrap();
    assert!(
        game.activate_artifact_reveal_mana(One, worker(&game), &[0])
            .is_err()
    );
}

#[test]
fn ai_converts_the_staff_loop_into_a_lethal_ballista() {
    let mut game = game(&["Walking Ballista", "Memnite", "Ornithopter"], true);
    let policies = [AiPolicy::default(); 2];
    let sessions = Sessions::default();
    play_ai_phase(&mut game, &sessions, &policies, 42).unwrap();
    assert_eq!(game.outcome, Outcome::Win(One));
}

#[test]
fn ai_can_draw_its_payoff_with_staff_before_using_it() {
    let mut actor = Player::default();
    actor.library = vec![card("Forest"), card("Walking Ballista")];
    actor.hand = vec![card("Memnite"), card("Ornithopter"), card("Sol Ring")];
    actor.put_in_play(card(WORKER));
    actor.put_in_play(card(STAFF));
    let mut game = Game::new([actor, Player::default()]);
    game.phase = Phase::Main1;
    play_ai_phase(
        &mut game,
        &Sessions::default(),
        &[AiPolicy::default(); 2],
        42,
    )
    .unwrap();
    assert_eq!(game.outcome, Outcome::Win(One));
    assert_eq!(game.player(One).library.len(), 1);
}

#[test]
#[ignore = "local warmed benchmark"]
fn metalworker_staff_benchmark() {
    for batch in 0..9 {
        let mut game = game(&["Memnite", "Sol Ring", "Ornithopter"], true);
        let worker = PermanentRef {
            controller: One,
            id: worker(&game),
        };
        let start = std::time::Instant::now();
        for _ in 0..100 {
            cycle(&mut game, worker);
        }
        let elapsed = start.elapsed().as_nanos();
        let player = game.player(One);
        assert_eq!(player.mana_pool.len(), 200);
        assert!(player.mana_pool.iter().all(|&m| m == 32));
        assert!(player.battlefield.iter().all(|b| !b.tapped));
        assert_eq!(player.hand.len(), 3);
        assert_eq!(game.stack_size(), 0);
        if batch >= 2 {
            println!("BENCH {elapsed}");
        }
    }
}
