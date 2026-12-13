use forge_native::{
    catalog::Catalog,
    duel::{AiPolicy, PriorityPlay, choose_priority_play, main_phase_with_limit, parse_card},
    game::{
        Card, CastFrom, Game, Outcome, Phase, Player,
        Seat::{One, Two},
        Target,
        card_identity::PlayerZone,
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
fn player(hand: &[&str], library: usize) -> Player<'static> {
    let mut p = Player::default();
    p.hand = hand.iter().map(|n| card(n)).collect();
    p.library = vec![card("Island"); library];
    p
}

#[test]
fn flat_monte_carlo_assembles_dreams_then_aims_peer_at_its_opponent() {
    let mut p = player(&["Peer into the Abyss", "Underworld Dreams"], 20);
    for _ in 0..10 {
        p.put_in_play(card("Swamp"));
    }
    let mut g = Game::new([p, player(&[], 40)]);
    g.phase = Phase::Main1;
    let policy = AiPolicy {
        spell_search: Some(Default::default()),
        ..Default::default()
    };
    assert_eq!(
        choose_priority_play(&mut g, One, policy),
        Some(PriorityPlay::Cast(CastFrom::Hand(1), Target::None))
    );
    main_phase_with_limit(&mut g, policy, 1).unwrap();
    assert_eq!(
        g.player(One)
            .battlefield
            .iter()
            .filter(|b| b.card.name == "Underworld Dreams")
            .count(),
        1
    );
    assert_eq!(
        choose_priority_play(&mut g, One, policy),
        Some(PriorityPlay::Cast(CastFrom::Hand(0), Target::Player(Two)))
    );
    main_phase_with_limit(&mut g, policy, 1).unwrap();
    assert_eq!(g.outcome, Outcome::Win(One));
    assert_eq!(g.player(Two).hand.len(), 20);
}

#[test]
fn each_draw_triggers_separately_and_destroying_the_source_leaves_the_damage_on_the_stack() {
    let mut p = player(&["Inspiration"], 10);
    p.put_in_play(card("Underworld Dreams"));
    let mut g = Game::new([p, player(&["Stifle", "Disenchant"], 9)]);
    g.phase = Phase::Main1;
    g.cast_without_paying(One, 0, Target::Player(Two)).unwrap();
    g.resolve_top().unwrap();
    assert_eq!((g.player(Two).life, g.stack_size()), (20, 2));
    let trigger = g.abilities_on_stack().last().unwrap().id;
    g.cast_without_paying(Two, 0, Target::Ability(trigger))
        .unwrap();
    g.resolve_top().unwrap();
    assert_eq!(g.stack_size(), 1);
    let source = g.player(One).battlefield[0].id;
    g.cast_without_paying(
        Two,
        0,
        Target::Creature {
            controller: One,
            id: source,
        },
    )
    .unwrap();
    g.resolve_top().unwrap();
    assert!(g.player(One).battlefield.is_empty());
    g.resolve_top().unwrap();
    assert_eq!(g.player(Two).life, 19);
}

#[test]
fn draw_limits_count_earlier_draws_and_reset_for_both_players_at_the_turn_boundary() {
    let mut g = Game::new([player(&[], 12), player(&[], 9)]);
    g.phase = Phase::Main1;
    g.draw_cards(Two, 1);
    g.add_card_to_zone(
        One,
        PlayerZone::Battlefield,
        card("Spirit of the Labyrinth"),
    );
    assert!(!g.can_draw(Two));
    assert!(g.can_draw(One));
    g.draw_cards(Two, 4);
    assert_eq!(g.player(Two).library.len(), 8);
    g.phase = Phase::End;
    g.advance().unwrap();
    assert!(g.can_draw(Two));
    g.add_card_to_zone(One, PlayerZone::Battlefield, card("Underworld Dreams"));
    while g.phase != Phase::Draw {
        g.advance().unwrap();
    }
    assert_eq!(g.stack_size(), 1);
    assert!(!g.can_draw(Two));
    g.resolve_top().unwrap();
    assert_eq!(g.player(Two).life, 19);
}

#[test]
fn a_response_changes_both_numbers_used_by_peer_when_it_resolves() {
    let mut g = Game::new([
        player(&["Peer into the Abyss"], 10),
        player(&["Inspiration", "Lightning Bolt"], 11),
    ]);
    g.phase = Phase::Main1;
    g.cast_without_paying(One, 0, Target::Player(Two)).unwrap();
    g.cast_without_paying(Two, 0, Target::Player(Two)).unwrap();
    g.resolve_top().unwrap();
    g.cast_without_paying(Two, 0, Target::Player(Two)).unwrap();
    g.resolve_top().unwrap();
    assert_eq!((g.player(Two).life, g.player(Two).library.len()), (17, 9));
    g.resolve_top().unwrap();
    assert_eq!((g.player(Two).life, g.player(Two).library.len()), (8, 4));
}

#[test]
fn the_ai_pays_a_safe_x_for_its_own_library_and_can_still_choose_a_larger_x_against_an_opponent() {
    for spell in ["Mind Spring", "Braingeyser"] {
        let mut p = player(&[spell], 3);
        for _ in 0..10 {
            p.put_in_play(card("Island"));
        }
        let mut g = Game::new([p, player(&[], 3)]);
        g.phase = Phase::Main1;
        let source = CastFrom::Hand(0);
        let self_target = if spell == "Mind Spring" {
            Target::None
        } else {
            Target::Player(One)
        };
        assert_eq!(g.ai_x(source, self_target), 2);
        if spell == "Braingeyser" {
            assert_eq!(g.ai_x(source, Target::Player(Two)), 8);
        }
        g.cast_from_x(source, self_target, g.ai_x(source, self_target))
            .unwrap();
        g.resolve_top().unwrap();
        assert_eq!(g.player(One).library.len(), 1);
    }
}
