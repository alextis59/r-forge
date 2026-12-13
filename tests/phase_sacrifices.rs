use forge_native::{
    catalog::Catalog,
    duel::parse_card,
    game::{
        Card, Game, LibraryChoice, Phase, Player,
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
fn board(names: &[&str]) -> Player<'static> {
    let mut p = Player::default();
    for name in names {
        p.put_in_play(card(name));
    }
    p
}

#[test]
fn unpaid_upkeep_sacrifices_the_drake_and_a_paid_upkeep_taps_the_island() {
    let mut g = Game::new([board(&["Spindrift Drake", "Island"]), board(&[])]);
    let mut declined = g.clone();
    declined.resolve_phase_mana_payment(false).unwrap();
    assert_eq!(declined.player(One).graveyard[0].name, "Spindrift Drake");
    assert!(!declined.player(One).battlefield[0].tapped);
    g.resolve_phase_mana_payment(true).unwrap();
    assert!(g.player(One).battlefield[1].tapped);
    assert_eq!(g.player(One).battlefield.len(), 2);

    let mut g = Game::new([board(&["Spindrift Drake", "Mountain"]), board(&[])]);
    assert!(g.resolve_phase_mana_payment(true).is_err());
    assert_eq!(g.stack_size(), 1);
    g.resolve_top().unwrap();
    assert_eq!(g.player(One).graveyard[0].name, "Spindrift Drake");
}

#[test]
fn anowon_requires_each_player_to_choose_one_nonvampire_before_anything_dies() {
    let mut g = Game::new([
        board(&["Anowon, the Ruin Sage", "Runeclaw Bear"]),
        board(&["Adelbert Steiner", "Grizzly Bears"]),
    ]);
    for illegal in [[Some(0), Some(1)], [Some(1), None], [None, Some(0)]] {
        assert!(g.resolve_phase_sacrifice(illegal).is_err());
        assert_eq!(g.stack_size(), 1);
        assert!(g.player(One).graveyard.is_empty() && g.player(Two).graveyard.is_empty());
    }
    g.resolve_phase_sacrifice([Some(1), Some(1)]).unwrap();
    assert_eq!(g.player(One).graveyard[0].name, "Runeclaw Bear");
    assert_eq!(g.player(Two).graveyard[0].name, "Grizzly Bears");
}

#[test]
fn world_rule_keeps_the_newest_across_both_seats_and_removes_all_tied_for_newest() {
    let world = "Pillar Tombs of Aku";
    let mut g = Game::before_first_upkeep([board(&[]), board(&[])], One);
    let first = g.add_card_to_zone(One, PlayerZone::Battlefield, card(world));
    let second = g.add_card_to_zone(Two, PlayerZone::Battlefield, card(world));
    assert_eq!(g.player(One).graveyard[0].game_id, Some(first));
    assert_eq!(g.player(Two).battlefield[0].card.game_id, Some(second));
    let mut g = Game::new([board(&[]), board(&[])]);
    g.phase = Phase::Main1;
    g.add_card_to_zone(One, PlayerZone::Hand, card("Show and Tell"));
    for seat in [One, Two] {
        g.add_card_to_zone(seat, PlayerZone::Hand, card(world));
    }
    g.cast_without_paying(One, 0, Target::None).unwrap();
    g.resolve_show_and_tell([Some(0), Some(0)]).unwrap();
    for seat in [One, Two] {
        assert!(g.player(seat).battlefield.is_empty());
        assert!(g.player(seat).graveyard.iter().any(|c| c.name == world));
    }
    assert_eq!(g.stack_size(), 0);
}

#[test]
fn pillar_penalty_resolves_even_after_a_new_world_replaces_its_source() {
    let world = "Pillar Tombs of Aku";
    let mut g = Game::new([board(&["Runeclaw Bear"]), board(&[world])]);
    let new_world = g.add_card_to_zone(Two, PlayerZone::Battlefield, card(world));
    g.resolve_phase_sacrifice([None, None]).unwrap();
    assert_eq!(g.player(One).life, 15);
    assert_eq!(g.player(Two).battlefield[0].card.game_id, Some(new_world));
}

#[test]
fn sacrifice_triggers_stack_in_turn_order_and_can_be_countered_individually() {
    let mut g = Game::new([board(&["Ball Lightning"]), board(&["Ball Lightning"])]);
    g.phase = Phase::Main2;
    g.advance().unwrap();
    let targets: Vec<_> = g.stack_targets().collect();
    assert_eq!(targets.iter().map(|t| t.0).collect::<Vec<_>>(), [One, Two]);
    g.add_card_to_zone(One, PlayerZone::Hand, card("Stifle"));
    g.cast_without_paying(One, 0, targets[1].1).unwrap();
    g.resolve_stack().unwrap();
    assert!(g.player(One).battlefield.is_empty());
    assert_eq!(g.player(Two).battlefield.len(), 1);
}

#[test]
fn surveil_on_cast_resolves_before_heroes_enter_and_receives_an_explicit_library_choice() {
    let mut p = board(&[
        "Fandaniel, Telophoroi Ascian",
        "Adelbert Steiner",
        "Bonesplitter",
    ]);
    p.library.push(card("Island"));
    p.hand.push(card("The Crystal's Chosen"));
    let mut g = Game::new([p, board(&["Runeclaw Bear", "Bonesplitter"])]);
    g.phase = Phase::Main1;
    assert_eq!(g.player(One).battlefield[1].power_toughness(), Some((3, 2)));
    g.cast_without_paying(One, 0, Target::None).unwrap();
    assert_eq!(g.stack_size(), 2);
    g.resolve_top_with_library_choices(&[LibraryChoice {
        keep: vec![],
        rest: vec![0],
    }])
    .unwrap();
    assert_eq!(g.player(One).graveyard[0].name, "Island");
    g.resolve_top().unwrap();
    let p = g.player(One);
    assert_eq!(p.battlefield[1].power_toughness(), Some((4, 3)));
    let heroes: Vec<_> = p
        .battlefield
        .iter()
        .filter(|b| b.card.is_token && b.card.has_type("Hero"))
        .collect();
    assert_eq!(heroes.len(), 4);
    assert!(
        heroes
            .iter()
            .all(|b| b.plus_one_counters == 1 && b.power_toughness() == Some((2, 2)))
    );
    assert_eq!(g.player(Two).battlefield[0].plus_one_counters, 0);
}

#[test]
fn fandaniel_uses_the_graveyard_at_resolution_and_only_accepts_nontokens() {
    let mut p = board(&["Fandaniel, Telophoroi Ascian"]);
    p.graveyard.push(card("Opt"));
    let mut opponent = board(&[]);
    let mut token = card("Grizzly Bears");
    token.is_token = true;
    opponent.put_in_play(token);
    let mut g = Game::new([p, opponent]);
    g.phase = Phase::Main2;
    g.advance().unwrap();
    assert!(g.resolve_phase_sacrifice([None, Some(0)]).is_err());
    g.exile_from_graveyard(One, 0).unwrap();
    g.resolve_top().unwrap();
    assert_eq!(g.player(Two).life, 20);
    assert_eq!(g.player(Two).battlefield.len(), 1);
}

#[test]
fn opposing_werewolf_transform_resolves_before_the_active_players_upkeep_sacrifice() {
    let mut g = Game::new([board(&["Spindrift Drake"]), board(&["Reckless Waif"])]);
    assert_eq!(
        g.stack_targets().map(|t| t.0).collect::<Vec<_>>(),
        [One, Two]
    );
    g.resolve_top().unwrap();
    assert_eq!(g.player(Two).battlefield[0].card.name, "Merciless Predator");
    g.resolve_top().unwrap();
    assert_eq!(g.player(One).graveyard[0].name, "Spindrift Drake");
}
