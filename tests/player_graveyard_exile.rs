use forge_native::{
    catalog::Catalog,
    duel::{AiPolicy, PriorityPlay, choose_priority_play, parse_card},
    game::{
        Card, CardFace, Destination, Game, LandOrigin, Phase, Player, Seat,
        Seat::{One, Three, Two},
        Target,
        board_ability::{Play, Targets},
        card_identity::PlayerZone,
        cast_restriction::EntryChoice,
        depths::PermanentRef,
    },
};
use std::sync::OnceLock;

fn card(name: &str) -> Card<'static> {
    static CATALOG: OnceLock<Catalog> = OnceLock::new();
    parse_card(
        CATALOG
            .get_or_init(|| Catalog::installed().unwrap())
            .get(name)
            .unwrap(),
    )
    .unwrap_or_else(|error| panic!("{name}: {error}"))
}

fn fixture() -> Game<'static> {
    let mut game = Game::new([Player::default(), Player::default()]);
    game.phase = Phase::Main1;
    game
}

fn add(game: &mut Game<'static>, seat: Seat, zone: PlayerZone, names: &[&str]) {
    for &name in names {
        game.add_card_to_zone(seat, zone, card(name));
    }
}

fn enter(game: &mut Game<'static>, name: &str) -> PermanentRef {
    let hand = game.player(One).hand.len();
    add(game, One, PlayerZone::Hand, &[name]);
    game.put_from_hand_onto_battlefield(One, hand).unwrap();
    PermanentRef {
        controller: One,
        id: game.player(One).battlefield.last().unwrap().id,
    }
}

fn exile_names(game: &Game, seat: Seat) -> String {
    let mut names: Vec<_> = game
        .player(seat)
        .exile
        .iter()
        .map(|card| card.name)
        .collect();
    names.sort_unstable();
    names.join(",")
}

#[test]
fn bojuka_bog_exiles_only_its_target_players_current_graveyard() {
    let mut game = fixture();
    add(&mut game, One, PlayerZone::Graveyard, &["Island"]);
    add(
        &mut game,
        Two,
        PlayerZone::Graveyard,
        &["Forest", "Grizzly Bears"],
    );
    add(&mut game, One, PlayerZone::Hand, &["Bojuka Bog"]);
    game.play_land(0).unwrap();
    let bog = &game.player(One).battlefield[0];
    assert!(bog.tapped);
    let id = bog.id;
    assert_eq!(game.stack_size(), 1);
    assert!(
        game.choose_entry_card_target(Target::Player(Three))
            .is_err()
    );

    let mut own = game.clone();
    own.choose_entry_card_target(Target::Player(One)).unwrap();
    own.resolve_stack().unwrap();
    assert_eq!(exile_names(&own, One), "Island");
    assert_eq!(own.player(Two).graveyard.len(), 2);

    game.choose_entry_card_target(Target::Player(Two)).unwrap();
    game.move_from_battlefield(One, id, Destination::Hand)
        .unwrap();
    add(&mut game, Two, PlayerZone::Graveyard, &["Lightning Bolt"]);
    game.resolve_top().unwrap();
    let exiled = exile_names(&game, Two);
    assert_eq!(exiled, "Forest,Grizzly Bears,Lightning Bolt");
    assert_eq!(game.player(One).graveyard.len(), 1);
    assert!(game.player(Two).graveyard.is_empty());
    println!(
        "TRACE graveyard-exile|bog|{}|{exiled}|{}",
        game.player(One).graveyard.len(),
        game.player(One).hand.len()
    );
}

#[test]
fn boggart_trawler_and_boggart_bog_apply_their_own_entry_rules() {
    let mut creature = fixture();
    add(
        &mut creature,
        Two,
        PlayerZone::Graveyard,
        &["Grizzly Bears"],
    );
    add(
        &mut creature,
        One,
        PlayerZone::Battlefield,
        &["Swamp", "Swamp", "Swamp"],
    );
    add(&mut creature, One, PlayerZone::Hand, &["Boggart Trawler"]);
    creature.cast_main(0, Target::None).unwrap();
    creature.resolve_top().unwrap();
    creature
        .choose_entry_card_target(Target::Player(Two))
        .unwrap();
    creature.resolve_top().unwrap();
    let exiled = exile_names(&creature, Two);
    assert_eq!(exiled, "Grizzly Bears");
    assert_eq!(
        creature.player(One).battlefield.last().unwrap().card.name,
        "Boggart Trawler"
    );
    println!("TRACE graveyard-exile|trawler|{exiled}");

    for pay in [false, true] {
        let mut land = fixture();
        add(&mut land, Two, PlayerZone::Graveyard, &["Grizzly Bears"]);
        add(&mut land, One, PlayerZone::Hand, &["Boggart Trawler"]);
        land.with_entry_choices(&[(One, EntryChoice::PayLife(pay))], |game| {
            game.play_land_face(LandOrigin::Hand(0), CardFace::Back)
        })
        .unwrap();
        let bog = &land.player(One).battlefield[0];
        assert_eq!(bog.card.name, "Boggart Bog");
        let (life, tapped, stack) = (land.player(One).life, bog.tapped, land.stack_size());
        assert_eq!((life, tapped, stack), (if pay { 17 } else { 20 }, !pay, 0));
        assert_eq!(land.player(Two).graveyard.len(), 1);
        println!("TRACE graveyard-exile|modal-land|{pay}|{life}|{tapped}|{stack}");
    }
}

#[test]
fn gain_of_protection_stops_targeted_graveyard_exile() {
    let mut game = fixture();
    add(&mut game, Two, PlayerZone::Graveyard, &["Grizzly Bears"]);
    enter(&mut game, "Angel of Finality");
    game.choose_entry_card_target(Target::Player(Two)).unwrap();
    add(&mut game, Two, PlayerZone::Hand, &["Teferi's Protection"]);
    game.cast_without_paying(Two, 0, Target::None).unwrap();
    game.resolve_stack().unwrap();
    let remaining = game.player(Two).graveyard.len();
    let exiled = exile_names(&game, Two);
    assert_eq!((remaining, exiled.as_str()), (1, "Teferi's Protection"));
    println!("TRACE graveyard-exile|protected|{remaining}|{exiled}");
}

#[test]
fn tormods_crypt_sacrifices_as_a_cost_and_can_exile_its_own_graveyard() {
    let mut game = fixture();
    add(&mut game, One, PlayerZone::Graveyard, &["Island"]);
    add(&mut game, Two, PlayerZone::Graveyard, &["Forest"]);
    let crypt = enter(&mut game, "Tormod's Crypt");
    game.activate_board_ability(Play {
        source: crypt,
        ability: 0,
        targets: Targets::Player(One),
    })
    .unwrap();
    assert!(game.player(One).battlefield.is_empty());
    let before = game.player(One).graveyard.len();
    assert_eq!(before, 2);
    game.resolve_top().unwrap();
    let exiled = exile_names(&game, One);
    assert_eq!(exiled, "Island,Tormod's Crypt");
    assert_eq!(game.player(Two).graveyard.len(), 1);
    println!(
        "TRACE graveyard-exile|crypt|{before}|{exiled}|{}",
        game.player(Two).graveyard.len()
    );
}

#[test]
fn crypt_incursion_counts_only_creatures_exiled_at_resolution() {
    let mut game = fixture();
    add(
        &mut game,
        Two,
        PlayerZone::Graveyard,
        &["Forest", "Grizzly Bears"],
    );
    add(&mut game, One, PlayerZone::Hand, &["Crypt Incursion"]);
    game.cast_without_paying(One, 0, Target::Player(Two))
        .unwrap();
    add(&mut game, Two, PlayerZone::Graveyard, &["Hill Giant"]);
    game.resolve_top().unwrap();
    let life = game.player(One).life;
    let exiled = exile_names(&game, Two);
    assert_eq!(life, 26);
    assert_eq!(exiled, "Grizzly Bears,Hill Giant");
    let remaining = &game.player(Two).graveyard;
    assert_eq!(remaining.len(), 1);
    assert_eq!(remaining[0].name, "Forest");
    println!(
        "TRACE graveyard-exile|incursion|{life}|{exiled}|{}",
        remaining[0].name
    );
}

#[test]
fn the_heuristic_responds_to_zombify_with_graveyard_exile() {
    for mode in ["crypt", "incursion"] {
        let mut game = fixture();
        game.active = Two;
        let crypt = if mode == "crypt" {
            Some(enter(&mut game, "Tormod's Crypt"))
        } else {
            add(
                &mut game,
                One,
                PlayerZone::Battlefield,
                &["Swamp", "Swamp", "Swamp"],
            );
            add(&mut game, One, PlayerZone::Hand, &["Crypt Incursion"]);
            None
        };
        add(&mut game, Two, PlayerZone::Graveyard, &["Hill Giant"]);
        add(&mut game, Two, PlayerZone::Hand, &["Zombify"]);
        let id = game.player(Two).graveyard[0].graveyard_id.unwrap();
        game.cast_without_paying(
            Two,
            0,
            Target::Graveyard {
                owner: Two,
                first: id,
                second: None,
            },
        )
        .unwrap();
        let mut automatic = game.clone();
        let play = choose_priority_play(&mut game, One, AiPolicy::default()).unwrap();
        if let Some(source) = crypt {
            assert_eq!(
                play,
                PriorityPlay::BoardAbility(Play {
                    source,
                    ability: 0,
                    targets: Targets::Player(Two)
                })
            );
        } else {
            assert_eq!(
                play,
                PriorityPlay::Cast(forge_native::game::CastFrom::Hand(0), Target::Player(Two))
            );
        }
        game.play_priority_action(One, play).unwrap();
        game.resolve_stack().unwrap();
        let life = game.player(One).life;
        let exiled = exile_names(&game, Two);
        let permanents = game.player(Two).battlefield.len();
        automatic.resolve_with_responses().unwrap();
        assert_eq!(automatic.player(One).life, life);
        assert_eq!(exile_names(&automatic, Two), exiled);
        assert!(automatic.player(Two).battlefield.is_empty());
        assert_eq!(
            (life, exiled.as_str(), permanents),
            (if mode == "crypt" { 20 } else { 23 }, "Hill Giant", 0)
        );
        println!("TRACE graveyard-exile|response|{mode}|{life}|{exiled}|{permanents}");
    }
}

#[test]
fn stone_of_erech_checks_the_creatures_controller_and_draws_after_exiling() {
    let mut game = fixture();
    add(
        &mut game,
        One,
        PlayerZone::Battlefield,
        &["Swamp", "Swamp", "Hill Giant", "Silvercoat Lion"],
    );
    add(&mut game, One, PlayerZone::Library, &["Forest"]);
    add(
        &mut game,
        Two,
        PlayerZone::Battlefield,
        &["Grizzly Bears", "Mind Stone"],
    );
    let stone = enter(&mut game, "Stone of Erech");
    for (owner, name) in [
        (One, "Hill Giant"),
        (Two, "Grizzly Bears"),
        (Two, "Mind Stone"),
    ] {
        let id = game
            .player(owner)
            .battlefield
            .iter()
            .find(|b| b.card.name == name)
            .unwrap()
            .id;
        game.destroy_permanent(
            PermanentRef {
                controller: owner,
                id,
            },
            false,
        )
        .unwrap();
    }
    assert_eq!(exile_names(&game, Two), "Grizzly Bears");
    assert_eq!(game.player(Two).graveyard[0].name, "Mind Stone");
    assert_eq!(game.player(One).graveyard[0].name, "Hill Giant");

    let lion = game
        .player(One)
        .battlefield
        .iter()
        .find(|b| b.card.name == "Silvercoat Lion")
        .unwrap()
        .id;
    game.active = Two;
    add(&mut game, Two, PlayerZone::Hand, &["Act of Treason"]);
    game.cast_without_paying(
        Two,
        0,
        Target::Creature {
            controller: One,
            id: lion,
        },
    )
    .unwrap();
    game.resolve_top().unwrap();
    let stolen = game.player(Two).battlefield[0].id;
    game.destroy_permanent(
        PermanentRef {
            controller: Two,
            id: stolen,
        },
        false,
    )
    .unwrap();

    game.activate_board_ability(Play {
        source: stone,
        ability: 0,
        targets: Targets::Player(Two),
    })
    .unwrap();
    game.resolve_stack().unwrap();
    let own_exile = exile_names(&game, One);
    let other_exile = exile_names(&game, Two);
    let drawn = game.player(One).hand[0].name;
    assert_eq!(
        (own_exile.as_str(), other_exile.as_str(), drawn),
        (
            "Silvercoat Lion",
            "Act of Treason,Grizzly Bears,Mind Stone",
            "Forest"
        )
    );
    println!("TRACE graveyard-exile|stone|{own_exile}|{other_exile}|{drawn}");
}

#[test]
fn rest_in_peace_exiles_the_graveyards_of_every_player() {
    let mut game = Game::before_table_play(vec![Player::default(); 3], One, &[None; 3]).unwrap();
    game.phase = Phase::Main1;
    for (seat, name) in [(One, "Plains"), (Two, "Forest"), (Three, "Island")] {
        add(&mut game, seat, PlayerZone::Graveyard, &[name]);
    }
    enter(&mut game, "Rest in Peace");
    game.resolve_stack().unwrap();
    for (seat, name) in [(One, "Plains"), (Two, "Forest"), (Three, "Island")] {
        assert!(game.player(seat).graveyard.is_empty());
        assert_eq!(exile_names(&game, seat), name);
    }
}
