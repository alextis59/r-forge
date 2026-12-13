use forge_native::{
    catalog::Catalog,
    duel::parse_card,
    game::{
        Card, CastFrom, Destination, Game, Phase, Player,
        Seat::{One, Two},
        Target,
        cauldron::GraveyardCard,
        depths::PermanentRef,
    },
};
use std::sync::OnceLock;

fn card(name: &str) -> Card<'static> {
    static DB: OnceLock<Catalog> = OnceLock::new();
    parse_card(
        DB.get_or_init(|| Catalog::installed().unwrap())
            .get(name)
            .unwrap(),
    )
    .unwrap()
}

fn game(spell: &str) -> Game<'static> {
    let mut p = Player::default();
    let mut q = Player::default();
    for land in [
        "Island", "Swamp", "Swamp", "Swamp", "Swamp", "Swamp", "Swamp",
    ] {
        p.put_in_play(card(land));
    }
    p.hand.push(card(spell));
    q.hand.push(card("Stifle"));
    q.put_in_play(card("Island"));
    for side in [&mut p, &mut q] {
        side.library.extend(
            [
                "Plains",
                "Island",
                "Swamp",
                "Mountain",
                "Forest",
                "Grizzly Bears",
                "Island",
                "Forest",
                "Swamp",
            ]
            .map(card),
        );
    }
    q.graveyard.push(card("Doomsday Excruciator"));
    let mut game = Game::new([p, q]);
    game.phase = Phase::Main2;
    game
}

#[test]
fn excruciator_exiles_only_above_the_bottom_six_and_the_upkeep_draw_uses_the_stack() {
    let mut game = game("Doomsday Excruciator");
    game.cast_main(0, Target::None).unwrap();
    game.resolve_top().unwrap();
    assert_eq!(game.player(One).library.len(), 9);
    game.resolve_top().unwrap();
    for seat in [One, Two] {
        let p = game.player(seat);
        assert_eq!(
            p.library.iter().map(|c| c.name).collect::<Vec<_>>(),
            [
                "Plains",
                "Island",
                "Swamp",
                "Mountain",
                "Forest",
                "Grizzly Bears"
            ]
        );
        assert_eq!(
            p.exile.iter().map(|c| c.name).collect::<Vec<_>>(),
            ["Swamp", "Forest", "Island"]
        );
        assert!(
            p.exile
                .iter()
                .all(|c| c.face_down && c.exile_cast_by.is_none())
        );
    }
    loop {
        game.advance().unwrap();
        if game.active == One && game.phase == Phase::Upkeep {
            break;
        }
    }
    assert_eq!(game.stack_size(), 1);
    game.resolve_top().unwrap();
    assert_eq!(game.player(One).hand.last().unwrap().name, "Grizzly Bears");
}

#[test]
fn reanimation_does_not_cut_and_the_cast_entry_trigger_can_be_countered() {
    let mut g = game("Doomsday Excruciator");
    g.put_from_hand_onto_battlefield(One, 0).unwrap();
    assert_eq!(g.stack_size(), 0);
    assert_eq!(g.player(One).library.len(), 9);
    let mut g = game("Doomsday Excruciator");
    g.cast_main(0, Target::None).unwrap();
    g.resolve_top().unwrap();
    let trigger = g.abilities_on_stack().last().unwrap().id;
    g.cast_with_priority(Two, CastFrom::Hand(0), Target::Ability(trigger), 0)
        .unwrap();
    g.resolve_stack().unwrap();
    assert_eq!(g.player(One).library.len(), 9);
    assert_eq!(g.player(Two).library.len(), 9);
}

#[test]
fn a_cast_graveyard_copy_keeps_its_physical_identity_and_exiles_the_other_card_face_up() {
    let mut g = game("Superior Spider-Man");
    let physical = g.player(One).hand[0].game_id;
    let original = g.player(Two).graveyard[0].game_id;
    let origin = GraveyardCard {
        owner: Two,
        id: g.player(Two).graveyard[0].graveyard_id.unwrap(),
    };
    g.cast_main(0, Target::None).unwrap();
    g.resolve_graveyard_clone(Some(origin)).unwrap();
    assert_eq!(g.stack_size(), 2);
    let spider = g.player(One).battlefield.last().unwrap();
    assert_eq!(spider.card.game_id, physical);
    assert_eq!(spider.card.name, "Superior Spider-Man");
    assert_eq!(spider.power_toughness(), Some((4, 4)));
    assert!(
        ["Spider", "Human", "Hero", "Demon"]
            .iter()
            .all(|ty| spider.card.has_type(ty))
    );
    assert!(spider.card.keywords.flying);
    let id = spider.id;
    g.resolve_stack().unwrap();
    assert!(
        g.player(Two)
            .exile
            .iter()
            .any(|c| c.game_id == original && !c.face_down)
    );
    assert_eq!(g.player(One).library.len(), 6);
    g.move_from_battlefield(One, id, Destination::Hand).unwrap();
    let returned = g.player(One).hand.last().unwrap();
    assert_eq!(returned.game_id, physical);
    assert!(!returned.has_type("Demon"));
    assert!(returned.graveyard_copy.is_some());
}

#[test]
fn a_declined_graveyard_copy_leaves_the_chosen_creature_in_its_zone() {
    let mut g = game("Superior Spider-Man");
    g.cast_main(0, Target::None).unwrap();
    assert!(
        g.resolve_graveyard_clone(Some(GraveyardCard {
            owner: One,
            id: 999
        }))
        .is_err()
    );
    g.resolve_graveyard_clone(None).unwrap();
    assert_eq!(g.stack_size(), 0);
    assert_eq!(g.player(Two).graveyard.len(), 1);
    assert!(
        !g.player(One)
            .battlefield
            .last()
            .unwrap()
            .card
            .keywords
            .flying
    );
}

#[test]
fn copying_the_bringers_cast_trigger_returns_old_graveyard_cards_and_leaves_new_sacrifices_there() {
    let mut g = game("Superior Spider-Man");
    use forge_native::game::card_identity::PlayerZone;
    for (owner, zone, name) in [
        (One, PlayerZone::Graveyard, "Bringer of the Last Gift"),
        (One, PlayerZone::Graveyard, "Grizzly Bears"),
        (One, PlayerZone::Battlefield, "Darksteel Myr"),
        (Two, PlayerZone::Battlefield, "White Knight"),
    ] {
        g.add_card_to_zone(owner, zone, card(name));
    }
    let bringer = g
        .player(One)
        .graveyard
        .iter()
        .find(|c| c.name == "Bringer of the Last Gift")
        .unwrap()
        .graveyard_id
        .unwrap();
    g.cast_main(0, Target::None).unwrap();
    g.resolve_graveyard_clone(Some(GraveyardCard {
        owner: One,
        id: bringer,
    }))
    .unwrap();
    assert_eq!(g.stack_size(), 2);
    g.resolve_stack().unwrap();
    for (owner, name) in [
        (One, "Grizzly Bears"),
        (One, "Superior Spider-Man"),
        (Two, "Doomsday Excruciator"),
    ] {
        assert!(
            g.player(owner)
                .battlefield
                .iter()
                .any(|b| b.card.name == name),
            "{name}"
        );
    }
    assert!(
        g.player(One)
            .graveyard
            .iter()
            .any(|c| c.name == "Darksteel Myr")
    );
    assert!(
        g.player(Two)
            .graveyard
            .iter()
            .any(|c| c.name == "White Knight")
    );
    // The returned Excruciator wasn't cast.
    assert_eq!(g.player(One).library.len(), 9);
}

#[test]
fn a_deck_with_six_mana_waits_for_a_finisher_then_takes_the_library_cut() {
    use forge_native::deck_plan::{DeckPlan, Setting};
    let mut p = Player::default();
    let mut q = Player::default();
    for _ in 0..6 {
        p.put_in_play(card("Swamp"));
    }
    p.hand.push(card("Doomsday Excruciator"));
    for (n, quantity) in [
        ("Doomsday Excruciator", 2),
        ("Superior Spider-Man", 4),
        ("Restless Reef", 4),
        ("Duress", 6),
        ("Swamp", 8),
    ] {
        p.library.extend(std::iter::repeat_n(card(n), quantity));
    }
    q.library.extend(std::iter::repeat_n(card("Island"), 11));
    p.deck_plan = DeckPlan::read(p.library.iter(), Setting::Auto);
    let mut g = Game::new([p, q]);
    g.phase = Phase::Main1;
    assert_eq!(
        g.library_cut_problem(One, &g.player(One).hand[0]),
        Some("library-cut-unsafe")
    );
    assert_eq!(
        g.sure_library_cut(One, [CastFrom::Hand(0)].into_iter()),
        None
    );
    g.add_card_to_zone(
        One,
        forge_native::game::card_identity::PlayerZone::Battlefield,
        card("Restless Reef"),
    );
    assert_eq!(
        g.sure_library_cut(One, [CastFrom::Hand(0)].into_iter()),
        Some(CastFrom::Hand(0))
    );
    g.cast_main(0, Target::None).unwrap();
    g.resolve_stack().unwrap();
    assert_eq!(g.player(Two).library.len(), 6);
}

#[test]
fn avarice_searches_before_drawing_and_accepts_either_player_for_the_second_mode() {
    use forge_native::game::modal::ModeChoice;
    for who in [One, Two] {
        let mut g = game("Insatiable Avarice");
        let choices = [
            ModeChoice::untargeted(0),
            ModeChoice::targeted(1, Target::Player(who)),
        ];
        g.cast_modal(One, CastFrom::Hand(0), &choices).unwrap();
        let hand = g.player(who).hand.len();
        let life = g.player(who).life;
        assert!(g.resolve_library_tutor(&[], None).is_err());
        assert_eq!(g.stack_size(), 1);
        g.resolve_library_tutor(&[8], None).unwrap();
        assert_eq!(g.player(who).life, life - 3);
        assert_eq!(g.player(who).hand.len(), hand + 3);
        if who == One {
            assert_eq!(g.player(One).hand[0].name, "Plains");
        } else {
            assert_eq!(g.player(One).library.last().unwrap().name, "Plains");
        }
    }
}

#[test]
fn avarice_can_win_by_targeting_an_opponent_who_has_only_two_cards_left() {
    use forge_native::game::{Outcome, modal::ModeChoice};
    let mut g = game("Insatiable Avarice");
    // Both players started with nine library cards. Mill seven before announcing the draw mode.
    g.mill(Two, 7);
    g.cast_modal(
        One,
        CastFrom::Hand(0),
        &[ModeChoice::targeted(1, Target::Player(Two))],
    )
    .unwrap();
    g.resolve_top().unwrap();
    assert_eq!(g.outcome, Outcome::Win(One));
}

#[test]
fn animated_reef_can_mill_either_player_even_when_it_leaves_before_resolution() {
    for chosen in [One, Two] {
        let mut p = Player::default();
        let mut q = Player::default();
        for n in ["Restless Reef", "Island", "Swamp", "Forest", "Forest"] {
            p.put_in_play(card(n));
        }
        p.battlefield[0].tapped = false;
        for side in [&mut p, &mut q] {
            side.library.extend(std::iter::repeat_n(card("Forest"), 8));
        }
        let mut g = Game::new([p, q]);
        let source = PermanentRef {
            controller: One,
            id: g.player(One).battlefield[0].id,
        };
        g.phase = Phase::Main1;
        g.activate_animation(source).unwrap();
        g.resolve_top().unwrap();
        assert_eq!(g.player(One).battlefield[0].power_toughness(), Some((4, 4)));
        assert!(g.player(One).battlefield[0].card.has_type("Shark"));
        g.phase = Phase::Combat;
        g.declare_attackers(&[0], |_| false).unwrap();
        assert_eq!(g.top_mill_target(), Some(Two));
        g.choose_attack_mill_target(source.id, chosen).unwrap();
        g.move_from_battlefield(One, source.id, Destination::Hand)
            .unwrap();
        g.resolve_stack().unwrap();
        assert_eq!(g.player(chosen).graveyard.len(), 4);
        assert_eq!(g.player(chosen.opponent()).graveyard.len(), 0);
    }
}
