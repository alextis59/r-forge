use forge_native::{
    catalog::Catalog,
    deck::DeckList,
    duel::{AiPolicy, parse_card, prepare_deck_match},
    game::{
        Card, Destination, Game, Phase, Player, Seat, Target,
        card_identity::{CardId, PlayerZone},
        depths::PermanentRef,
        loyalty::{Play, Targets},
    },
    mana::Color,
};
use std::sync::OnceLock;

use Seat::{One, Two};
const KARN: &str = "Karn, the Great Creator";
const LATTICE: &str = "Mycosynth Lattice";

fn card(name: &str) -> Card<'static> {
    static CATALOG: OnceLock<Catalog> = OnceLock::new();
    let catalog = CATALOG.get_or_init(|| Catalog::installed().unwrap());
    parse_card(catalog.get(name).unwrap()).unwrap_or_else(|error| panic!("{name}: {error}"))
}

fn body(game: &Game, seat: Seat, name: &str) -> PermanentRef {
    PermanentRef {
        controller: seat,
        id: game
            .player(seat)
            .battlefield
            .iter()
            .find(|body| body.card.name == name)
            .unwrap()
            .id,
    }
}

fn player(board: &[&str]) -> Player<'static> {
    let mut player = Player::default();
    for &name in board {
        player.put_in_play(card(name));
    }
    player.library = vec![card("Forest"); 10];
    player.hand.push(card("Giant Growth"));
    player
}

fn game(board: &[&str], other_board: &[&str]) -> Game<'static> {
    let mut game = Game::new([player(board), player(other_board)]);
    game.phase = Phase::Main1;
    game
}

fn mana_available(game: &Game, seat: Seat) -> bool {
    let forest = body(game, seat, "Forest");
    let mut probe = game.clone();
    let mut payment = probe.begin_spell_payment(seat, 0).unwrap();
    payment
        .activate(seat, forest.id, Color::Green, None)
        .is_ok()
}

fn loyalty(game: &Game, ability: usize, targets: Targets) -> Play {
    Play {
        source: body(game, One, KARN).id,
        ability,
        x: 0,
        targets,
    }
}

fn put(game: &mut Game, seat: Seat, zone: PlayerZone, name: &str) -> CardId {
    game.add_card_to_zone(seat, zone, card(name))
}

fn leave(game: &mut Game, seat: Seat, name: &str, destination: Destination) {
    game.move_from_battlefield(seat, body(game, seat, name).id, destination)
        .unwrap();
}

fn next_turn(game: &mut Game) {
    game.phase = Phase::End;
    game.advance().unwrap();
}

fn lock_state(game: &Game, label: &str) -> (bool, bool, bool) {
    let own = mana_available(game, One);
    let enemy = mana_available(game, Two);
    let enemy_top = &game
        .player(Two)
        .battlefield
        .iter()
        .find(|b| b.card.name == "Sensei's Divining Top")
        .unwrap()
        .card;
    let activated = game.nonmana_activation_allowed(enemy_top);
    println!("TRACE karn-artifacts|lock|{label}|{own}|{enemy}|{activated}");
    (own, enemy, activated)
}

#[test]
fn karn_artifacts_trace() {
    let mut lock = game(&[KARN, "Forest"], &["Forest", "Sensei's Divining Top"]);
    assert_eq!(lock_state(&lock, "karn"), (true, true, false));
    put(&mut lock, One, PlayerZone::Battlefield, LATTICE);
    assert_eq!(lock_state(&lock, "both"), (true, false, false));
    leave(&mut lock, One, LATTICE, Destination::Graveyard);
    assert_eq!(lock_state(&lock, "lattice-left"), (true, true, false));
    put(&mut lock, One, PlayerZone::Battlefield, LATTICE);
    leave(&mut lock, One, KARN, Destination::Graveyard);
    assert_eq!(lock_state(&lock, "karn-left"), (true, true, true));

    let mut animation = game(&[KARN, LATTICE], &["Forest"]);
    let lattice = body(&animation, One, LATTICE);
    assert!(animation.can_activate_loyalty(One, loyalty(&animation, 0, Targets::None)));
    animation
        .activate_loyalty(One, loyalty(&animation, 0, Targets::Permanent(lattice)))
        .unwrap();
    animation.resolve_top().unwrap();
    for (label, expected) in [
        ("resolved", (true, 6, 6)),
        ("opponent-turn", (true, 6, 6)),
        ("next-turn", (false, 0, 0)),
    ] {
        let lattice = animation
            .player(One)
            .battlefield
            .iter()
            .find(|b| b.id == lattice.id)
            .unwrap();
        let creature = lattice.card.has_type("Creature");
        let (p, t) = lattice.power_toughness().unwrap_or_default();
        assert_eq!((creature, p, t), expected);
        println!("TRACE karn-artifacts|animate|{label}|{creature}|{p}|{t}");
        if label != "next-turn" {
            next_turn(&mut animation);
        }
    }

    for label in ["sideboard", "exile", "declined", "source-left"] {
        let mut actor = player(&[KARN]);
        actor.sideboard = vec![card(LATTICE), card("Forest")];
        actor.exile.push(Card {
            face_down: true,
            ..card("Sol Ring")
        });
        let mut recovery = Game::new([actor, player(&[])]);
        recovery.phase = Phase::Main1;
        let sideboard = recovery.player(One).sideboard[0].game_id.unwrap();
        let hidden = recovery.player(One).exile[0].game_id.unwrap();
        let visible = put(&mut recovery, One, PlayerZone::Exile, "Memnite");
        let foreign = put(&mut recovery, Two, PlayerZone::Exile, "Memnite");
        recovery
            .activate_loyalty(One, loyalty(&recovery, 1, Targets::None))
            .unwrap();
        assert_eq!(recovery.loyalty_artifact_choices(One), [sideboard, visible]);
        assert!(recovery.loyalty_artifact_choices(Two).is_empty());
        assert!(recovery.resolve_loyalty_artifact(Some(hidden)).is_err());
        assert!(recovery.resolve_loyalty_artifact(Some(foreign)).is_err());
        let selected = match label {
            "sideboard" => Some(sideboard),
            "exile" => Some(visible),
            "declined" => None,
            _ => {
                leave(&mut recovery, One, KARN, Destination::Graveyard);
                Some(visible)
            }
        };
        recovery.resolve_loyalty_artifact(selected).unwrap();
        let hand = &recovery.player(One).hand;
        assert_eq!(hand.get(1).and_then(|c| c.game_id), selected);
        let found = hand.get(1).map_or("none", |c| c.name);
        let side = recovery.player(One).sideboard.len();
        let exile = recovery.player(One).exile.len();
        println!("TRACE karn-artifacts|recover|{label}|{found}|{side}|{exile}");
    }
}

#[test]
fn animation_checks_current_types_and_the_original_battlefield_visit() {
    let mut game = game(&[KARN, LATTICE], &["Forest", "Grizzly Bears"]);
    let forest = body(&game, Two, "Forest");
    let bears = body(&game, Two, "Grizzly Bears");
    let play_forest = loyalty(&game, 0, Targets::Permanent(forest));
    let play_bears = loyalty(&game, 0, Targets::Permanent(bears));
    assert!(!game.can_activate_loyalty(One, play_bears));
    game.activate_loyalty(One, play_forest).unwrap();
    leave(&mut game, One, LATTICE, Destination::Graveyard);
    game.resolve_top().unwrap();
    assert_eq!(body(&game, Two, "Forest"), forest);

    put(&mut game, One, PlayerZone::Battlefield, LATTICE);
    next_turn(&mut game);
    next_turn(&mut game);
    game.phase = Phase::Main1;
    game.activate_loyalty(One, play_forest).unwrap();
    leave(&mut game, Two, "Forest", Destination::Exile);
    put(&mut game, Two, PlayerZone::Battlefield, "Forest");
    game.resolve_top().unwrap();
    assert_eq!(game.player(Two).battlefield.len(), 2);

    next_turn(&mut game);
    next_turn(&mut game);
    game.phase = Phase::Main1;
    let forest = body(&game, Two, "Forest");
    game.activate_loyalty(One, loyalty(&game, 0, Targets::Permanent(forest)))
        .unwrap();
    game.resolve_top().unwrap();
    assert!(
        game.player(Two)
            .graveyard
            .iter()
            .any(|c| c.name == "Forest")
    );
}

#[test]
fn registered_sideboard_supplies_karns_resolution_through_normal_deck_loading() {
    let mut deck = DeckList::new("Wish deck", vec![card("Forest"); 30]);
    deck.sideboard = vec![card("Sol Ring"), card(LATTICE)];
    let opponent = DeckList::new("Opponent", vec![card("Mountain"); 30]);
    let mut game = prepare_deck_match([deck, opponent], 42, [AiPolicy::default(); 2]).unwrap();
    let sideboard = game.player(One).sideboard[1].game_id.unwrap();
    assert!(game.card_by_id(sideboard).is_none());
    game.phase = Phase::Main1;
    put(&mut game, One, PlayerZone::Battlefield, KARN);
    game.activate_loyalty(One, loyalty(&game, 1, Targets::None))
        .unwrap();
    game.resolve_top().unwrap();
    assert_eq!(game.card_by_id(sideboard).unwrap().name, LATTICE);
    assert_eq!(game.player(One).hand.last().unwrap().name, LATTICE);
    assert_eq!(game.player(One).sideboard.len(), 1);
}

#[test]
fn lattice_color_conversion_still_applies_to_the_karn_controller() {
    let mut game = game(&[KARN, LATTICE, "Mountain", "Grizzly Bears"], &["Forest"]);
    let bear = body(&game, One, "Grizzly Bears");
    game.cast_main(
        0,
        Target::Creature {
            controller: One,
            id: bear.id,
        },
    )
    .unwrap();
    game.resolve_top().unwrap();
    assert_eq!(
        game.player(One).battlefield[3].power_toughness(),
        Some((5, 5))
    );
}

#[test]
fn animation_expires_when_its_departed_controllers_turn_would_begin() {
    let players = vec![player(&[KARN]), player(&[]), player(&[LATTICE])];
    let mut game = Game::before_table_play(players, One, &[None; 3]).unwrap();
    game.phase = Phase::Main1;
    let lattice = body(&game, Seat::Three, LATTICE);
    game.activate_loyalty(One, loyalty(&game, 0, Targets::Permanent(lattice)))
        .unwrap();
    game.resolve_top().unwrap();
    assert_eq!(
        game.player(Seat::Three).battlefield[0].power_toughness(),
        Some((6, 6))
    );
    next_turn(&mut game);
    assert_eq!(game.active, Two);
    game.concede(One);
    next_turn(&mut game);
    assert_eq!(game.active, Seat::Three);
    assert_eq!(
        game.player(Seat::Three).battlefield[0].power_toughness(),
        Some((6, 6))
    );
    next_turn(&mut game);
    assert_eq!(game.active, Two);
    assert_eq!(
        game.player(Seat::Three).battlefield[0].power_toughness(),
        None
    );
}
