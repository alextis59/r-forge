use forge_native::{
    catalog::Catalog,
    duel::parse_card,
    game::{
        Card, Destination, Game, Phase, Player, Seat,
        Seat::{Four, One, Three, Two},
        Target,
        card_identity::PlayerZone,
        cauldron::GraveyardCard,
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

fn player(yard: &[&str]) -> Player<'static> {
    let mut player = Player::default();
    player.library = ["Mountain", "Forest"].map(card).into();
    player.graveyard = yard.iter().map(|name| card(name)).collect();
    for _ in 0..5 {
        player.put_in_play(card("Plains"));
    }
    player
}

fn target(game: &Game, owner: Seat, name: &str) -> GraveyardCard {
    let card = game
        .player(owner)
        .graveyard
        .iter()
        .find(|card| card.name == name)
        .unwrap();
    GraveyardCard {
        owner,
        id: card.graveyard_id.unwrap(),
    }
}

fn trace(game: &Game, case: &str, step: &str) {
    let state = |seat| {
        let player = game.player(seat);
        let names = |cards: &[Card]| {
            let mut names: Vec<_> = cards.iter().map(|card| card.name).collect();
            names.sort_unstable();
            names.join(",")
        };
        let mut board: Vec<_> = player
            .battlefield
            .iter()
            .filter(|body| body.card.name != "Plains")
            .map(|body| format!("{}{}", body.card.name, if body.tapped { "/T" } else { "" }))
            .collect();
        board.sort_unstable();
        let library: Vec<_> = player.library.iter().rev().map(|card| card.name).collect();
        format!(
            "{}|{}|{}|{}|{}",
            board.join(","),
            names(&player.graveyard),
            names(&player.hand),
            names(&player.exile),
            library.join(",")
        )
    };
    println!(
        "TRACE entry-graveyard|{case}|{step}|{}|{}|{}",
        game.stack_size(),
        state(One),
        state(Two)
    );
}

#[test]
fn graveyard_moves_match_java_forge() {
    for (case, entrant, choices, accept) in [
        ("hand", "Anarchist", &[(One, "Divination")][..], true),
        ("decline", "Anarchist", &[(One, "Divination")][..], false),
        ("no-legal-target", "Anarchist", &[][..], true),
        ("top", "Bloodwater Entity", &[(One, "Shock")][..], true),
        (
            "bottom",
            "Vessel of Endless Rest",
            &[(Two, "Shock")][..],
            true,
        ),
        ("exile", "Disposal Mummy", &[(Two, "Shock")][..], true),
        ("no-targets-selected", "Swiftgear Drake", &[][..], true),
        (
            "two-to-hand",
            "Tilling Treefolk",
            &[(One, "Forest"), (One, "Island")][..],
            true,
        ),
        (
            "one-graveyard",
            "Griffnaut Tracker",
            &[(Two, "Grizzly Bears"), (Two, "Shock")][..],
            true,
        ),
        (
            "cast-to-reanimate",
            "Sigardian Savior",
            &[(One, "Grizzly Bears"), (One, "Llanowar Elves")][..],
            true,
        ),
        ("not-cast", "Sigardian Savior", &[][..], true),
        (
            "partial-resolution",
            "Sigardian Savior",
            &[(One, "Grizzly Bears"), (One, "Llanowar Elves")][..],
            true,
        ),
        (
            "new-visit",
            "Gravedigger",
            &[(One, "Grizzly Bears")][..],
            true,
        ),
        (
            "steal",
            "Sepulchral Primordial",
            &[(Two, "Hill Giant")][..],
            true,
        ),
    ] {
        let own = if case == "no-legal-target" {
            player(&["Shock", "Grizzly Bears"])
        } else {
            player(&[
                "Shock",
                "Divination",
                "Grizzly Bears",
                "Llanowar Elves",
                "Forest",
                "Island",
            ])
        };
        let mut game = Game::new([
            own,
            player(&["Shock", "Hill Giant", "Grizzly Bears", "Divination"]),
        ]);
        game.phase = Phase::Main1;
        game.add_card_to_zone(One, PlayerZone::Hand, card(entrant));
        if matches!(case, "cast-to-reanimate" | "partial-resolution") {
            game.cast_main(0, Target::None).unwrap();
            game.resolve_top().unwrap();
        } else {
            game.put_from_hand_onto_battlefield(One, 0).unwrap();
        }
        if matches!(case, "no-legal-target" | "not-cast") {
            assert_eq!(game.stack_size(), 0, "{case}");
            trace(&game, case, "announced");
            continue;
        }
        assert_eq!(game.stack_size(), 1, "{case}");
        let targets: Vec<_> = choices
            .iter()
            .map(|&(owner, name)| target(&game, owner, name))
            .collect();
        if let [first, ..] = targets.as_slice() {
            assert!(
                game.choose_entry_graveyard_targets(&[*first, *first])
                    .is_err()
            );
        }
        if case == "top" {
            let opposing = target(&game, Two, "Shock");
            assert!(game.choose_entry_graveyard_targets(&[opposing]).is_err());
        }
        if case == "one-graveyard" {
            let own = target(&game, One, "Grizzly Bears");
            assert!(
                game.choose_entry_graveyard_targets(&[own, targets[0]])
                    .is_err()
            );
        }
        if case == "steal" {
            let duplicate_owner = target(&game, Two, "Grizzly Bears");
            assert!(
                game.choose_entry_graveyard_targets(&[targets[0], duplicate_owner])
                    .is_err()
            );
        }
        game.choose_entry_graveyard_targets(&targets).unwrap();
        trace(&game, case, "announced");
        if case == "new-visit" || case == "partial-resolution" {
            let first = targets[0];
            let index = game
                .player(first.owner)
                .graveyard
                .iter()
                .position(|card| card.graveyard_id == Some(first.id))
                .unwrap();
            game.move_from_graveyard(first.owner, index, Destination::Hand)
                .unwrap();
            if case == "new-visit" {
                let id = game.player(first.owner).hand[0].game_id;
                game.put_from_hand_onto_battlefield(first.owner, 0).unwrap();
                let entry = game
                    .player(first.owner)
                    .battlefield
                    .iter()
                    .find(|body| body.card.game_id == id)
                    .unwrap()
                    .id;
                game.move_from_battlefield(first.owner, entry, Destination::Graveyard)
                    .unwrap();
                assert_ne!(target(&game, One, "Grizzly Bears"), first);
            }
        }
        game.resolve_entry_return(accept).unwrap();
        assert_eq!(game.stack_size(), 0, "{case}");
        if case == "bottom" {
            assert_eq!(game.player(Two).public_library_bottom()[0].name, "Shock");
        }
        if case == "steal" {
            assert!(
                game.player(One)
                    .battlefield
                    .iter()
                    .any(|body| body.card.name == "Hill Giant" && body.card.owner == Some(Two))
            );
        }
        trace(&game, case, "resolved");
    }
}

#[test]
fn sepulchral_primordial_takes_one_creature_from_each_opponent() {
    let mut game = Game::before_table_play(
        vec![
            player(&["Grizzly Bears"]),
            player(&["Hill Giant", "Llanowar Elves"]),
            player(&["Runeclaw Bear"]),
            player(&["Bear Cub"]),
        ],
        One,
        &[Some(0), Some(1), Some(0), Some(1)],
    )
    .unwrap();
    game.phase = Phase::Main1;
    game.add_card_to_zone(One, PlayerZone::Hand, card("Sepulchral Primordial"));
    game.put_from_hand_onto_battlefield(One, 0).unwrap();
    let giant = target(&game, Two, "Hill Giant");
    let other = target(&game, Two, "Llanowar Elves");
    let cub = target(&game, Four, "Bear Cub");
    let teammate = target(&game, Three, "Runeclaw Bear");
    assert!(
        game.choose_entry_graveyard_targets(&[giant, other])
            .is_err()
    );
    assert!(game.choose_entry_graveyard_targets(&[teammate]).is_err());
    game.choose_entry_graveyard_targets(&[giant, cub]).unwrap();
    game.resolve_entry_return(true).unwrap();
    let controlled = &game.player(One).battlefield;
    assert!(
        controlled
            .iter()
            .any(|body| body.card.name == "Hill Giant" && body.card.owner == Some(Two))
    );
    assert!(
        controlled
            .iter()
            .any(|body| body.card.name == "Bear Cub" && body.card.owner == Some(Four))
    );
    assert_eq!(game.player(Two).graveyard[0].name, "Llanowar Elves");
    assert_eq!(game.player(Three).graveyard[0].name, "Runeclaw Bear");
    assert!(game.player(Four).graveyard.is_empty());
}
