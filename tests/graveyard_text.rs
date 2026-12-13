use forge_native::{
    catalog::Catalog,
    duel::parse_card,
    game::{
        Card, Game, Phase, Player,
        Seat::{One, Two},
        SimulationKind, Target,
        card_identity::PlayerZone,
        depths::PermanentRef,
    },
};
use std::sync::OnceLock;

fn card(name: &str) -> Card<'static> {
    static CATALOG: OnceLock<Catalog> = OnceLock::new();
    let catalog = CATALOG.get_or_init(|| Catalog::installed().unwrap());
    parse_card(catalog.get(name).unwrap()).unwrap_or_else(|e| panic!("{name}: {e}"))
}

fn add_lands(p: &mut Player<'static>, name: &str, count: usize) {
    for _ in 0..count {
        p.put_in_play(card(name));
    }
}

#[test]
fn the_shapeshifter_can_gain_the_ghouls_trigger_after_dealing_damage() {
    let mut p = Player::default();
    p.put_in_play(card("Volrath's Shapeshifter"));
    p.graveyard.push(card("Hill Giant"));
    p.hand.extend(["Abattoir Ghoul", "Murder"].map(card));
    add_lands(&mut p, "Island", 2);
    add_lands(&mut p, "Swamp", 3);
    let mut q = Player::default();
    q.put_in_play(card("Horned Turtle"));
    let mut game = Game::new([p, q]);
    game.phase = Phase::Combat;
    let source = game.player(One).battlefield[0].id;
    let victim = Target::Creature {
        controller: Two,
        id: game.player(Two).battlefield[0].id,
    };

    game.combat(&[(0, Some(0))]).unwrap();
    assert_eq!(game.player(Two).battlefield[0].marked_damage(), 3);
    assert_eq!(game.player(One).battlefield[0].marked_damage(), 1);
    game.phase = Phase::Main2;
    game.activate_graveyard_text_discard(One, source).unwrap();
    assert_eq!(game.player(One).battlefield[0].card.name, "Hill Giant");
    game.resolve_top_choosing_discards(|_, count| {
        assert_eq!(count, 1);
        vec![0]
    })
    .unwrap();

    let mut copy = game.simulation_copy(SimulationKind::Standard, true);
    assert_eq!(copy.player(One).battlefield[0].card.name, "Abattoir Ghoul");
    copy.cast_main(0, victim).unwrap();
    copy.resolve_top().unwrap();
    assert_eq!(copy.player(One).life, 20);
    copy.resolve_top().unwrap();
    assert_eq!(copy.player(One).life, 24);
    assert_eq!(game.player(One).life, 20);
    assert_eq!(game.player(Two).battlefield[0].card.name, "Horned Turtle");
}

#[test]
fn a_clone_of_the_shapeshifter_looks_at_its_own_controllers_graveyard() {
    let mut p = Player::default();
    p.put_in_play(card("Volrath's Shapeshifter"));
    p.graveyard.push(card("Abattoir Ghoul"));
    let mut q = Player::default();
    q.hand.push(card("Clone"));
    add_lands(&mut q, "Island", 4);
    let mut game = Game::with_starting_player([p, q], Two);
    game.phase = Phase::Main1;

    let source = &game.player(One).battlefield[0];
    assert_eq!(source.card.name, "Abattoir Ghoul");
    assert_eq!(source.physical_card().name, "Volrath's Shapeshifter");
    let copy_target = PermanentRef {
        controller: One,
        id: source.id,
    };
    game.cast_main(0, Target::None).unwrap();
    game.resolve_clone(Some(copy_target)).unwrap();
    let copy = game.player(Two).battlefield.last().unwrap();
    assert_eq!(copy.card.name, "Volrath's Shapeshifter");
    assert_eq!(copy.physical_card().name, "Clone");
    assert_ne!(
        copy.card.game_id,
        game.player(One).battlefield[0].card.game_id
    );

    let mark = game.mark_for_rollback().unwrap();
    game.add_card_to_zone(Two, PlayerZone::Graveyard, card("Hill Giant"));
    assert_eq!(
        game.player(Two).battlefield.last().unwrap().card.name,
        "Hill Giant"
    );
    assert!(mark.restore(&mut game));
    assert_eq!(
        game.player(Two).battlefield.last().unwrap().card.name,
        "Volrath's Shapeshifter"
    );
    assert!(game.player(Two).graveyard.is_empty());
}

#[test]
fn the_shapeshifter_can_enter_with_the_top_creatures_entry_trigger() {
    let mut p = Player::default();
    p.hand.push(card("Volrath's Shapeshifter"));
    p.graveyard.push(card("Elvish Visionary"));
    p.library.push(card("Forest"));
    add_lands(&mut p, "Island", 3);
    let mut game = Game::new([p, Player::default()]);
    game.phase = Phase::Main1;
    game.cast_main(0, Target::None).unwrap();
    game.resolve_top().unwrap();
    assert_eq!(
        game.player(One).battlefield.last().unwrap().card.name,
        "Elvish Visionary"
    );
    assert_eq!(game.player(One).hand.len(), 0);
    game.resolve_top().unwrap();
    assert_eq!(game.player(One).hand[0].name, "Forest");
}

#[test]
fn control_changes_reapply_graveyard_text_without_changing_the_card_owner() {
    let mut p = Player::default();
    p.put_in_play(card("Volrath's Shapeshifter"));
    p.graveyard.push(card("Abattoir Ghoul"));
    p.library.push(card("Island"));
    let mut q = Player::default();
    q.hand.push(card("Act of Treason"));
    q.graveyard.push(card("Hill Giant"));
    add_lands(&mut q, "Mountain", 3);
    let mut game = Game::with_starting_player([p, q], Two);
    game.phase = Phase::Main1;

    let body = &game.player(One).battlefield[0];
    let id = body.card.game_id;
    let target = Target::Creature {
        controller: One,
        id: body.id,
    };
    game.cast_main(0, target).unwrap();
    game.resolve_top().unwrap();
    let stolen = game.player(Two).battlefield.last().unwrap();
    assert_eq!(stolen.card.game_id, id);
    // The resolved sorcery covers Hill Giant in the new controller's graveyard.
    assert_eq!(stolen.card.name, "Volrath's Shapeshifter");
    assert_eq!(stolen.card.owner, Some(One));
    assert!(stolen.has_haste());

    game.add_card_to_zone(Two, PlayerZone::Graveyard, card("Hill Giant"));
    let stolen = game.player(Two).battlefield.last().unwrap();
    assert_eq!(stolen.card.name, "Hill Giant");
    assert!(stolen.has_haste());

    game.phase = Phase::End;
    game.advance().unwrap();
    let returned = &game.player(One).battlefield[0];
    assert_eq!(returned.card.game_id, id);
    assert_eq!(returned.card.name, "Abattoir Ghoul");
    assert_eq!(returned.card.owner, Some(One));
    assert!(!returned.has_haste());
}
