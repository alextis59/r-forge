use forge_native::{
    catalog::Catalog,
    duel::parse_card,
    game::{
        Card, Game, GameLogEntry, GameLogVerbosity, Phase, Player,
        Seat::{One, Two},
        Target,
        board_ability::{Play, Targets},
        card_identity::PlayerZone,
        depths::PermanentRef,
    },
};
use std::{collections::BTreeSet, sync::OnceLock};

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

fn fixture(lands: &[&str], library: &[&str], treasure: bool) -> Game<'static> {
    let mut player = Player::default();
    player
        .library
        .extend(library.iter().rev().map(|name| card(name)));
    for name in lands {
        player.put_in_play(card(name));
    }
    let mut game = Game::new([player, Player::default()]);
    game.phase = Phase::Main1;
    if treasure {
        let token = parse_card("Name:Test Treasure\nManaCost:0\nTypes:Instant\nA:SP$ Token | TokenScript$ c_a_treasure_sac\n").unwrap();
        game.add_card_to_zone(One, PlayerZone::Hand, token);
        game.cast_without_paying(One, 0, Target::None).unwrap();
        game.resolve_stack().unwrap();
    }
    game
}

fn cast(game: &mut Game<'static>, name: &str, target: Target) {
    let index = game.player(One).hand.len();
    game.add_card_to_zone(One, PlayerZone::Hand, card(name));
    game.cast_main(index, target).unwrap();
}

fn names<'a, 'script: 'a>(cards: impl IntoIterator<Item = &'a Card<'script>>) -> String {
    cards
        .into_iter()
        .map(|card| card.name)
        .collect::<Vec<_>>()
        .join(",")
}

fn trace(game: &Game<'static>, label: &str) {
    let player = game.player(One);
    println!(
        "TRACE seek|{label}|{}|{}|{}",
        names(&player.hand),
        names(player.library.iter().rev()),
        player.has_unlimited_hand()
    );
}

#[test]
fn pirates_landing_uses_the_mana_actually_paid_and_skips_non_pirates() {
    for (paid, has_pirate) in [(false, true), (true, true), (true, false)] {
        let library: &[_] = if has_pirate {
            &["Island", "Goblin Trailblazer", "Swamp"]
        } else {
            &["Island", "Swamp"]
        };
        let mut game = fixture(if paid { &[] } else { &["Mountain"] }, library, paid);
        cast(&mut game, "Pirate's Landing", Target::None);
        game.resolve_top().unwrap();
        let player = game.player(One);
        assert_eq!(
            names(&player.hand),
            if !paid {
                "Island"
            } else if has_pirate {
                "Goblin Trailblazer"
            } else {
                ""
            }
        );
        assert_eq!(
            names(player.library.iter().rev()),
            if paid {
                "Island,Swamp"
            } else {
                "Goblin Trailblazer,Swamp"
            }
        );
        assert_eq!(game.game_log(GameLogVerbosity::High).count(), 0);
        trace(&game, &format!("pirates-landing-{paid}-{has_pirate}"));
    }
}

#[test]
fn devour_intellect_switches_chooser_and_visibility() {
    for (paid, nonland) in [(false, true), (true, true), (true, false)] {
        let mut game = fixture(if paid { &[] } else { &["Swamp"] }, &[], paid);
        game.add_card_to_zone(Two, PlayerZone::Hand, card("Island"));
        if nonland {
            game.add_card_to_zone(Two, PlayerZone::Hand, card("Shock"));
        }
        cast(&mut game, "Devour Intellect", Target::Player(Two));
        if paid {
            assert!(game.resolve_revealed_discard(Some(0)).is_err());
            assert_eq!(game.stack_size(), 1);
            game.resolve_revealed_discard(nonland.then_some(1)).unwrap();
        } else {
            assert!(game.resolve_revealed_discard(Some(1)).is_err());
            game.resolve_top_choosing_discards(|hand, count| {
                assert_eq!((names(hand), count), ("Island,Shock".into(), 1));
                vec![0]
            })
            .unwrap();
        }
        let hand = names(&game.player(Two).hand);
        let graveyard = names(&game.player(Two).graveyard);
        let reveals = game
            .game_log(GameLogVerbosity::High)
            .filter(|entry| matches!(entry, GameLogEntry::Revealed { player: Two, .. }))
            .count();
        assert_eq!(
            (hand.as_str(), graveyard.as_str(), reveals),
            match (paid, nonland) {
                (false, _) => ("Shock", "Island", 0),
                (true, true) => ("Island", "Shock", 2),
                (true, false) => ("Island", "", 1),
            }
        );
        println!("TRACE seek|devour-{paid}-{nonland}|{hand}|{graveyard}");
    }
}

#[test]
fn bounty_uses_hand_contents_on_resolution_and_seeks_each_type_separately() {
    for has_land in [false, true] {
        let library: &[_] = if has_land {
            &["Shock", "Island", "Grizzly Bears"]
        } else {
            &["Shock", "Island"]
        };
        let mut game = fixture(&["Island"; 3], library, false);
        cast(&mut game, "Bounty of the Deep", Target::None);
        if has_land {
            game.add_card_to_zone(One, PlayerZone::Hand, card("Forest"));
        }
        game.resolve_top().unwrap();
        assert_eq!(
            names(&game.player(One).hand),
            if has_land {
                "Forest,Shock,Grizzly Bears"
            } else {
                "Island,Shock"
            }
        );
        trace(&game, &format!("bounty-{has_land}"));
    }
}

#[test]
fn seek_new_knowledge_sees_the_new_hand_before_bottoming_a_card() {
    let mut game = fixture(
        &["Island"; 2],
        &["Shock", "Island", "Grizzly Bears", "Forest"],
        false,
    );
    game.add_card_to_zone(One, PlayerZone::Hand, card("Mountain"));
    cast(&mut game, "Seek New Knowledge", Target::None);
    assert!(game.resolve_top_choosing_returns(|_, _| vec![99]).is_err());
    assert_eq!(names(&game.player(One).hand), "Mountain");
    game.resolve_top_choosing_returns(|hand, n| {
        assert_eq!((names(hand), n), ("Mountain,Shock,Grizzly Bears".into(), 1));
        vec![1]
    })
    .unwrap();
    assert_eq!(names(&game.player(One).hand), "Mountain,Grizzly Bears");
    assert_eq!(
        names(game.player(One).library.iter().rev()),
        "Island,Forest,Shock"
    );
    trace(&game, "knowledge");
    let mut game = fixture(
        &["Island"; 4],
        &["Shock", "Island", "Grizzly Bears", "Forest"],
        false,
    );
    game.add_card_to_zone(One, PlayerZone::Hand, card("Mountain"));
    cast(&mut game, "Amass the Components", Target::None);
    game.resolve_top_choosing_returns(|hand, n| {
        assert_eq!(
            (names(hand), n),
            ("Mountain,Shock,Island,Grizzly Bears".into(), 1)
        );
        vec![1]
    })
    .unwrap();
    assert_eq!(
        names(&game.player(One).hand),
        "Mountain,Island,Grizzly Bears"
    );
    assert_eq!(names(game.player(One).library.iter().rev()), "Forest,Shock");
    trace(&game, "amass");
}

#[test]
fn choice_of_fortunes_offers_the_sought_cards_and_keeps_an_unlimited_hand() {
    for redraw in [false, true] {
        let mut game = fixture(&["Island"; 3], &["Shock", "Grizzly Bears"], false);
        for _ in 0..7 {
            game.add_card_to_zone(One, PlayerZone::Hand, card("Forest"));
        }
        cast(&mut game, "Choice of Fortunes", Target::None);
        game.resolve_top_choosing_seek_redraw(|seat, sought| {
            assert_eq!(seat, One);
            assert_eq!(names(sought.iter().copied()), "Shock,Grizzly Bears");
            redraw
        })
        .unwrap();
        let player = game.player(One);
        assert!(player.has_unlimited_hand());
        assert!(player.library.is_empty());
        let mut sought: Vec<_> = player.hand[7..].iter().map(|card| card.name).collect();
        sought.sort_unstable();
        assert_eq!(sought, ["Grizzly Bears", "Shock"]);
        game.phase = Phase::End;
        game.advance().unwrap();
        assert_eq!(game.player(One).hand.len(), 9);
        println!(
            "TRACE seek|fortunes-{redraw}|{}|{}|{}",
            game.player(One).hand.len(),
            sought.join(","),
            game.player(One).has_unlimited_hand()
        );
    }
}

#[test]
fn seeded_seek_can_select_every_candidate_without_reordering_the_rest() {
    let mut found = BTreeSet::new();
    let library = [
        "Goblin Trailblazer",
        "Island",
        "Spectral Sailor",
        "Mountain",
        "Brazen Freebooter",
    ];
    for seed in 0..32 {
        let mut game = fixture(&[], &library, true);
        game.set_random_seed(seed);
        cast(&mut game, "Pirate's Landing", Target::None);
        game.resolve_top().unwrap();
        let sought = game.player(One).hand[0].name;
        found.insert(sought);
        assert_eq!(
            names(game.player(One).library.iter().rev()),
            library
                .into_iter()
                .filter(|name| *name != sought)
                .collect::<Vec<_>>()
                .join(",")
        );
    }
    assert_eq!(
        found,
        BTreeSet::from(["Goblin Trailblazer", "Spectral Sailor", "Brazen Freebooter"])
    );
}

#[test]
fn vexyr_triggers_once_for_multiple_sought_cards_and_skips_a_failed_seek() {
    for (library, expected) in [(&["Shock", "Island"][..], 1), (&[][..], 0)] {
        let mut game = fixture(
            &["Island", "Island", "Island", "Vexyr, Ich-Tekik's Heir"],
            library,
            false,
        );
        cast(&mut game, "Bounty of the Deep", Target::None);
        game.resolve_top().unwrap();
        assert_eq!(game.stack_size(), expected);
        assert!(
            game.player(One)
                .battlefield
                .iter()
                .all(|body| !body.card.is_token)
        );
        game.resolve_stack().unwrap();
        let golems: Vec<_> = game
            .player(One)
            .battlefield
            .iter()
            .filter(|body| body.card.is_token && body.card.has_type("Golem"))
            .collect();
        assert_eq!(golems.len(), expected);
        for golem in &golems {
            assert_eq!(golem.power_toughness(), Some((3, 3)));
            assert!(golem.card.has_type("Artifact") && golem.card.has_type("Phyrexian"));
            assert!(golem.keywords().vigilance);
        }
        println!(
            "TRACE seek|vexyr-{expected}|{}|{}",
            game.player(One).hand.len(),
            golems.len()
        );
    }
}

#[test]
fn gate_seeks_once_even_if_its_controller_can_pay_again() {
    let mut game = fixture(&["Mountain"; 4], &["Island", "Shock"], false);
    game.add_card_to_zone(One, PlayerZone::Hand, card("Gate to Tumbledown"));
    game.play_land(0).unwrap();
    let body = game.player(One).battlefield.last().unwrap();
    let source = PermanentRef {
        controller: One,
        id: body.id,
    };
    assert!(body.tapped);
    let play = Play {
        source,
        ability: 0,
        targets: Targets::All,
    };
    assert!(game.activate_board_ability(play).is_err());
    for _ in 0..2 {
        game.phase = Phase::End;
        game.advance().unwrap();
    }
    game.activate_board_ability(play).unwrap();
    assert!(game.player(One).hand.is_empty());
    game.resolve_top().unwrap();
    assert_eq!(names(&game.player(One).hand), "Shock");
    assert!(game.player(One).battlefield.last().unwrap().tapped);
    for _ in 0..2 {
        game.phase = Phase::End;
        game.advance().unwrap();
    }
    assert!(game.activate_board_ability(play).is_err());
    trace(&game, "gate");
}

#[test]
fn exhaust_seek_finds_a_spacecraft_once() {
    let mut game = fixture(
        &["Plains", "Plains", "Plains", "Plains", "Stoic Star-Captain"],
        &["Island", "Rescue Skiff", "Forest"],
        false,
    );
    let source = PermanentRef {
        controller: One,
        id: game.player(One).battlefield.last().unwrap().id,
    };
    let play = Play {
        source,
        ability: 0,
        targets: Targets::All,
    };
    game.activate_board_ability(play).unwrap();
    game.resolve_top().unwrap();
    assert_eq!(names(&game.player(One).hand), "Rescue Skiff");
    assert!(game.activate_board_ability(play).is_err());
    trace(&game, "exhaust");
}
