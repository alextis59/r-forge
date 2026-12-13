use forge_native::{
    ai_timeout::Sessions,
    catalog::Catalog,
    duel::{AiPolicy, parse_card, play_ai_phase},
    game::{
        Card, Destination, Game, InPlay, Outcome, Phase, Player, Seat,
        Seat::{One, Two},
        board_ability::{Play, Targets},
        card_identity::PlayerZone,
        depths::PermanentRef,
        modal::ModeChoice,
    },
};
use std::sync::OnceLock;

const TWIN: &str = "Splinter Twin";
const EXARCH: &str = "Deceiver Exarch";
const PESTERMITE: &str = "Pestermite";

fn card(name: &str) -> Card<'static> {
    static CATALOG: OnceLock<Catalog> = OnceLock::new();
    let catalog = CATALOG.get_or_init(|| Catalog::installed().unwrap());
    parse_card(catalog.get(name).unwrap()).unwrap_or_else(|error| panic!("{name}: {error}"))
}

fn game(host: &str) -> Game<'static> {
    let mut actor = Player::default();
    actor.library = vec![card("Island"); 10];
    actor.hand.push(card(TWIN));
    actor.put_in_play(card(host));
    for _ in 0..4 {
        actor.put_in_play(card("Mountain"));
    }
    let mut enemy = Player::default();
    enemy.library = vec![card("Forest"); 10];
    enemy.put_in_play(card("Grizzly Bears"));
    let mut game = Game::new([actor, enemy]);
    game.phase = Phase::Main1;
    game
}

fn original<'g>(game: &'g Game<'static>, name: &str) -> &'g InPlay<'static> {
    game.player(One)
        .battlefield
        .iter()
        .find(|b| b.card.name == name && !b.card.is_token)
        .unwrap()
}

fn reference(game: &Game<'static>, seat: Seat, name: &str) -> PermanentRef {
    PermanentRef {
        controller: seat,
        id: game
            .player(seat)
            .battlefield
            .iter()
            .find(|b| b.card.name == name && !b.card.is_token)
            .unwrap()
            .id,
    }
}

fn resolve(game: &mut Game) {
    loop {
        if let Some(prompt) = game.pending_trigger_order() {
            let order: Vec<_> = (0..prompt.entries.len()).collect();
            game.order_priority_triggers(prompt.chooser, &order)
                .unwrap();
        } else if game.stack_size() != 0 {
            game.resolve_top().unwrap();
        } else {
            break;
        }
    }
}

fn enchant(game: &mut Game<'static>, host: &str) {
    game.cast_main(0, reference(game, One, host).target())
        .unwrap();
    resolve(game);
}

fn start_copy(game: &mut Game<'static>, host: &str) -> Result<(), &'static str> {
    game.activate_board_ability(Play {
        source: reference(game, One, host),
        ability: 0,
        targets: Targets::All,
    })
}

fn tokens<'g>(game: &'g Game<'static>, name: &'g str) -> impl Iterator<Item = &'g InPlay<'static>> {
    game.player(One)
        .battlefield
        .iter()
        .filter(move |b| b.card.name == name && b.card.is_token)
}

fn choose_tap(game: &mut Game<'static>, name: &str, target: PermanentRef, tap: bool) {
    if name == EXARCH {
        game.choose_entry_modes(&[ModeChoice::targeted(usize::from(tap), target.target())])
            .unwrap();
        game.resolve_top().unwrap();
    } else {
        game.choose_triggered_tap_targets(&[target]).unwrap();
        game.resolve_top_tap_or_untap(tap).unwrap();
    }
}

fn trace(game: &Game<'static>, name: &str, label: &str) {
    let host = original(game, name);
    let bear = &game.player(Two).battlefield[0];
    let count = tokens(game, name).count();
    let haste = tokens(game, name).filter(|b| b.has_haste()).count();
    let copies_with_ability = tokens(game, name)
        .filter(|b| !b.card.board_abilities.is_empty())
        .count();
    println!(
        "TRACE splinter-twin|{name}|{label}|{}|{}|{}|{}|{count}|{haste}|{copies_with_ability}",
        host.tapped,
        host.card.board_abilities.len(),
        bear.tapped,
        game.stack_size()
    );
}

#[test]
fn splinter_twin_trace() {
    for name in [EXARCH, PESTERMITE] {
        let mut game = game(name);
        let host = reference(&game, One, name);
        let enemy = reference(&game, Two, "Grizzly Bears");
        enchant(&mut game, name);
        trace(&game, name, "enchanted");
        start_copy(&mut game, name).unwrap();
        trace(&game, name, "cost-paid");
        game.resolve_top().unwrap();
        trace(&game, name, "entry-trigger");
        assert_eq!(tokens(&game, name).count(), 1);
        assert!(tokens(&game, name).all(|b| b.has_haste() && b.card.board_abilities.is_empty()));
        choose_tap(&mut game, name, host, false);
        assert!(!original(&game, name).tapped);
        trace(&game, name, "own-untap");
        start_copy(&mut game, name).unwrap();
        game.resolve_top().unwrap();
        choose_tap(&mut game, name, enemy, true);
        trace(&game, name, "enemy-tap");
        assert!(original(&game, name).tapped);
        game.phase = Phase::Main2;
        game.advance().unwrap();
        resolve(&mut game);
        trace(&game, name, "exiled");
        assert_eq!(tokens(&game, name).count(), 0);
        assert_eq!(game.left_battlefield_this_turn().count(), 2);
    }
}

#[test]
fn copying_uses_last_known_values_if_the_source_leaves() {
    let mut game = game(EXARCH);
    enchant(&mut game, EXARCH);
    start_copy(&mut game, EXARCH).unwrap();
    game.move_from_battlefield(One, reference(&game, One, EXARCH).id, Destination::Hand)
        .unwrap();
    assert!(game.player(One).graveyard.iter().any(|c| c.name == TWIN));
    resolve(&mut game);
    assert_eq!(tokens(&game, EXARCH).count(), 1);
    assert!(tokens(&game, EXARCH).all(|b| b.has_haste() && b.card.board_abilities.is_empty()));
}

#[test]
fn attaching_after_ability_loss_grants_the_ability_and_removing_aura_withdraws_it() {
    let mut game = game(EXARCH);
    game.add_card_to_zone(Two, PlayerZone::Battlefield, card("Humility"));
    enchant(&mut game, EXARCH);
    assert_eq!(original(&game, EXARCH).card.board_abilities.len(), 1);
    start_copy(&mut game, EXARCH).unwrap();
    game.move_from_battlefield(One, reference(&game, One, TWIN).id, Destination::Graveyard)
        .unwrap();
    assert!(original(&game, EXARCH).card.board_abilities.is_empty());
    resolve(&mut game);
    assert_eq!(tokens(&game, EXARCH).count(), 1);
    assert!(tokens(&game, EXARCH).all(|b| !b.has_haste()));

    let mut game = self::game(EXARCH);
    enchant(&mut game, EXARCH);
    game.add_card_to_zone(Two, PlayerZone::Battlefield, card("Humility"));
    assert!(start_copy(&mut game, EXARCH).is_err());
    game.move_from_battlefield(
        Two,
        reference(&game, Two, "Humility").id,
        Destination::Graveyard,
    )
    .unwrap();
    start_copy(&mut game, EXARCH).unwrap();
}

#[test]
fn exarch_checks_controller_targets_and_pestermite_can_decline() {
    let mut exarch = game(EXARCH);
    enchant(&mut exarch, EXARCH);
    start_copy(&mut exarch, EXARCH).unwrap();
    exarch.resolve_top().unwrap();
    let own = reference(&exarch, One, EXARCH);
    let enemy = reference(&exarch, Two, "Grizzly Bears");
    assert!(
        exarch
            .choose_entry_modes(&[ModeChoice::targeted(0, enemy.target())])
            .is_err()
    );
    assert!(
        exarch
            .choose_entry_modes(&[ModeChoice::targeted(1, own.target())])
            .is_err()
    );
    choose_tap(&mut exarch, EXARCH, own, false);
    assert!(!original(&exarch, EXARCH).tapped);

    let mut mite = game(PESTERMITE);
    enchant(&mut mite, PESTERMITE);
    start_copy(&mut mite, PESTERMITE).unwrap();
    mite.resolve_top().unwrap();
    let own = reference(&mite, One, PESTERMITE);
    mite.choose_triggered_tap_targets(&[own]).unwrap();
    mite.resolve_optional_permanent_trigger(false).unwrap();
    assert!(original(&mite, PESTERMITE).tapped);
}

#[test]
fn copying_after_the_end_step_begins_delays_exile_until_the_following_end_step() {
    let mut game = game(EXARCH);
    enchant(&mut game, EXARCH);
    game.phase = Phase::Main2;
    game.advance().unwrap();
    assert_eq!(game.phase, Phase::End);
    start_copy(&mut game, EXARCH).unwrap();
    resolve(&mut game);
    game.advance().unwrap();
    assert_eq!(tokens(&game, EXARCH).count(), 1);
    game.phase = Phase::Main2;
    game.advance().unwrap();
    resolve(&mut game);
    assert_eq!(tokens(&game, EXARCH).count(), 0);
}

#[test]
fn the_enchanted_creatures_controller_gets_the_ability() {
    let mut game = game(EXARCH);
    let enemy = reference(&game, Two, "Grizzly Bears");
    game.cast_main(0, enemy.target()).unwrap();
    resolve(&mut game);
    assert!(start_copy(&mut game, EXARCH).is_err());
    game.activate_board_ability(Play {
        source: enemy,
        ability: 0,
        targets: Targets::All,
    })
    .unwrap();
    resolve(&mut game);
    assert!(
        game.player(Two)
            .battlefield
            .iter()
            .any(|b| { b.card.name == "Grizzly Bears" && b.card.is_token && b.has_haste() })
    );
    assert!(!game.player(One).battlefield.iter().any(|b| b.card.is_token));
}

#[test]
fn the_delayed_exile_does_not_trigger_abilities_that_watch_for_death() {
    let name = "Doomed Traveler";
    let mut game = game(name);
    enchant(&mut game, name);
    start_copy(&mut game, name).unwrap();
    resolve(&mut game);
    assert_eq!(tokens(&game, name).count(), 1);
    game.phase = Phase::Main2;
    game.advance().unwrap();
    resolve(&mut game);
    assert!(!game.player(One).battlefield.iter().any(|b| b.card.is_token));
}

#[test]
fn ai_attaches_twins_to_either_untapper_and_uses_the_copies_in_combat() {
    for name in [EXARCH, PESTERMITE] {
        let mut game = game(name);
        game.add_scenario_battlefield_card(One, card("Hill Giant"));
        game.set_life_total(Two, 10);
        let policy = AiPolicy::default();
        let sessions = Sessions::default();
        play_ai_phase(&mut game, &sessions, &[policy; 2], 42).unwrap();
        assert!(
            tokens(&game, name).count() >= 10,
            "expected to repeat the {name} loop"
        );
        if game.outcome == Outcome::InProgress {
            play_ai_phase(&mut game, &sessions, &[policy; 2], 42).unwrap();
        }
        assert_eq!(game.outcome, Outcome::Win(One));
    }
}

#[test]
#[ignore = "local warmed benchmark"]
fn splinter_twin_benchmark() {
    for batch in 0..9 {
        let mut game = game(EXARCH);
        enchant(&mut game, EXARCH);
        let host = reference(&game, One, EXARCH);
        let start = std::time::Instant::now();
        for _ in 0..100 {
            start_copy(&mut game, EXARCH).unwrap();
            game.resolve_top().unwrap();
            choose_tap(&mut game, EXARCH, host, false);
        }
        let elapsed = start.elapsed().as_nanos();
        assert_eq!(tokens(&game, EXARCH).count(), 100);
        assert!(tokens(&game, EXARCH).all(|b| b.has_haste() && b.card.board_abilities.is_empty()));
        assert!(!original(&game, EXARCH).tapped);
        assert_eq!(game.stack_size(), 0);
        if batch >= 2 {
            println!("BENCH {elapsed}");
        }
    }
}
