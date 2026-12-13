use forge_native::{
    ability::mana::{activated_abilities, cost_moves_library, effect_moves_library},
    catalog::Catalog,
    duel::{AiPolicy, PriorityPlay, choose_priority_play, parse_card},
    game::{
        Card, CastFrom, Game, Phase, Player,
        Seat::{One, Two},
        Target,
    },
    mana::Color,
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
#[test]
fn paying_a_mill_cost_does_not_produce_mana_until_the_activation_resolves() {
    let mut a = Player::default();
    a.put_in_play(card("Millikin"));
    a.battlefield[0].summoning_sick = false;
    a.library.push(card("Forest"));
    a.hand.push(card("Sol Ring"));
    let mut b = Player::default();
    b.put_in_play(card("Island"));
    b.hand.push(card("Stifle"));
    let mut g = Game::new([a, b]);
    g.phase = Phase::Main1;
    let source = g.player(One).battlefield[0].id;
    assert!(g.cast_from_x(CastFrom::Hand(0), Target::None, 0).is_err());
    assert_eq!(
        choose_priority_play(&mut g, One, AiPolicy::default()),
        Some(PriorityPlay::LibraryMana(source))
    );
    g.activate_library_mana(One, source).unwrap();
    let mut countered = g.clone();
    let activation = countered.abilities_on_stack().next().unwrap().id;
    countered
        .cast_with_priority(Two, CastFrom::Hand(0), Target::Ability(activation), 0)
        .unwrap();
    countered.resolve_stack().unwrap();
    assert!(countered.player(One).mana_pool.is_empty());
    assert!(countered.player(One).battlefield[0].tapped);
    assert_eq!(countered.player(One).graveyard[0].name, "Forest");
    assert!(g.player(One).mana_pool.is_empty());
    g.resolve_top().unwrap();
    assert_eq!(g.player(One).mana_pool, vec![1 << Color::Colorless as u8]);
    g.cast_from_x(CastFrom::Hand(0), Target::None, 0).unwrap();
}

#[test]
fn sacrificing_a_sphere_and_choosing_a_color_are_separate_decisions() {
    let mut a = Player::default();
    a.put_in_play(card("Forest"));
    a.put_in_play(card("Chromatic Sphere"));
    a.hand.push(card("Lightning Bolt"));
    a.library.push(card("Island"));
    let mut g = Game::new([a, Player::default()]);
    g.phase = Phase::Main2;
    let source = g.player(One).battlefield[1].id;
    g.activate_library_mana(One, source).unwrap();
    assert_eq!(g.player(One).graveyard[0].name, "Chromatic Sphere");
    assert_eq!(g.player(One).hand.len(), 1);
    assert!(g.resolve_library_mana(&[Color::Colorless]).is_err());
    assert_eq!(g.stack_size(), 1);
    let mut auto = g.clone();
    auto.resolve_top().unwrap();
    assert_eq!(auto.player(One).mana_pool, vec![1 << Color::Red as u8]);
    g.resolve_library_mana(&[Color::Blue]).unwrap();
    assert_eq!(g.player(One).hand[1].name, "Island");
    assert_eq!(g.player(One).mana_pool, vec![1 << Color::Blue as u8]);
}
#[test]
fn a_mandatory_mill_cost_cannot_be_paid_from_an_empty_library() {
    let mut a = Player::default();
    a.put_in_play(card("Deranged Assistant"));
    a.battlefield[0].summoning_sick = false;
    let mut g = Game::new([a, Player::default()]);
    let id = g.player(One).battlefield[0].id;
    assert!(g.activate_library_mana(One, id).is_err());
    assert!(!g.player(One).battlefield[0].tapped);
    assert_eq!(g.stack_size(), 0);
}
#[test]
fn library_movement_reads_cost_parts_and_the_current_face_only() {
    assert!(!cost_moves_library(
        "Discard<1/Card/has Mill<1> in the name>"
    ));
    assert!(cost_moves_library(
        "1 T PutCardToLibFromBattlefield<1/0/Card>"
    ));
    assert!(effect_moves_library(
        "ChangeZoneAll",
        "Origin$ Exile,library"
    ));
    let script = "A:AB$ Mana | Cost$ T | SubAbility$ Tail\nSVar:Tail:DB$ Scry\nALTERNATE\nA:AB$ Draw | Cost$ T\nSVar:Tail:DB$ Draw";
    let abilities = activated_abilities(script).unwrap();
    assert_eq!(abilities.len(), 1);
    assert!(abilities[0].is_mana_ability);
    assert!(
        activated_abilities("A:AB$ Mana | SubAbility$ Loop\nSVar:Loop:DB$ Mana | SubAbility$ Loop")
            .is_err()
    );
}

#[test]
fn pendant_uses_the_milled_cards_colored_symbols_even_if_the_card_leaves_the_graveyard() {
    let mut p = Player::default();
    p.put_in_play(card("Charmed Pendant"));
    p.library.push(card("Kitchen Finks"));
    let mut g = Game::new([p, Player::default()]);
    g.activate_library_mana(One, g.player(One).battlefield[0].id)
        .unwrap();
    g.exile_from_graveyard(One, 0).unwrap();
    assert!(g.resolve_library_mana(&[Color::Red, Color::White]).is_err());
    g.resolve_library_mana(&[Color::Green, Color::White])
        .unwrap();
    assert_eq!(g.player(One).mana_pool, vec![16, 1]);
}
#[test]
fn selvala_counts_the_cards_revealed_on_resolution_and_both_players_draw() {
    use forge_native::game::Destination;
    let mut p = Player::default();
    p.put_in_play(card("Selvala, Explorer Returned"));
    p.battlefield[0].summoning_sick = false;
    p.library = vec![card("Forest"), card("Lightning Bolt"), card("Forest")];
    let mut other = Player::default();
    other.library.push(card("Shock"));
    let mut g = Game::new([p, other]);
    let source = g.player(One).battlefield[0].id;
    g.activate_library_mana(One, source).unwrap();
    g.mill(One, 1);
    g.move_from_battlefield(One, source, Destination::Hand)
        .unwrap();
    assert!(g.resolve_library_mana(&[Color::Green]).is_err());
    g.resolve_top().unwrap();
    assert_eq!(g.player(One).life, 22);
    assert_eq!(g.player(One).mana_pool, vec![16, 16]);
    assert_eq!(g.player(One).hand.last().unwrap().name, "Lightning Bolt");
    assert_eq!(g.player(Two).hand[0].name, "Shock");
    assert_eq!(g.player(Two).hand[0].seen_in_hand_by, Some((One, g.turn)));
    assert_eq!(g.player(One).library.len(), 1);
}

#[test]
fn countering_forecast_leaves_the_card_revealed_and_spends_its_activation_for_the_turn() {
    let mut p = Player::default();
    let mut q = Player::default();
    p.hand.push(card("Sky Hussar"));
    p.library = vec![card("Island"); 8];
    q.library = vec![card("Island"); 8];
    for _ in 0..2 {
        p.put_in_play(card("Savannah Lions"));
    }
    q.hand.push(card("Stifle"));
    q.put_in_play(card("Island"));
    let mut g = Game::new([p, q]);
    g.phase = forge_native::game::Phase::Upkeep;
    let taps: Vec<_> = g.player(One).battlefield.iter().map(|b| b.id).collect();
    assert!(g.activate_forecast(One, 0, &[taps[0], taps[0]]).is_err());
    assert!(g.player(One).battlefield.iter().all(|b| !b.tapped));
    g.activate_forecast(One, 0, &taps).unwrap();
    assert!(g.player(One).hand[0].forecast_revealed);
    let ability = g.abilities_on_stack().next().unwrap().id;
    g.cast_with_priority(Two, CastFrom::Hand(0), Target::Ability(ability), 0)
        .unwrap();
    g.resolve_stack().unwrap();
    assert_eq!(g.player(One).hand.len(), 1);
    assert_eq!(g.player(One).library.len(), 8);
    assert!(g.player(One).battlefield.iter().all(|b| b.tapped));
    assert!(g.activate_forecast(One, 0, &taps).is_err());
    g.advance().unwrap();
    assert!(!g.player(One).hand[0].forecast_revealed);
}
#[test]
fn skyscribing_forecast_draws_one_each_without_spending_the_spell_and_its_cast_draws_x() {
    let mut p = Player::default();
    let mut q = Player::default();
    p.hand.push(card("Skyscribing"));
    p.library = vec![card("Island"); 10];
    q.library = vec![card("Forest"); 10];
    for _ in 0..7 {
        p.put_in_play(card("Island"));
    }
    let mut g = Game::new([p, q]);
    g.phase = forge_native::game::Phase::Upkeep;
    g.activate_forecast(One, 0, &[]).unwrap();
    g.resolve_stack().unwrap();
    assert_eq!((g.player(One).hand.len(), g.player(Two).hand.len()), (2, 1));
    assert!(g.activate_forecast(One, 0, &[]).is_err());
    g.phase = forge_native::game::Phase::Main1;
    g.cast_with_priority(One, CastFrom::Hand(0), Target::None, 2)
        .unwrap();
    g.resolve_stack().unwrap();
    assert_eq!((g.player(One).hand.len(), g.player(Two).hand.len()), (3, 3));
}

#[test]
fn sacrificing_a_named_star_during_spell_payment_defers_its_draw_until_priority() {
    use forge_native::game::{card_identity::PlayerZone, cast_restriction::EntryChoice};
    let mut a = Player::default();
    a.put_in_play(card("Forest"));
    a.put_in_play(card("Chromatic Star"));
    a.library.push(card("Island"));
    a.hand.push(card("Lightning Bolt"));
    let mut game = Game::new([a, Player::default()]);
    game.phase = Phase::Main1;
    game.with_entry_choices(&[(Two, EntryChoice::Name(&card("Chromatic Star")))], |g| {
        g.add_card_to_zone(Two, PlayerZone::Battlefield, card("Pithing Needle"));
        Ok(())
    })
    .unwrap();
    let star = game.player(One).battlefield[1].id;
    for commit in [true, false] {
        let mut g = game.clone();
        let mut payment = g.begin_spell_payment(One, 0).unwrap();
        let units = payment
            .activate_filter(One, star, 0, &[Color::Red])
            .unwrap();
        assert_eq!(units.len(), 1);
        assert_eq!(payment.game().stack_size(), 0);
        assert_eq!(
            payment.game().player(One).graveyard[0].name,
            "Chromatic Star"
        );
        payment.pay(&units).unwrap();
        if commit {
            payment.cast(Target::Player(Two), 0).unwrap();
            assert_eq!(g.stack_size(), 2);
        } else {
            payment.cancel();
            assert_eq!(g.stack_size(), 1);
            assert!(
                g.player(One)
                    .hand
                    .iter()
                    .any(|c| c.name == "Lightning Bolt")
            );
        }
        g.resolve_top().unwrap();
        assert!(g.player(One).hand.iter().any(|c| c.name == "Island"));
        assert_eq!(g.player(Two).life, 20);
        g.resolve_stack().unwrap();
        assert_eq!(g.player(Two).life, if commit { 17 } else { 20 });
    }
}
