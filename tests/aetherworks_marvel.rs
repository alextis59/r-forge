use forge_native::{
    catalog::Catalog,
    duel::{main_phase_with_limit, parse_card},
    game::{
        Card, Destination, Game, InPlay, Phase, Player, Seat,
        Seat::{One, Two},
        Target,
        board_ability::{Play, Targets},
        depths::PermanentRef,
        library_play::{Cast, WindowCast},
    },
};
use std::sync::OnceLock;

const MARVEL: &str = "Aetherworks Marvel";
const PUZZLE: &str = "Woodweaver's Puzzleknot";
const DRAGON: &str = "Shivan Dragon";
const CAGE: &str = "Grafdigger's Cage";
const LIBRARY: [&str; 8] = [
    "Mountain",
    "Swamp",
    "Forest",
    "Island",
    DRAGON,
    "Grizzly Bears",
    "Hill Giant",
    "Plains",
];

fn card(name: &str) -> Card<'static> {
    static CATALOG: OnceLock<Catalog> = OnceLock::new();
    let catalog = CATALOG.get_or_init(|| Catalog::installed().unwrap());
    parse_card(catalog.get(name).unwrap()).unwrap_or_else(|error| panic!("{name}: {error}"))
}

fn player(board: &[&str], hand: &[&str]) -> Player<'static> {
    let mut player = Player::default();
    for name in board {
        player.put_in_play(card(name));
    }
    player.hand = hand.iter().map(|name| card(name)).collect();
    player
}

fn fixture(enemy: &[&str]) -> Game<'static> {
    let mut actor = player(&["Forest"; 9], &[MARVEL, PUZZLE]);
    actor.library = LIBRARY.map(card).into();
    let mut game = Game::before_first_upkeep([actor, player(enemy, &[])], One);
    game.phase = Phase::Main1;
    game.check_state_effects();
    game
}

fn permanent<'g>(game: &'g Game<'static>, seat: Seat, name: &str) -> &'g InPlay<'static> {
    game.player(seat)
        .battlefield
        .iter()
        .find(|body| body.card.name == name)
        .unwrap_or_else(|| panic!("{name} absent for {seat:?}"))
}

fn play(game: &Game<'static>, name: &str) -> Play {
    Play {
        source: PermanentRef {
            controller: One,
            id: permanent(game, One, name).id,
        },
        ability: 0,
        targets: Targets::All,
    }
}

fn cast_artifacts(game: &mut Game<'static>) {
    game.cast_main(0, Target::None).unwrap();
    game.resolve_top().unwrap();
    game.cast_main(0, Target::None).unwrap();
    game.resolve_stack().unwrap();
}

fn power_marvel(game: &mut Game<'static>) {
    cast_artifacts(game);
    game.activate_board_ability(play(game, PUZZLE)).unwrap();
    game.resolve_stack().unwrap();
    game.activate_board_ability(play(game, MARVEL)).unwrap();
}

fn trace(game: &Game<'static>, name: &str) {
    let p = game.player(One);
    let lib = p.library.last().map_or("-", |c| c.name);
    println!(
        "TRACE marvel|{name}|{}|{}|{}|{}|{}|{}|{}|{}|{lib}",
        p.life,
        p.energy,
        permanent(game, One, MARVEL).tapped,
        p.graveyard.iter().any(|c| c.name == PUZZLE),
        game.stack_size(),
        game.stack_cards().any(|c| c.name == DRAGON),
        p.battlefield.iter().any(|b| b.card.name == DRAGON),
        p.library.len(),
    );
}

#[test]
fn marvel_trace() {
    let mut game = fixture(&[]);
    cast_artifacts(&mut game);
    trace(&game, "entry");
    assert_eq!((game.player(One).life, game.player(One).energy), (23, 3));
    assert!(game.activate_board_ability(play(&game, MARVEL)).is_err());
    assert!(!permanent(&game, One, MARVEL).tapped);
    game.activate_board_ability(play(&game, PUZZLE)).unwrap();
    trace(&game, "paid");
    game.resolve_top().unwrap();
    trace(&game, "marvel-trigger");
    assert_eq!(game.player(One).energy, 4);
    game.resolve_top().unwrap();
    trace(&game, "puzzle-resolved");
    assert_eq!((game.player(One).life, game.player(One).energy), (26, 7));
    game.activate_board_ability(play(&game, MARVEL)).unwrap();
    trace(&game, "spin-activated");
    game.resolve_library_window(One, |cards| {
        assert_eq!(cards.len(), 6);
        assert_eq!(cards[0].name, "Forest");
        let depth = cards.iter().rev().position(|c| c.name == DRAGON).unwrap();
        Some(WindowCast {
            depth,
            cast: Cast::default(),
        })
    })
    .unwrap();
    trace(&game, "dragon-cast");
    let p = game.player(One);
    assert_eq!(p.energy, 1);
    assert!(
        p.battlefield
            .iter()
            .filter(|b| b.card.is_land())
            .all(|b| b.tapped)
    );
    assert_eq!(
        &p.library[p.library.len() - 2..]
            .iter()
            .map(|c| c.name)
            .collect::<Vec<_>>(),
        &["Mountain", "Swamp"]
    );
    let mut bottom: Vec<_> = p.library.iter().take(5).map(|c| c.name).collect();
    bottom.sort_unstable();
    assert_eq!(
        bottom,
        ["Forest", "Grizzly Bears", "Hill Giant", "Island", "Plains"]
    );
    game.resolve_top().unwrap();
    trace(&game, "dragon-resolved");
    assert_eq!(
        permanent(&game, One, DRAGON).power_toughness(),
        Some((5, 5))
    );

    let mut decline = fixture(&[]);
    power_marvel(&mut decline);
    decline.resolve_library_window(One, |_| None).unwrap();
    trace(&decline, "declined");
}

#[test]
fn decline_and_invalid_choices_preserve_the_cost_and_hidden_library() {
    let mut game = fixture(&[]);
    power_marvel(&mut game);
    assert!(
        game.resolve_library_window(Two, |_| panic!("opponent saw the looked-at cards"))
            .is_err()
    );
    for depth in [0, 6] {
        assert!(
            game.resolve_library_window(One, |_| Some(WindowCast {
                depth,
                cast: Cast::default()
            }))
            .is_err()
        );
        assert_eq!(game.stack_size(), 1);
        assert_eq!(game.player(One).energy, 1);
        assert!(permanent(&game, One, MARVEL).tapped);
        assert_eq!(
            game.player(One)
                .library
                .iter()
                .map(|c| c.name)
                .collect::<Vec<_>>(),
            LIBRARY
        );
    }
    game.resolve_library_window(One, |_| None).unwrap();
    assert_eq!(game.stack_size(), 0);
    assert_eq!(game.player(One).library.len(), 8);
    assert_eq!(game.player(One).library.last().unwrap().name, "Swamp");
    assert!(
        game.player(One).library[..6]
            .iter()
            .any(|c| c.name == DRAGON)
    );
    assert!(game.known_library_top(One, Two).is_none());
}

#[test]
fn normal_cast_restrictions_and_source_departure_apply_to_the_free_spell() {
    let mut blocked = fixture(&[CAGE]);
    power_marvel(&mut blocked);
    assert!(
        blocked
            .resolve_library_window(One, |_| Some(WindowCast {
                depth: 3,
                cast: Cast::default()
            }))
            .is_err()
    );
    blocked.resolve_stack().unwrap();
    assert_eq!(blocked.player(One).library.last().unwrap().name, "Swamp");
    assert_eq!(blocked.player(One).energy, 1);

    let mut game = fixture(&[]);
    power_marvel(&mut game);
    game.move_from_battlefield(One, play(&game, MARVEL).source.id, Destination::Graveyard)
        .unwrap();
    game.resolve_top().unwrap();
    assert_eq!(game.player(One).energy, 2);
    game.resolve_stack().unwrap();
    assert_eq!(
        permanent(&game, One, DRAGON).power_toughness(),
        Some((5, 5))
    );
}

#[test]
fn blocked_life_gain_does_not_prevent_energy() {
    let mut game = fixture(&["Sulfuric Vortex"]);
    power_marvel(&mut game);
    assert_eq!((game.player(One).life, game.player(One).energy), (20, 1));
}

#[test]
fn simultaneous_deaths_include_marvel_and_tokens_but_exclude_opposing_permanents() {
    let mut p = player(
        &["Plains", "Plains", MARVEL, PUZZLE],
        &["Raise the Alarm", "Planar Cleansing"],
    );
    for _ in 0..6 {
        p.put_in_play(card("Plains"));
    }
    let mut game = Game::new([p, player(&["Grizzly Bears", MARVEL], &[])]);
    game.phase = Phase::Main1;
    game.cast_main(0, Target::None).unwrap();
    game.resolve_stack().unwrap();
    game.cast_main(0, Target::None).unwrap();
    game.resolve_top().unwrap();
    assert_eq!(game.stack_size(), 6);
    game.resolve_stack().unwrap();
    assert_eq!(game.player(One).energy, 4);
    assert_eq!(game.player(Two).energy, 2);
    assert_eq!(
        game.player(One)
            .graveyard
            .iter()
            .filter(|c| c.is_token)
            .count(),
        0
    );
}

#[test]
fn exile_replacements_prevent_the_energy_trigger() {
    let mut game = Game::new([
        player(&[MARVEL, PUZZLE], &[]),
        player(&["Leyline of the Void"], &[]),
    ]);
    game.phase = Phase::Main1;
    game.move_from_battlefield(One, play(&game, PUZZLE).source.id, Destination::Graveyard)
        .unwrap();
    assert_eq!(game.stack_size(), 0);
    assert_eq!(game.player(One).exile[0].name, PUZZLE);
    assert_eq!(game.player(One).energy, 0);
}

#[test]
fn ai_uses_puzzleknot_energy_to_cast_its_best_free_spell() {
    let mut game = fixture(&[]);
    main_phase_with_limit(&mut game, Default::default(), 10).unwrap();
    let p = game.player(One);
    assert!(
        p.battlefield.iter().any(|b| b.card.name == DRAGON),
        "energy {}, hand {:?}, battlefield {:?}, graveyard {:?}",
        p.energy,
        p.hand.iter().map(|c| c.name).collect::<Vec<_>>(),
        p.battlefield
            .iter()
            .map(|b| (b.card.name, b.tapped))
            .collect::<Vec<_>>(),
        p.graveyard.iter().map(|c| c.name).collect::<Vec<_>>()
    );
    assert_eq!(
        permanent(&game, One, DRAGON).power_toughness(),
        Some((5, 5))
    );
    assert_eq!(game.player(One).energy, 1);
}

#[test]
#[ignore = "local warmed benchmark"]
fn marvel_benchmark() {
    for batch in 0..9 {
        let mut player = player(&[MARVEL], &[]);
        player
            .library
            .extend(LIBRARY[2..].iter().map(|name| card(name)));
        player.energy = 600;
        let mut game = Game::before_first_upkeep([player, Player::default()], One);
        game.phase = Phase::Main1;
        let mut elapsed = 0;
        for _ in 0..100 {
            let ability = play(&game, MARVEL);
            let start = std::time::Instant::now();
            game.activate_board_ability(ability).unwrap();
            game.resolve_top().unwrap();
            game.resolve_top().unwrap();
            elapsed += start.elapsed().as_nanos();
            let dragon = permanent(&game, One, DRAGON).id;
            game.move_from_battlefield(One, dragon, Destination::Library(0))
                .unwrap();
            game.move_from_battlefield(One, ability.source.id, Destination::Hand)
                .unwrap();
            game.put_from_hand_onto_battlefield(One, 0).unwrap();
        }
        assert_eq!(game.player(One).energy, 0);
        assert_eq!(game.player(One).library.len(), 6);
        assert_eq!(game.stack_size(), 0);
        if batch >= 2 {
            println!("BENCH {elapsed}");
        }
    }
}
