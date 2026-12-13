use forge_native::{
    catalog::Catalog,
    duel::{AiPolicy, PriorityPlay, choose_priority_play, parse_card},
    game::{
        Card, CastFrom, Game, Outcome, Phase, Player,
        Seat::{One, Two},
        Target,
        board_ability::{Play, Targets},
        depths::PermanentRef,
    },
};
use std::sync::OnceLock;

fn card(name: &str) -> Card<'static> {
    static DATA: OnceLock<Catalog> = OnceLock::new();
    parse_card(
        DATA.get_or_init(|| Catalog::installed().unwrap())
            .get(name)
            .unwrap(),
    )
    .unwrap()
}
fn board(lands: usize, doubling: bool) -> Game<'static> {
    let (mut p, mut q) = (Player::default(), Player::default());
    for _ in 0..lands {
        p.put_in_play(card("Forest"));
    }
    if doubling {
        p.put_in_play(card("Doubling Season"));
    }
    p.hand.push(card("Walking Ballista"));
    q.hand.push(card("Stifle"));
    q.library.push(card("Forest"));
    let mut g = Game::new([p, q]);
    g.phase = Phase::Main1;
    g
}

#[test]
fn the_counter_is_spent_before_priority_and_the_last_shot_survives_its_source() {
    let mut g = board(6, false);
    g.cast_from_x(CastFrom::Hand(0), Target::None, 1).unwrap();
    g.resolve_top().unwrap();
    let ballista = g.player(One).battlefield.last().unwrap();
    assert_eq!(ballista.plus_one_counters, 1);
    let source = PermanentRef {
        controller: One,
        id: ballista.id,
    };
    g.activate_board_ability(Play {
        source,
        ability: 0,
        targets: Targets::All,
    })
    .unwrap();
    assert_eq!(
        g.player(One).battlefield.last().unwrap().plus_one_counters,
        1
    );
    g.resolve_top().unwrap();
    assert_eq!(
        g.player(One).battlefield.last().unwrap().plus_one_counters,
        2
    );
    assert!(
        g.activate_counter_damage(One, source.id, Target::None)
            .is_err()
    );
    g.activate_counter_damage(One, source.id, Target::Player(Two))
        .unwrap();
    let shot = g.abilities_on_stack().last().unwrap().id;
    g.cast_without_paying(Two, 0, Target::Ability(shot))
        .unwrap();
    g.resolve_top().unwrap();
    assert_eq!(g.stack_size(), 0);
    g.activate_counter_damage(One, source.id, Target::Player(Two))
        .unwrap();
    assert_eq!(g.player(One).graveyard[0].name, "Walking Ballista");
    assert_eq!((g.player(Two).life, g.stack_size()), (20, 1));
    g.resolve_top().unwrap();
    assert_eq!(g.player(Two).life, 19);
}

#[test]
fn x_entry_counters_use_replacements_and_the_picker_recognizes_lethal_repeated_shots() {
    let mut g = board(4, true);
    g.cast_from_x(CastFrom::Hand(0), Target::None, 2).unwrap();
    g.resolve_top().unwrap();
    let ballista = g.player(One).battlefield.last().unwrap();
    assert_eq!(ballista.plus_one_counters, 4);
    let source = ballista.id;
    g.set_life_total(Two, 4);
    for _ in 0..4 {
        assert_eq!(
            choose_priority_play(&mut g, One, AiPolicy::default()),
            Some(PriorityPlay::CounterDamage {
                source,
                target: Target::Player(Two)
            })
        );
        g.activate_counter_damage(One, source, Target::Player(Two))
            .unwrap();
        g.resolve_top().unwrap();
    }
    assert_eq!(g.outcome, Outcome::Win(One));
}

#[test]
fn one_mana_holds_a_double_x_creature_while_casting_it_for_zero_remains_legal() {
    let mut g = board(1, false);
    assert_eq!(choose_priority_play(&mut g, One, AiPolicy::default()), None);
    g.cast_from_x(CastFrom::Hand(0), Target::None, 0).unwrap();
    g.resolve_top().unwrap();
    assert_eq!(g.player(One).graveyard[0].name, "Walking Ballista");
}

#[test]
fn the_picker_preserves_its_last_counter_when_a_shield_stops_the_entire_volley() {
    use forge_native::game::card_identity::PlayerZone;
    let mut g = board(2, false);
    g.cast_from_x(CastFrom::Hand(0), Target::None, 1).unwrap();
    g.resolve_top().unwrap();
    g.set_life_total(Two, 1);
    g.add_card_to_zone(Two, PlayerZone::Hand, card("Mending Hands"));
    g.cast_without_paying(Two, 1, Target::Player(Two)).unwrap();
    g.resolve_top().unwrap();
    assert_eq!(choose_priority_play(&mut g, One, AiPolicy::default()), None);
    assert_eq!(
        g.player(One).battlefield.last().unwrap().plus_one_counters,
        1
    );
}
