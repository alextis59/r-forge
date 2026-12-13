use forge_native::{
    catalog::Catalog,
    duel::parse_card,
    game::{
        Card, Game, Phase, Player,
        Seat::{self, One, Two},
        board_ability::{Play, Targets},
        card_identity::PlayerZone,
        depths::PermanentRef,
        power_up::Payment,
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
fn board(lands: usize, hosts: &[&str]) -> Player<'static> {
    let mut p = Player::default();
    for _ in 0..lands {
        p.put_in_play(card("Plains"));
    }
    for &host in hosts {
        p.put_in_play(card(host));
    }
    p
}
fn action(g: &Game, seat: Seat, name: &str, ability: usize) -> Play {
    let id = g
        .player(seat)
        .battlefield
        .iter()
        .find(|b| b.card.name == name)
        .unwrap()
        .id;
    Play {
        source: PermanentRef {
            controller: seat,
            id,
        },
        ability,
        targets: Targets::All,
    }
}
#[test]
fn changing_controller_keeps_spent_uses_and_the_stack_still_modifies_the_same_permanent() {
    let mut g = Game::new([
        board(5, &["Brave Brawler"]),
        board(6, &["Island", "Island", "Vedalken Orrery"]),
    ]);
    g.phase = Phase::Main1;
    let original = action(&g, One, "Brave Brawler", 0);
    g.activate_power_up(original, Payment::Normal).unwrap();
    // Change controllers while the first activation is still on the stack.
    let target = forge_native::game::Target::Creature {
        controller: One,
        id: original.source.id,
    };
    g.add_card_to_zone(Two, PlayerZone::Hand, card("Control Magic"));
    g.cast_with_priority(Two, forge_native::game::CastFrom::Hand(0), target, 0)
        .unwrap();
    g.resolve_top().unwrap();
    let borrowed = action(&g, Two, "Brave Brawler", 0);
    assert!(g.activate_power_up(borrowed, Payment::Normal).is_err());
    g.resolve_stack().unwrap();
    assert_eq!(
        g.player(Two)
            .battlefield
            .iter()
            .find(|b| b.id == borrowed.source.id)
            .unwrap()
            .plus_one_counters,
        2
    );
}
#[test]
fn the_free_alternative_is_consumed_on_activation_and_refreshes_for_the_next_turn() {
    let mut g = Game::new([
        board(
            0,
            &["Advancing the Spirit", "Brave Brawler", "Volcanic Villain"],
        ),
        board(0, &[]),
    ]);
    g.phase = Phase::Main1;
    let first = action(&g, One, "Brave Brawler", 0);
    let next = action(&g, One, "Volcanic Villain", 0);
    assert!(g.activate_power_up(first, Payment::Normal).is_err());
    g.activate_power_up(first, Payment::Free).unwrap();
    assert!(g.activate_power_up(next, Payment::Free).is_err());
    g.resolve_top().unwrap();
    g.turn += 1;
    g.active = Two;
    assert!(g.activate_power_up(next, Payment::Free).is_err());
    g.turn += 1;
    g.active = One;
    g.activate_power_up(next, Payment::Free).unwrap();
    g.resolve_top().unwrap();
    assert_eq!(
        g.player(One).battlefield.last().unwrap().plus_one_counters,
        2
    );
}
#[test]
fn two_abilities_on_one_permanent_have_distinct_activation_counts_and_simulations_are_isolated() {
    let mut p = board(0, &["Advancing the Spirit"]);
    let script = "Name:Training Hero\nManaCost:0\nTypes:Creature Human Hero\nPT:1/1\nA:AB$ PutCounter | Cost$ 0 | Defined$ Self | CounterType$ P1P1 | CounterNum$ 1 | PowerUp$ True\nA:AB$ PutCounter | Cost$ 0 | Defined$ Self | CounterType$ P1P1 | CounterNum$ 2 | PowerUp$ True";
    p.put_in_play(parse_card(script).unwrap());
    let mut g = Game::new([p, Player::default()]);
    let first = action(&g, One, "Training Hero", 0);
    let second = action(&g, One, "Training Hero", 1);
    let mut branch = g.clone();
    branch.activate_power_up(first, Payment::Normal).unwrap();
    assert!(branch.activate_power_up(first, Payment::Normal).is_err());
    branch.activate_power_up(second, Payment::Normal).unwrap();
    branch.resolve_stack().unwrap();
    assert_eq!(
        branch
            .player(One)
            .battlefield
            .last()
            .unwrap()
            .plus_one_counters,
        3
    );
    g.activate_power_up(first, Payment::Normal).unwrap();
    g.resolve_stack().unwrap();
    assert_eq!(
        g.player(One).battlefield.last().unwrap().plus_one_counters,
        1
    );
}
