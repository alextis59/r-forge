use forge_native::{
    catalog::Catalog,
    duel::parse_card,
    game::{
        Card, CastFrom, Destination, Game, GameLogEntry, GameLogVerbosity, LibraryChoice, Outcome,
        Phase, Player,
        Seat::{One, Two},
        board_ability::{Play, Targets},
        card_identity::PlayerZone,
        depths::PermanentRef,
        draw::RevealUntilChoice,
    },
    netplay::{
        gui::{
            GuiEvent,
            delta::{DeltaKey, DeltaState, StateProperty},
        },
        match_host::{SnapshotInfo, snapshot_for_viewer},
        object_stream::Value,
    },
};
use std::sync::OnceLock;

const TOMORROW: &str = "Tomorrow, Azami's Familiar";
const SAGES: &str = "Sages of the Anima";
const LICH: &str = "Underrealm Lich";
const ABUNDANCE: &str = "Abundance";
const PAVEL: &str = "Pavel Chekov, First Posting";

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

fn fixture(own: &[&str], other: &[&str], library: &[&str]) -> Game<'static> {
    let mut players = [own, other].map(|board| {
        let mut player = Player::default();
        for &permanent in board {
            player.put_in_play(card(permanent));
        }
        player
    });
    players[0]
        .library
        .extend(library.iter().rev().map(|name| card(name)));
    players[1].library.push(card("Island"));
    let mut game = Game::before_first_upkeep(players, One);
    game.phase = Phase::Main1;
    game.check_state_effects();
    game
}

fn choice(keep: &[usize], rest: &[usize]) -> LibraryChoice {
    LibraryChoice {
        keep: keep.to_vec(),
        rest: rest.to_vec(),
    }
}

fn revealed<'g>(game: &'g Game<'_>) -> Vec<&'g str> {
    let mut names: Vec<_> = game
        .game_log(GameLogVerbosity::High)
        .filter_map(|entry| match entry {
            GameLogEntry::Revealed { player: One, name } => Some(name.as_str()),
            _ => None,
        })
        .collect();
    names.reverse();
    names
}

fn checkpoint(game: &Game, label: &str, stage: &str) {
    checkpoint_with_unordered_bottom(game, label, stage, 0);
}

fn checkpoint_with_unordered_bottom(game: &Game, label: &str, stage: &str, bottom: usize) {
    let player = game.player(One);
    let names = |cards: Vec<&Card>| {
        cards
            .iter()
            .map(|card| card.name)
            .collect::<Vec<_>>()
            .join(",")
    };
    let lich = player
        .battlefield
        .iter()
        .find(|body| body.card.name == LICH);
    let mut library: Vec<_> = player.library.iter().rev().collect();
    let bottom_start = library.len() - bottom;
    library[bottom_start..].sort_unstable_by_key(|card| card.name);
    assert_eq!(game.outcome, Outcome::InProgress);
    println!(
        "TRACE draw-look|{label}|{stage}|{}|{}|{}|{}|{}|{}|{}|{}",
        names(player.hand.iter().collect()),
        names(library),
        names(player.graveyard.iter().rev().collect()),
        player.life,
        lich.is_some_and(|body| body.tapped),
        lich.is_some_and(|body| body.has_indestructible()),
        game.stack_size(),
        revealed(game).join(",")
    );
}

#[test]
fn abundance_takes_the_first_match_and_can_decline_a_draw() {
    let mut game = fixture(
        &[ABUNDANCE],
        &["Underworld Dreams"],
        &[
            "Grizzly Bears",
            "Lightning Bolt",
            "Forest",
            "Swamp",
            "Island",
        ],
    );
    game.draw_cards_with_reveal_until_choices(
        One,
        1,
        [],
        &[RevealUntilChoice::Reveal {
            land: true,
            bottom: Some(&[1, 0]),
        }],
    )
    .unwrap();
    game.check_state_effects();
    let player = game.player(One);
    assert_eq!(player.hand[0].name, "Forest");
    assert!(player.hand[0].revealed_in_hand);
    assert_eq!(game.stack_size(), 0);
    assert_eq!(
        revealed(&game),
        ["Grizzly Bears", "Lightning Bolt", "Forest"]
    );
    assert_eq!(
        player
            .library
            .iter()
            .rev()
            .map(|card| card.name)
            .collect::<Vec<_>>(),
        ["Swamp", "Island", "Lightning Bolt", "Grizzly Bears"]
    );
    checkpoint(&game, "abundance", "land");

    let mut mixed = fixture(
        &[ABUNDANCE],
        &["Underworld Dreams"],
        &["Forest", "Island", "Grizzly Bears", "Swamp"],
    );
    mixed
        .draw_cards_with_reveal_until_choices(
            One,
            2,
            [],
            &[
                RevealUntilChoice::Decline,
                RevealUntilChoice::Reveal {
                    land: false,
                    bottom: Some(&[0]),
                },
            ],
        )
        .unwrap();
    mixed.check_state_effects();
    assert_eq!(mixed.stack_size(), 1);
    assert_eq!(revealed(&mixed), ["Island", "Grizzly Bears"]);
    assert!(!mixed.player(One).hand[0].revealed_in_hand);
    assert!(mixed.player(One).hand[1].revealed_in_hand);
    checkpoint(&mixed, "abundance", "declined-then-nonland");
}

#[test]
fn automatic_reveal_until_chooses_land_when_the_player_needs_mana() {
    let library = ["Forest", "Lightning Bolt", "Island"];
    let mut short = fixture(&[ABUNDANCE], &[], &library);
    short.draw_cards(One, 1);
    assert_eq!(short.player(One).hand[0].name, "Forest");
    assert_eq!(revealed(&short), ["Forest"]);

    let mut enough = fixture(
        &[ABUNDANCE, "Forest", "Island", "Swamp", "Mountain"],
        &[],
        &library,
    );
    enough.draw_cards(One, 1);
    assert_eq!(enough.player(One).hand[0].name, "Lightning Bolt");
    assert_eq!(enough.player(One).public_library_bottom()[0].name, "Forest");
    assert_eq!(revealed(&enough), ["Forest", "Lightning Bolt"]);
}

#[test]
fn abundance_can_reveal_the_whole_library_without_finding_a_match() {
    let mut game = fixture(&[ABUNDANCE], &[], &["Island", "Swamp", "Forest"]);
    game.draw_cards_with_reveal_until_choices(
        One,
        1,
        [],
        &[RevealUntilChoice::Reveal {
            land: false,
            bottom: Some(&[2, 0, 1]),
        }],
    )
    .unwrap();
    assert!(game.player(One).hand.is_empty());
    assert_eq!(revealed(&game), ["Island", "Swamp", "Forest"]);
    assert_eq!(
        game.player(One)
            .library
            .iter()
            .rev()
            .map(|card| card.name)
            .collect::<Vec<_>>(),
        ["Forest", "Island", "Swamp"]
    );
    checkpoint(&game, "abundance", "no-match");

    let mut empty = fixture(&[ABUNDANCE], &[], &[]);
    empty
        .draw_cards_with_reveal_until_choices(
            One,
            1,
            [],
            &[RevealUntilChoice::Reveal {
                land: false,
                bottom: Some(&[]),
            }],
        )
        .unwrap();
    empty.check_state_effects();
    assert!(empty.player(One).hand.is_empty());
    checkpoint(&empty, "abundance", "empty-library");
}

#[test]
fn pavel_randomizes_only_the_remainder_after_a_higher_ranked_replacement_is_declined() {
    let mut permutations = std::collections::BTreeSet::new();
    for seed in 0..12 {
        let mut game = fixture(
            &[PAVEL, ABUNDANCE],
            &[],
            &["Grizzly Bears", "Lightning Bolt", "Forest", "Swamp"],
        );
        game.set_random_seed(seed);
        let order = [1, 0].map(|index| PermanentRef {
            controller: One,
            id: game.player(One).battlefield[index].id,
        });
        game.draw_cards_with_reveal_until_choices(
            One,
            1,
            [&order[..]],
            &[
                RevealUntilChoice::Decline,
                RevealUntilChoice::Reveal {
                    land: true,
                    bottom: None,
                },
            ],
        )
        .unwrap();
        let player = game.player(One);
        assert_eq!(player.hand[0].name, "Forest");
        assert_eq!(player.library.last().unwrap().name, "Swamp");
        assert!(player.public_library_bottom().is_empty());
        assert_eq!(
            revealed(&game),
            ["Grizzly Bears", "Lightning Bolt", "Forest"]
        );
        permutations.insert([player.library[0].name, player.library[1].name]);
        if seed == 0 {
            checkpoint_with_unordered_bottom(&game, "pavel", "after-decline", 2);
        }
    }
    assert_eq!(permutations.len(), 2);
}

#[test]
fn rejected_reveal_until_choices_leave_the_library_and_reveals_unchanged() {
    let mut game = fixture(
        &[ABUNDANCE],
        &[],
        &["Forest", "Island", "Grizzly Bears", "Swamp"],
    );
    let original = game
        .player(One)
        .library
        .iter()
        .map(|card| card.game_id)
        .collect::<Vec<_>>();
    let first = RevealUntilChoice::Reveal {
        land: true,
        bottom: None,
    };
    let invalid = RevealUntilChoice::Reveal {
        land: false,
        bottom: Some(&[1]),
    };
    for (count, choices) in [
        (2, vec![first, invalid]),
        (2, vec![first]),
        (1, vec![first, first]),
    ] {
        assert!(
            game.draw_cards_with_reveal_until_choices(One, count, [], &choices)
                .is_err()
        );
        assert_eq!(
            game.player(One)
                .library
                .iter()
                .map(|card| card.game_id)
                .collect::<Vec<_>>(),
            original
        );
        assert!(game.player(One).hand.is_empty());
        assert!(revealed(&game).is_empty());
    }
    let mut random = fixture(&[PAVEL], &[], &["Grizzly Bears", "Forest"]);
    assert_eq!(
        random.draw_cards_with_reveal_until_choices(
            One,
            1,
            [],
            &[RevealUntilChoice::Reveal {
                land: true,
                bottom: Some(&[0])
            }]
        ),
        Err("the remainder must be randomized"),
    );
    assert!(revealed(&random).is_empty());
}

#[test]
fn tomorrow_uses_the_chosen_card_and_bottom_order_without_drawing() {
    let mut game = fixture(
        &[TOMORROW],
        &["Underworld Dreams"],
        &["Forest", "Lightning Bolt", "Island", "Swamp", "Mountain"],
    );
    game.draw_cards_with_library_choices(One, 1, &[choice(&[1], &[2, 0])])
        .unwrap();
    game.check_state_effects();
    assert_eq!(game.player(One).hand[0].name, "Lightning Bolt");
    assert!(!game.player(One).hand[0].revealed_in_hand);
    assert_eq!(game.stack_size(), 0);
    assert_eq!(
        game.player(One)
            .library
            .iter()
            .rev()
            .map(|card| card.name)
            .collect::<Vec<_>>(),
        ["Swamp", "Mountain", "Island", "Forest"]
    );
    checkpoint(&game, "tomorrow", "selected");

    let mut short = fixture(&[TOMORROW], &[], &["Forest"]);
    short.draw_cards(One, 3);
    short.check_state_effects();
    assert_eq!(short.player(One).hand.len(), 1);
    assert!(short.player(One).library.is_empty());
    checkpoint(&short, "tomorrow", "short-library");
}

#[test]
fn invalid_or_unused_choices_roll_back_the_entire_draw_batch() {
    let mut game = fixture(
        &[TOMORROW],
        &[],
        &["Forest", "Lightning Bolt", "Island", "Swamp"],
    );
    let original = game
        .player(One)
        .library
        .iter()
        .map(|card| card.game_id)
        .collect::<Vec<_>>();
    for (count, choices) in [
        (2, vec![choice(&[1], &[0, 2]), choice(&[2], &[0, 2])]),
        (2, vec![choice(&[1], &[0, 2])]),
        (1, vec![choice(&[1], &[0, 2]), choice(&[0], &[1, 2])]),
    ] {
        assert!(
            game.draw_cards_with_library_choices(One, count, &choices)
                .is_err()
        );
        assert_eq!(
            game.player(One)
                .library
                .iter()
                .map(|card| card.game_id)
                .collect::<Vec<_>>(),
            original
        );
        assert!(game.player(One).hand.is_empty());
    }
}

#[test]
fn sages_reveals_three_and_moves_every_creature_to_hand() {
    let mut game = fixture(
        &[SAGES],
        &["Underworld Dreams"],
        &["Grizzly Bears", "Forest", "Llanowar Elves", "Swamp"],
    );
    assert!(
        game.draw_cards_with_library_choices(One, 1, &[choice(&[0, 1], &[2])])
            .is_err()
    );
    game.draw_cards(One, 1);
    game.check_state_effects();
    let player = game.player(One);
    assert_eq!(
        player.hand.iter().map(|card| card.name).collect::<Vec<_>>(),
        ["Llanowar Elves", "Grizzly Bears"]
    );
    assert!(player.hand.iter().all(|card| card.revealed_in_hand));
    assert_eq!(player.public_library_bottom()[0].name, "Forest");
    assert_eq!(game.stack_size(), 0);
    assert_eq!(
        revealed(&game),
        ["Grizzly Bears", "Forest", "Llanowar Elves"]
    );
    checkpoint(&game, "sages", "creatures");

    let mut none = fixture(&[SAGES], &[], &["Forest", "Island", "Swamp", "Mountain"]);
    none.draw_cards_with_library_choices(One, 1, &[choice(&[], &[1, 0, 2])])
        .unwrap();
    assert!(none.player(One).hand.is_empty());
    assert!(none.player(One).public_library_bottom().is_empty());
    checkpoint(&none, "sages", "no-creatures");
}

#[test]
fn public_reveals_reach_the_other_player_and_survive_hidden_sampling() {
    let mut game = fixture(
        &[SAGES],
        &[],
        &[
            "Grizzly Bears",
            "Forest",
            "Llanowar Elves",
            "Swamp",
            "Plains",
        ],
    );
    game.add_card_to_zone(One, PlayerZone::Hand, card("Lightning Bolt"));
    game.draw_cards(One, 1);
    let snapshot = snapshot_for_viewer(
        &game,
        &SnapshotInfo {
            id: 1,
            title: &"Draw replacement".into(),
            players: &["One".into(), "Two".into()],
            viewer: Two,
        },
        0,
    )
    .unwrap();
    let decoded = GuiEvent::with_game_snapshot(0, &snapshot)
        .unwrap()
        .game_snapshot()
        .unwrap();
    let state = DeltaState::from_snapshot(decoded).unwrap();
    for (card, expected) in
        game.player(One)
            .hand
            .iter()
            .zip(["", "Llanowar Elves", "Grizzly Bears"])
    {
        let key = DeltaKey::Card(card.game_id.unwrap().get() as i32);
        assert!(
            matches!(state.property(key, "Name"), Some(StateProperty::Data(value))
            if matches!(value.as_ref(), Value::Text(name) if *name == expected.into()))
        );
    }
    for seed in 0..8 {
        let sample = game.sample_hidden_for(Two, seed);
        let player = sample.player(One);
        assert_eq!(player.hand[1].name, "Llanowar Elves");
        assert_eq!(player.hand[2].name, "Grizzly Bears");
        assert_eq!(player.library[0].name, "Forest");
    }
}

#[test]
fn lich_moves_the_rest_to_the_graveyard_and_protects_itself_on_resolution() {
    let mut game = fixture(
        &[LICH],
        &["Mountain", "Underworld Dreams"],
        &["Forest", "Lightning Bolt", "Island", "Swamp"],
    );
    game.draw_cards_with_library_choices(One, 1, &[choice(&[1], &[0, 2])])
        .unwrap();
    game.check_state_effects();
    assert_eq!(game.player(One).hand[0].name, "Lightning Bolt");
    assert_eq!(game.player(One).graveyard.len(), 2);
    assert_eq!(game.stack_size(), 0);
    checkpoint(&game, "lich", "looked");
    let source = PermanentRef {
        controller: One,
        id: game.player(One).battlefield[0].id,
    };
    game.add_card_to_zone(Two, PlayerZone::Hand, card("Lightning Bolt"));
    game.cast_with_priority(Two, CastFrom::Hand(0), source.target(), 0)
        .unwrap();
    game.activate_board_ability(Play {
        source,
        ability: 0,
        targets: Targets::All,
    })
    .unwrap();
    assert_eq!(game.player(One).life, 16);
    assert!(!game.player(One).battlefield[0].tapped);
    checkpoint(&game, "lich", "paid");
    game.resolve_top().unwrap();
    assert!(game.player(One).battlefield[0].tapped);
    assert!(game.player(One).battlefield[0].has_indestructible());
    checkpoint(&game, "lich", "protected");
    game.resolve_top().unwrap();
    assert_eq!(game.player(One).battlefield[0].id, source.id);
    checkpoint(&game, "lich", "survived");
    while game.active == One {
        game.advance().unwrap();
    }
    assert!(!game.player(One).battlefield[0].has_indestructible());
    checkpoint(&game, "lich", "expired");
}

#[test]
fn lich_does_not_transfer_a_pending_ability_to_a_new_battlefield_visit() {
    let mut game = fixture(&[LICH], &[], &["Island"]);
    let source = PermanentRef {
        controller: One,
        id: game.player(One).battlefield[0].id,
    };
    game.activate_board_ability(Play {
        source,
        ability: 0,
        targets: Targets::All,
    })
    .unwrap();
    game.move_from_battlefield(One, source.id, Destination::Hand)
        .unwrap();
    game.put_from_hand_onto_battlefield(One, 0).unwrap();
    game.resolve_top().unwrap();
    let body = &game.player(One).battlefield[0];
    assert_eq!(game.player(One).life, 16);
    assert!(!body.tapped && !body.has_indestructible());
    checkpoint(&game, "lich", "new-visit");
}

#[test]
fn heuristic_response_saves_lich_from_lethal_damage() {
    let mut game = fixture(&[LICH], &["Mountain"], &["Island"]);
    let target = PermanentRef {
        controller: One,
        id: game.player(One).battlefield[0].id,
    }
    .target();
    game.add_card_to_zone(Two, PlayerZone::Hand, card("Lightning Bolt"));
    game.cast_with_priority(Two, CastFrom::Hand(0), target, 0)
        .unwrap();
    game.resolve_with_responses().unwrap();
    assert_eq!(game.player(One).life, 16);
    assert!(game.player(One).battlefield[0].has_indestructible());
}
