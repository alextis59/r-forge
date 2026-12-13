use forge_native::{
    catalog::Catalog,
    duel::parse_card,
    game::{
        Card, Destination, Game, Outcome, Phase, Player, Seat,
        Seat::{One, Two},
        Target,
        board_ability::{Play, Targets},
        card_identity::PlayerZone,
        depths::PermanentRef,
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

const ERUTH: &str = "Eruth, Tormented Prophet";
const MASK: &str = "Uba Mask";
const FATE: &str = "Shared Fate";
const CONTRACT: &str = "Asmodeus the Archfiend";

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

fn fixture(
    own: &[&str],
    other: &[&str],
    own_library: &[&str],
    other_library: &[&str],
) -> Game<'static> {
    let players = [(own, own_library), (other, other_library)].map(|(board, library)| {
        let mut player = Player::default();
        for &permanent in board {
            player.put_in_play(card(permanent));
        }
        player
            .library
            .extend(library.iter().rev().map(|name| card(name)));
        player
    });
    let mut game = Game::before_first_upkeep(players, One);
    game.phase = Phase::Main1;
    game.check_state_effects();
    game
}

fn permissions(game: &Game, seat: Seat) -> usize {
    game.granted_exile_sources(seat).count() + game.granted_exile_lands(seat).count()
}

fn checkpoint(game: &Game, label: &str, stage: &str) {
    let summary = |seat| {
        let player = game.player(seat);
        let visible_to_owner = if label == "shared" {
            // The pinned Java view can accumulate extra viewers across Shared Fate cards.
            "-".to_owned()
        } else {
            game.visible_exile(seat, seat).flatten().count().to_string()
        };
        format!(
            "{}/{}/{}/{}/{visible_to_owner}/{}",
            player.life,
            player.hand.len(),
            player.library.len(),
            player.exile.len(),
            game.visible_exile(seat, seat.opponent()).flatten().count()
        )
    };
    assert_eq!(game.outcome, Outcome::InProgress);
    println!(
        "TRACE draw-exile|{label}|{stage}|{}|{}|{}|{}",
        summary(One),
        summary(Two),
        permissions(game, One),
        permissions(game, Two)
    );
}

fn next_turn(game: &mut Game) {
    let turn = game.turn;
    while game.turn == turn {
        game.advance().unwrap();
    }
}

#[test]
fn eruth_exiles_two_and_grants_normal_play_until_cleanup() {
    let mut game = fixture(
        &[ERUTH, "Mountain"],
        &[],
        &["Lightning Bolt", "Forest", "Island"],
        &["Island"],
    );
    game.draw_cards(One, 1);
    assert_eq!(game.player(One).library.len(), 1);
    assert!(game.player(One).hand.is_empty());
    assert_eq!(permissions(&game, One), 2);
    checkpoint(&game, "eruth", "exiled");

    let id = game.player(One).battlefield[0].id;
    let mut expire = game.clone();
    game.move_from_battlefield(One, id, Destination::Graveyard)
        .unwrap();
    checkpoint(&game, "eruth", "source-gone");
    let spell = game.granted_exile_sources(One).next().unwrap();
    game.cast_from(spell, Target::Player(Two)).unwrap();
    game.resolve_top().unwrap();
    let land = game.granted_exile_lands(One).next().unwrap().0;
    game.play_land_from_exile(land).unwrap();
    assert_eq!(game.player(Two).life, 17);
    assert!(game.player(One).exile.is_empty());
    checkpoint(&game, "eruth", "played");

    next_turn(&mut expire);
    assert_eq!(permissions(&expire, One), 0);
    assert_eq!(expire.player(One).exile.len(), 2);
    checkpoint(&expire, "eruth", "expired");

    let mut short = fixture(&[ERUTH], &[], &["Forest"], &["Island"]);
    short.draw_cards(One, 2);
    short.check_state_effects();
    assert_eq!(permissions(&short, One), 1);
    checkpoint(&short, "eruth", "empty-library");
}

#[test]
fn uba_mask_permissions_follow_each_copy_and_expire_at_the_end_of_the_turn() {
    let initial = fixture(
        &[MASK],
        &[MASK],
        &["Forest", "Grizzly Bears"],
        &["Island", "Lightning Bolt"],
    );
    let mut game = initial.clone();
    let first = game.player(One).battlefield[0].id;
    let second = PermanentRef {
        controller: Two,
        id: game.player(Two).battlefield[0].id,
    };
    game.draw_cards(One, 1);
    game.draw_cards_with_replacement_order(Two, 1, [&[][..], &[second][..]]);
    assert_eq!((permissions(&game, One), permissions(&game, Two)), (1, 1));
    checkpoint(&game, "mask", "both-sources");

    game.move_from_battlefield(One, first, Destination::Hand)
        .unwrap();
    assert_eq!((permissions(&game, One), permissions(&game, Two)), (0, 1));
    checkpoint(&game, "mask", "one-source-gone");
    game.put_from_hand_onto_battlefield(One, 0).unwrap();
    assert_eq!((permissions(&game, One), permissions(&game, Two)), (0, 1));
    checkpoint(&game, "mask", "new-visit");
    game.draw_cards(One, 1);
    assert_eq!((permissions(&game, One), permissions(&game, Two)), (1, 1));
    checkpoint(&game, "mask", "new-exile");
    next_turn(&mut game);
    assert_eq!((permissions(&game, One), permissions(&game, Two)), (0, 0));
    checkpoint(&game, "mask", "expired");
}

#[test]
fn shared_fate_lets_the_exiler_look_and_play_for_printed_costs() {
    let mut game = fixture(
        &[FATE, "Island"],
        &[],
        &["Wastes", "Plains"],
        &["Lightning Bolt", "Forest", "Island"],
    );
    assert!(
        game.draw_cards_choosing_exile_opponent(One, 1, One)
            .is_err()
    );
    game.draw_cards_choosing_exile_opponent(One, 2, Two)
        .unwrap();
    game.draw_cards(Two, 1);
    assert_eq!(game.visible_exile(Two, Two).flatten().count(), 0);
    assert_eq!(game.visible_exile(Two, One).flatten().count(), 2);
    assert_eq!((permissions(&game, One), permissions(&game, Two)), (2, 1));
    checkpoint(&game, "shared", "exiled");

    let spell = game.granted_exile_sources(One).next().unwrap();
    assert!(game.cast_from(spell, Target::Player(Two)).is_err());
    game.add_card_to_zone(One, PlayerZone::Battlefield, card("Mountain"));
    game.cast_from(spell, Target::Player(Two)).unwrap();
    game.resolve_top().unwrap();
    let land = game.granted_exile_lands(One).next().unwrap().0;
    game.play_land_from_exile(land).unwrap();
    assert_eq!(game.player(Two).life, 17);
    assert_eq!(game.player(Two).graveyard[0].name, "Lightning Bolt");
    assert!(
        game.player(One)
            .battlefield
            .last()
            .is_some_and(|land| !land.card.face_down)
    );
    checkpoint(&game, "shared", "played");

    next_turn(&mut game);
    assert_eq!(permissions(&game, Two), 1);
    checkpoint(&game, "shared", "next-turn");
    let id = game.player(One).battlefield[0].id;
    game.move_from_battlefield(One, id, Destination::Hand)
        .unwrap();
    assert_eq!(permissions(&game, Two), 0);
    assert_eq!(game.visible_exile(One, One).flatten().count(), 0);
    assert_eq!(game.visible_exile(One, Two).flatten().count(), 1);
    checkpoint(&game, "shared", "source-gone");
}

#[test]
fn asmodeus_hides_contract_cards_and_returns_the_original_link_after_leaving() {
    let mut game = fixture(
        &[CONTRACT, "Swamp", "Swamp", "Swamp", "Swamp"],
        &[],
        &[
            "Forest",
            "Island",
            "Swamp",
            "Lightning Bolt",
            "Grizzly Bears",
        ],
        &["Island"],
    );
    let id = game.player(One).battlefield[0].id;
    game.activate_draw(One, id).unwrap();
    game.resolve_top().unwrap();
    assert_eq!(game.player(One).exile.len(), 5);
    assert!(game.player(One).library.is_empty());
    assert_eq!(game.visible_exile(One, One).flatten().count(), 0);
    assert_eq!(permissions(&game, One), 0);
    checkpoint(&game, "contract", "draw-seven");

    game.activate_board_ability(Play {
        source: PermanentRef {
            controller: One,
            id,
        },
        ability: 0,
        targets: Targets::All,
    })
    .unwrap();
    game.move_from_battlefield(One, id, Destination::Hand)
        .unwrap();
    game.resolve_top().unwrap();
    assert!(game.player(One).exile.is_empty());
    assert_eq!(
        (game.player(One).hand.len(), game.player(One).life),
        (6, 15)
    );
    checkpoint(&game, "contract", "returned");
}

#[test]
fn shared_fate_snapshot_carries_the_name_only_for_the_authorized_viewer() {
    let mut game = fixture(&[FATE], &[], &["Island"], &["Lightning Bolt"]);
    game.draw_cards(One, 1);
    let host = game.player(One).battlefield[0].id;
    game.move_from_battlefield(One, host, Destination::Graveyard)
        .unwrap();
    let id = game.player(Two).exile[0].game_id.unwrap().get() as i32;
    let key = DeltaKey::Card(id);
    for (viewer, expected) in [(One, "Lightning Bolt"), (Two, "")] {
        let snapshot = snapshot_for_viewer(
            &game,
            &SnapshotInfo {
                id: 1,
                title: &"Exile visibility".into(),
                players: &["One".into(), "Two".into()],
                viewer,
            },
            0,
        )
        .unwrap();
        let decoded = GuiEvent::with_game_snapshot(0, &snapshot)
            .unwrap()
            .game_snapshot()
            .unwrap();
        let state = DeltaState::from_snapshot(decoded).unwrap();
        assert!(
            matches!(state.property(key, "Name"), Some(StateProperty::Data(value))
            if matches!(value.as_ref(), Value::Text(name) if *name == expected.into()))
        );
        assert_eq!(
            state.property(key, "PlayerMayLook"),
            (viewer == One)
                .then(|| StateProperty::Collection(vec![DeltaKey::Player(One as i32)]))
                .as_ref()
        );
    }
}
