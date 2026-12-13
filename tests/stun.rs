use forge_native::{
    catalog::Catalog,
    duel::parse_card,
    game::{
        Card, CastFrom, Destination, Game, Phase, Player,
        Seat::{One, Two},
        Target,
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

fn cryomancer(draw: [&str; 2], opposing: &[&str]) -> Game<'static> {
    let mut p = Player::default();
    let mut q = Player::default();
    for _ in 0..5 {
        p.put_in_play(card("Island"));
    }
    p.hand.push(card("Seasoned Cryomancer"));
    for side in [&mut p, &mut q] {
        side.library.extend(std::iter::repeat_n(card("Forest"), 12));
    }
    p.library.extend(draw.map(card));
    for name in opposing {
        q.put_in_play(card(name));
    }
    let mut g = Game::new([p, q]);
    g.phase = Phase::Main2;
    g.cast_main(0, Target::None).unwrap();
    g.resolve_top().unwrap();
    g
}

#[test]
fn nonland_discards_determine_distinct_targets_after_drawing() {
    let mut g = cryomancer(
        ["Mountain", "Runeclaw Bear"],
        &["Grizzly Bears", "Flying Men"],
    );
    assert!(g.resolve_top_choosing_discards(|_, _| vec![0, 0]).is_err());
    assert!(g.player(One).hand.is_empty());
    assert_eq!(g.player(One).library.len(), 14);
    g.resolve_top_choosing_discards(|hand, n| {
        assert_eq!(n, 2);
        assert_eq!(
            hand.iter().map(|c| c.name).collect::<Vec<_>>(),
            ["Runeclaw Bear", "Mountain"]
        );
        vec![0, 1]
    })
    .unwrap();
    let bears = PermanentRef {
        controller: Two,
        id: g.player(Two).battlefield[0].id,
    };
    let flyer = PermanentRef {
        controller: Two,
        id: g.player(Two).battlefield[1].id,
    };
    assert!(g.choose_stun_targets(&[bears, flyer]).is_err());
    g.choose_stun_targets(&[flyer]).unwrap();
    g.resolve_top().unwrap();
    assert!(!g.player(Two).battlefield[0].tapped);
    assert!(g.player(Two).battlefield[1].tapped);
    assert_eq!(g.player(Two).battlefield[1].stun_counters, 1);
    g.phase = Phase::End;
    g.advance().unwrap();
    assert_eq!(g.active, Two);
    assert!(g.player(Two).battlefield[1].tapped);
    assert_eq!(g.player(Two).battlefield[1].stun_counters, 0);
    g.phase = Phase::End;
    g.advance().unwrap();
    g.phase = Phase::End;
    g.advance().unwrap();
    assert!(!g.player(Two).battlefield[1].tapped);
}

#[test]
fn target_limit_can_be_zero_and_a_creature_that_leaves_is_not_stunned_on_its_return() {
    let mut g = cryomancer(["Forest", "Island"], &["Grizzly Bears"]);
    g.resolve_top().unwrap();
    assert_eq!(g.stack_size(), 0);
    let mut g = cryomancer(
        ["Shivan Dragon", "Flying Men"],
        &["Grizzly Bears", "Runeclaw Bear"],
    );
    g.resolve_top().unwrap();
    let bears = PermanentRef {
        controller: Two,
        id: g.player(Two).battlefield[0].id,
    };
    let other = PermanentRef {
        controller: Two,
        id: g.player(Two).battlefield[1].id,
    };
    assert!(g.choose_stun_targets(&[bears, bears]).is_err());
    g.choose_stun_targets(&[bears, other]).unwrap();
    g.move_from_battlefield(Two, bears.id, Destination::Hand)
        .unwrap();
    g.put_from_hand_onto_battlefield(Two, 0).unwrap();
    g.resolve_top().unwrap();
    assert_eq!(g.player(Two).battlefield[0].stun_counters, 1);
    assert_eq!(g.player(Two).battlefield[1].stun_counters, 0);
    let mut g = cryomancer(["Shivan Dragon", "Flying Men"], &["Grizzly Bears"]);
    g.resolve_top().unwrap();
    g.choose_stun_targets(&[]).unwrap();
    g.resolve_top().unwrap();
    assert!(!g.player(Two).battlefield[0].tapped);
}

#[test]
fn cryomancer_can_exile_itself_in_response_and_countering_the_ability_does_not_refund_it() {
    let mut p = Player::default();
    let mut q = Player::default();
    for _ in 0..5 {
        p.put_in_play(card("Island"));
    }
    q.put_in_play(card("Island"));
    q.put_in_play(card("Mountain"));
    q.hand.extend([card("Shock"), card("Stifle")]);
    p.graveyard.push(card("Seasoned Cryomancer"));
    p.library.extend([card("Island"), card("Forest")]);
    let mut g = Game::with_starting_player([p, q], Two);
    g.phase = Phase::Main1;
    g.cast_main(0, Target::Player(One)).unwrap();
    let visit = g.player(One).graveyard[0].graveyard_id.unwrap();
    g.activate_graveyard_ability(One, visit).unwrap();
    assert_eq!(g.player(One).exile[0].name, "Seasoned Cryomancer");
    let ability = g.abilities_on_stack().last().unwrap().id;
    g.cast_with_priority(Two, CastFrom::Hand(0), Target::Ability(ability), 0)
        .unwrap();
    g.resolve_stack().unwrap();
    assert_eq!(g.player(One).life, 18);
    assert!(g.player(One).hand.is_empty());
    assert_eq!(g.player(One).exile.len(), 1);
}
