use forge_native::{
    catalog::Catalog,
    duel::parse_card,
    game::{
        Card, Destination, Game, Outcome, Phase, Player,
        Seat::{One, Two},
        SimulationKind, loyalty,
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
    .unwrap()
}

fn jace_board(opponent: Player<'static>) -> (Game<'static>, u64) {
    let mut p = Player::default();
    p.put_in_play(card("Jace Beleren"));
    p.battlefield[0].loyalty_counters = 10;
    let source = p.battlefield[0].id;
    let mut game = Game::new([p, opponent]);
    game.phase = Phase::Main1;
    (game, source)
}

#[test]
fn each_player_draws_before_the_game_checks_losses() {
    let mut opponent = Player::default();
    opponent.protected_until_next_turn = true;
    let (mut game, source) = jace_board(opponent);
    game.activate_loyalty(
        One,
        loyalty::Play {
            source,
            ability: 0,
            x: 0,
            targets: loyalty::Targets::None,
        },
    )
    .unwrap();
    game.resolve_top().unwrap();
    assert_eq!(game.outcome, Outcome::Draw);
}

#[test]
fn player_protection_is_checked_at_activation_and_resolution() {
    for ability in [1, 2] {
        let mut opponent = Player::default();
        opponent.library.push(card("Island"));
        opponent.put_in_play(card("Vedalken Orrery"));
        for _ in 0..4 {
            opponent.put_in_play(card("Island"));
        }
        opponent.hand.push(card("The One Ring"));
        let (mut game, source) = jace_board(opponent.clone());
        opponent.protected_until_next_turn = true;
        let (mut protected, _) = jace_board(opponent);
        let play = loyalty::Play {
            source,
            ability,
            x: 0,
            targets: loyalty::Targets::Player(Two),
        };
        assert!(protected.activate_loyalty(One, play).is_err());
        assert_eq!(protected.player(One).battlefield[0].loyalty_counters, 10);
        game.activate_loyalty(One, play).unwrap();
        game.cast_with_priority(
            Two,
            forge_native::game::CastFrom::Hand(0),
            forge_native::game::Target::None,
            0,
        )
        .unwrap();
        game.resolve_stack().unwrap();
        assert!(game.player(Two).protected_until_next_turn);
        assert_eq!(game.player(Two).library.len(), 1);
        assert!(game.player(Two).hand.is_empty() && game.player(Two).graveyard.is_empty());
        assert_eq!(game.player(One).graveyard.len(), usize::from(ability == 2));
    }
}

#[test]
fn last_known_state_survives_zone_changes_and_expires_on_its_own_timeline() {
    let mut p = Player::default();
    p.put_in_play(card("Grizzly Bears"));
    p.put_in_play(card("Forest"));
    let bear = &mut p.battlefield[0];
    bear.tapped = true;
    bear.plus_one_counters = 2;
    let bear = bear.id;
    let land = p.battlefield[1].id;
    let mut game = Game::new([p, Player::default()]);
    game.move_from_battlefield(One, bear, Destination::Hand)
        .unwrap();
    let mut copy = game.simulation_copy(SimulationKind::Rollout, true);
    let (_, copied) = copy.left_battlefield_this_turn().next().unwrap();
    assert!(!copied.tapped);
    assert_eq!(copied.power_toughness(), Some((2, 2)));
    copy.move_from_battlefield(One, land, Destination::Exile)
        .unwrap();
    assert_eq!(
        copy.left_battlefield_this_turn()
            .map(|(_, b)| b.card.name)
            .collect::<Vec<_>>(),
        ["Grizzly Bears", "Forest"]
    );
    assert_eq!(game.left_battlefield_this_turn().len(), 1);
    let (seat, remembered) = game.left_battlefield_this_turn().next().unwrap();
    assert_eq!(
        (
            seat,
            remembered.id,
            remembered.tapped,
            remembered.power_toughness()
        ),
        (One, bear, true, Some((4, 4)))
    );
    copy.phase = Phase::End;
    copy.advance().unwrap();
    assert!(!copy.revolt(One));
    assert_eq!(copy.left_battlefield_this_turn().len(), 0);
    assert!(game.revolt(One));
    game.put_from_hand_onto_battlefield(One, 0).unwrap();
    let returned = game.player(One).battlefield.last().unwrap();
    assert_ne!(returned.id, bear);
    let replay = game.simulation_copy(SimulationKind::Standard, true);
    assert_eq!(
        replay.left_battlefield_this_turn().next().unwrap().1.id,
        returned.id
    );
    assert_eq!(game.left_battlefield_this_turn().next().unwrap().1.id, bear);
}
