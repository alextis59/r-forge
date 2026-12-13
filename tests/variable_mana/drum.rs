use super::{Game, One, Two, card, player};
use forge_native::{
    game::{Card, Phase, Target, card_identity::PlayerZone},
    mana::Color,
};

#[test]
fn the_drum_taps_a_chosen_creature_even_if_it_is_summoning_sick() {
    let mut p = player(
        &["Springleaf Drum", "Llanowar Elves", "Serra Angel", "Island"],
        &[],
    );
    p.battlefield[1].summoning_sick = true;
    p.battlefield[2].tapped = true;
    let ids: Vec<_> = p.battlefield.iter().map(|b| b.id).collect();
    let mut g = Game::new([p, player(&[], &[])]);
    for invalid in [ids[0], ids[2], ids[3], u64::MAX] {
        assert!(
            g.activate_mana_tapping_creature(One, ids[0], Color::Blue, invalid)
                .is_err()
        );
    }
    assert!(g.activate_mana(One, ids[0], Color::Blue, None).is_err());
    assert!(
        g.activate_mana_tapping_creature(One, ids[0], Color::Colorless, ids[1])
            .is_err()
    );
    assert!(
        g.activate_mana_tapping_creature(Two, ids[0], Color::Blue, ids[1])
            .is_err()
    );
    for color in [
        Color::White,
        Color::Blue,
        Color::Black,
        Color::Red,
        Color::Green,
    ] {
        let mut copy = g.clone();
        copy.activate_mana_tapping_creature(One, ids[0], color, ids[1])
            .unwrap();
        assert_eq!(copy.stack_size(), 0);
        let p = copy.player(One);
        assert!(p.battlefield[0].tapped && p.battlefield[1].tapped);
        assert_eq!(p.mana_pool, [1 << color as u8]);
        assert!(
            copy.activate_mana_tapping_creature(One, ids[0], color, ids[1])
                .is_err()
        );
    }
    assert!(!g.player(One).battlefield[0].tapped && !g.player(One).battlefield[1].tapped);
    assert!(g.player(One).mana_pool.is_empty());
}

#[test]
fn planning_reserves_each_creature_and_backtracks_to_pay_other_colors() {
    let mut p = player(&["Springleaf Drum", "Llanowar Elves", "Grizzly Bears"], &[]);
    p.battlefield[1].summoning_sick = false;
    let mut spell = Card::plain("Payment");
    spell.cost = "G U".parse().unwrap();
    p.hand.push(spell);
    let mut g = Game::new([p, player(&[], &[])]);
    g.phase = Phase::Main1;
    g.pay_spell_cost(One, 0).unwrap();
    assert!(g.player(One).battlefield.iter().all(|b| b.tapped));
    assert!(g.player(One).mana_pool.is_empty());

    let mut g = Game::new([
        player(
            &["Springleaf Drum", "Springleaf Drum", "Grizzly Bears"],
            &["Counterspell"],
        ),
        player(&[], &[]),
    ]);
    assert!(g.pay_spell_cost(One, 0).is_err());
    assert!(g.player(One).battlefield.iter().all(|b| !b.tapped));
    g.add_card_to_zone(One, PlayerZone::Battlefield, card("Serra Angel"));
    g.pay_spell_cost(One, 0).unwrap();
    assert!(g.player(One).battlefield.iter().all(|b| b.tapped));
}

#[test]
fn with_only_the_drum_casting_a_spell_needs_an_untapped_creature() {
    let mut g = Game::new([player(&["Springleaf Drum"], &["Shock"]), player(&[], &[])]);
    g.phase = Phase::Main1;
    assert_eq!(g.player(One).available_mana_estimate(), 0);
    assert!(g.cast_main(0, Target::Player(Two)).is_err());
    g.add_card_to_zone(One, PlayerZone::Battlefield, card("Serra Angel"));
    g.add_card_to_zone(One, PlayerZone::Battlefield, card("Llanowar Elves"));
    g.cast_main(0, Target::Player(Two)).unwrap();
    assert!(g.player(One).battlefield[0].tapped);
    assert!(!g.player(One).battlefield[1].tapped);
    assert!(g.player(One).battlefield[2].tapped);
    g.resolve_stack().unwrap();
    assert_eq!(g.player(Two).life, 18);
}
