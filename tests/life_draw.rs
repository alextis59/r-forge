use forge_native::{
    catalog::Catalog,
    duel::{AiPolicy, choose_block_groups, main_phase_with_limit, parse_card},
    game::{
        Card, Game, Outcome, Phase, Player,
        Seat::{One, Two},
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
fn board(lands: &[&str], creatures: &[&str]) -> Player<'static> {
    let mut p = Player::default();
    for name in lands.iter().chain(creatures) {
        p.put_in_play(card(name));
    }
    p
}
#[test]
fn a_life_draw_can_be_activated_tapped_or_summoning_sick_and_pays_before_drawing() {
    let mut p = board(&[], &["Griselbrand"]);
    p.library = vec![card("Island"); 14];
    let host = p.battlefield[0].id;
    p.battlefield[0].tapped = true;
    p.battlefield[0].summoning_sick = true;
    let mut g = Game::new([p, Player::default()]);
    for life in [13, 6] {
        g.activate_draw(One, host).unwrap();
        assert_eq!(g.player(One).life, life);
    }
    assert!(g.activate_draw(One, host).is_err());
    assert!(g.player(One).hand.is_empty());
    assert_eq!(g.stack_size(), 2);
    g.resolve_top().unwrap();
    assert_eq!(g.player(One).hand.len(), 7);
    g.resolve_top().unwrap();
    assert_eq!(g.player(One).hand.len(), 14);
    assert_eq!(g.outcome, Outcome::InProgress);
}
#[test]
fn a_player_can_spend_their_last_life_and_a_short_library_loses_only_on_draw() {
    for (life, library, expected_before_draw) in
        [(7, 7, Outcome::Win(Two)), (8, 6, Outcome::InProgress)]
    {
        let mut p = board(&[], &["Griselbrand"]);
        let host = p.battlefield[0].id;
        p.life = life;
        p.library = vec![card("Swamp"); library];
        let mut g = Game::new([p, Player::default()]);
        g.activate_draw(One, host).unwrap();
        assert_eq!(g.outcome, expected_before_draw);
        if g.outcome == Outcome::InProgress {
            g.resolve_top().unwrap();
            assert_eq!(g.player(One).hand.len(), 6);
            assert_eq!(g.outcome, Outcome::Win(Two));
        }
    }
}
#[test]
fn platinum_angel_protects_its_controller_and_stops_an_opponents_oracle_win() {
    let mut p = board(&[], &["Platinum Angel", "Griselbrand"]);
    let host = p.battlefield[1].id;
    p.life = 7;
    let mut opp = board(&[], &[]);
    opp.hand.push(card("Thassa's Oracle"));
    let mut g = Game::new([p, opp]);
    assert_eq!(g.draw_activation_problem(One, host), None);
    g.activate_draw(One, host).unwrap();
    g.resolve_top().unwrap();
    assert_eq!(g.player(One).life, 0);
    assert_eq!(g.outcome, Outcome::InProgress);
    g.cast_without_paying(Two, 0, forge_native::game::Target::None)
        .unwrap();
    g.resolve_with_responses().unwrap();
    assert_eq!(g.outcome, Outcome::InProgress);
    let angel = g.player(One).battlefield[0].id;
    g.move_from_battlefield(One, angel, forge_native::game::Destination::Exile)
        .unwrap();
    assert_eq!(g.outcome, Outcome::Win(Two));
}
#[test]
fn street_wraith_cycles_from_hand_at_instant_speed_for_two_life() {
    let mut p = Player::default();
    p.hand.push(card("Street Wraith"));
    p.library.push(card("Island"));
    p.life = 1;
    let mut g = Game::new([Player::default(), p.clone()]);
    assert!(g.cycle(Two, 0).is_err());
    assert_eq!(g.player(Two).hand.len(), 1);
    p.life = 3;
    let mut g = Game::new([Player::default(), p]);
    g.cycle(Two, 0).unwrap();
    assert_eq!(g.player(Two).life, 1);
    assert_eq!(g.player(Two).graveyard[0].name, "Street Wraith");
    assert!(g.player(Two).hand.is_empty());
    g.resolve_top().unwrap();
    assert_eq!(g.player(Two).hand[0].name, "Island");
}
#[test]
fn library_out_decks_can_cycle_a_wraith_to_find_a_spell_in_main_phase() {
    let mut p = Player::default();
    p.hand.push(card("Street Wraith"));
    p.library = vec![card("Balustrade Spy"); 4];
    p.library.extend(vec![card("Lightning Bolt"); 6]);
    p.library.push(card("Thassa's Oracle"));
    let mut g = Game::new([p, Player::default()]);
    g.phase = Phase::Main1;
    main_phase_with_limit(&mut g, AiPolicy::default(), 1).unwrap();
    assert_eq!(g.player(One).life, 18);
    assert_eq!(g.player(One).hand[0].name, "Thassa's Oracle");
    assert_eq!(g.player(One).graveyard[0].name, "Street Wraith");
}
#[test]
fn landwalk_checks_the_defenders_actual_lands_in_both_blocking_paths() {
    for (walker, land, unblockable) in [
        ("Street Wraith", "Swamp", true),
        ("Street Wraith", "Island", false),
        ("Rime Dryad", "Snow-Covered Forest", true),
        ("Rime Dryad", "Forest", false),
        ("Dryad Sophisticate", "Forgotten Cave", true),
        ("Dryad Sophisticate", "Snow-Covered Forest", false),
        ("Cat Warriors", "Forest", true),
        ("Bull Hippo", "Island", true),
        ("Canyon Wildcat", "Mountain", true),
        ("Righteous Avengers", "Plains", true),
    ] {
        let mut p = board(&[], &[walker]);
        p.battlefield[0].summoning_sick = false;
        let q = board(&[land], &["Grizzly Bears", "Grizzly Bears"]);
        let mut g = Game::new([p, q]);
        g.phase = Phase::Combat;
        let blocks = choose_block_groups(&g, One, &[0]).unwrap();
        if unblockable {
            assert!(blocks[0].blockers.is_empty(), "{walker} into {land}");
        }
        assert_eq!(
            g.combat(&[(0, Some(1))]).is_err(),
            unblockable,
            "{walker} into {land}"
        );
    }
}

#[test]
fn a_lifelink_attacker_does_not_change_another_attackers_already_assigned_damage() {
    for shadow_first in [false, true] {
        let mut names = ["Child of Night", "Death's Shadow"];
        if shadow_first {
            names.reverse();
        }
        let mut p = board(&[], &names);
        p.life = 6;
        let mut g = Game::new([p, Player::default()]);
        let shadow = usize::from(!shadow_first);
        assert_eq!(
            g.player(One).battlefield[shadow].power_toughness(),
            Some((7, 7))
        );
        g.phase = Phase::Combat;
        g.combat(&[(0, None), (1, None)]).unwrap();
        assert_eq!(g.player(Two).life, 11);
        assert_eq!(g.player(One).life, 8);
        assert_eq!(
            g.player(One).battlefield[shadow].power_toughness(),
            Some((5, 5))
        );
    }
}
