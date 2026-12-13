use forge_native::{
    catalog::Catalog,
    duel::parse_card,
    game::{
        Card, Game, Phase, Player,
        Seat::{One, Two},
        SimulationKind, Target,
        board_ability::{Play, Targets},
        depths::PermanentRef,
    },
};
use std::sync::OnceLock;

fn card(name: &str) -> Card<'static> {
    static CATALOG: OnceLock<Catalog> = OnceLock::new();
    let catalog = CATALOG.get_or_init(|| Catalog::installed().unwrap());
    parse_card(catalog.get(name).unwrap()).unwrap()
}

#[test]
fn the_journal_accepts_each_type_once_and_volo_draws_from_its_notes() {
    let mut setup = Game::new([Player::default(), Player::default()]);
    let mut p = Player::default();
    p.put_in_play(card("Volo, Itinerant Scholar"));
    p.put_in_play(setup.token_prototype("volos_journal", "CLB", One).unwrap());
    for _ in 0..5 {
        p.put_in_play(card("Island"));
    }
    p.hand = vec![card("Cathartic Adept"); 3];
    p.library = vec![card("Forest"); 4];
    let mut game = Game::new([p, Player::default()]);
    game.phase = Phase::Main1;

    game.cast_main(0, Target::None).unwrap();
    assert_eq!(game.creature_type_note_options(), ["Human", "Wizard"]);
    game.resolve_noting_creature_type("Wizard").unwrap();
    game.resolve_top().unwrap();

    game.cast_main(0, Target::None).unwrap();
    assert_eq!(game.creature_type_note_options(), ["Human"]);
    assert!(game.resolve_noting_creature_type("Wizard").is_err());
    game.resolve_top().unwrap();
    game.resolve_top().unwrap();

    game.cast_main(0, Target::None).unwrap();
    assert_eq!(game.stack_size(), 2);
    assert!(game.creature_type_note_options().is_empty());
    game.resolve_simulation_stack().unwrap();

    let mut copy = game.simulation_copy(SimulationKind::Standard, true);
    let [volo, journal, ..] = &copy.player(One).battlefield[..] else {
        panic!("expected Volo and the Journal")
    };
    assert_eq!(journal.noted_creature_types(), ["Wizard", "Human"]);
    let targets = Targets::One(PermanentRef {
        controller: One,
        id: journal.id,
    });
    let play = Play {
        source: PermanentRef {
            controller: One,
            id: volo.id,
        },
        ability: 0,
        targets,
    };
    copy.activate_board_ability(play).unwrap();
    copy.resolve_top().unwrap();
    assert_eq!(copy.player(One).hand.len(), 2);
    assert!(copy.player(One).battlefield[0].tapped);
    assert!(game.player(One).hand.is_empty());
}

#[test]
fn opponents_blue_spell_can_be_answered_by_paying_for_drowner_initiates_trigger() {
    let mut p = Player::default();
    p.put_in_play(card("Drowner Initiate"));
    p.put_in_play(card("Cathartic Adept"));
    p.put_in_play(card("Island"));
    let mut q = Player::default();
    q.hand = vec![card("Cathartic Adept"); 2];
    q.library = vec![card("Forest"); 5];
    q.put_in_play(card("Island"));
    q.put_in_play(card("Island"));
    let mut game = Game::with_starting_player([p, q], Two);
    game.phase = Phase::Main1;

    game.cast_main(0, Target::None).unwrap();
    assert_eq!(game.stack_size(), 2);
    game.resolve_cast_mill(Some(Two)).unwrap();
    assert!(game.player(One).battlefield[2].tapped);
    assert_eq!(game.player(Two).graveyard.len(), 2);
    game.resolve_top().unwrap();

    game.cast_main(0, Target::None).unwrap();
    assert!(game.resolve_cast_mill(Some(Two)).is_err());
    game.resolve_cast_mill(None).unwrap();
    game.resolve_top().unwrap();
    assert_eq!(game.player(Two).graveyard.len(), 2);

    let adept = game.player(One).battlefield[1].id;
    game.activate_player_ability(One, adept, Two).unwrap();
    game.resolve_top().unwrap();
    assert_eq!(game.player(Two).graveyard.len(), 3);
}

#[test]
fn atog_sacrifices_a_chosen_artifact_before_its_pump_resolves() {
    let mut p = Player::default();
    for name in ["Atog", "Island", "Sol Ring"] {
        p.put_in_play(card(name));
    }
    let mut game = Game::new([p, Player::default()]);
    game.phase = Phase::Main1;
    let [atog, island, ring] = &game.player(One).battlefield[..] else {
        panic!("expected three permanents");
    };
    let (atog, island, ring) = (atog.id, island.id, ring.id);
    assert!(
        game.activate_self_pump_sacrificing(One, atog, island)
            .is_err()
    );
    game.activate_self_pump_sacrificing(One, atog, ring)
        .unwrap();
    assert_eq!(game.player(One).graveyard[0].name, "Sol Ring");
    assert_eq!(
        game.player(One).battlefield[0].power_toughness(),
        Some((1, 2))
    );
    assert!(game.activate_self_pump(One, atog).is_err());
    game.resolve_top().unwrap();
    assert_eq!(
        game.player(One).battlefield[0].power_toughness(),
        Some((3, 4))
    );
}
