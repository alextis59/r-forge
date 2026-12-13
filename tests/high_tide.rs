use forge_native::{
    catalog::Catalog,
    duel::{AiPolicy, PriorityPlay, choose_priority_play, parse_card},
    game::{
        Card, CastFrom, Destination, Game, Phase, Player,
        Seat::{One, Two},
        Target,
        card_identity::PlayerZone,
    },
    mana::Color::{Black, Blue, Red, White},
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
fn resolved(names: &[&str]) -> Game<'static> {
    let mut p = Player::default();
    for &name in names {
        p.hand.push(card(name));
        p.mana_pool.push(if name == "High Tide" { 2 } else { 4 });
    }
    let mut g = Game::new([p, Player::default()]);
    g.phase = Phase::Main1;
    for _ in names {
        g.cast_main(0, Target::None).unwrap();
        g.resolve_stack().unwrap();
    }
    g
}
fn permanent(g: &mut Game<'static>, name: &str) -> u64 {
    g.add_card_to_zone(One, PlayerZone::Battlefield, card(name));
    g.player(One).battlefield.last().unwrap().id
}
fn pay(g: &mut Game<'static>, cost: &str) -> bool {
    let mut c = Card::plain("Payment");
    c.cost = cost.parse().unwrap();
    let i = g.player(One).hand.len();
    g.add_card_to_zone(One, PlayerZone::Hand, c);
    g.pay_spell_cost(One, i).is_ok()
}

#[test]
fn snow_and_dual_lands_pay_only_with_the_colors_and_snow_they_generate() {
    for (name, spells, choices) in [
        ("Snow-Covered Island", vec!["High Tide"; 2], vec![Blue]),
        ("Tundra", vec!["High Tide"], vec![Blue, White]),
        (
            "Underground Sea",
            vec!["High Tide", "Bubbling Muck"],
            vec![Blue, Black],
        ),
        ("Mountain", vec!["High Tide", "Bubbling Muck"], vec![Red]),
    ] {
        let mut g = resolved(&spells);
        let id = permanent(&mut g, name);
        let tapped: Vec<_> = choices
            .into_iter()
            .map(|color| {
                let mut clone = g.clone();
                clone.activate_mana(One, id, color, None).unwrap();
                clone
            })
            .collect();
        for cost in [
            "W", "U", "B", "R", "S", "W U", "U U", "U B", "B B", "S S", "S U U", "U B B", "U U B",
            "3", "4", "C",
        ] {
            let mut manual_leftovers = Vec::new();
            for mut manual in tapped.iter().cloned() {
                if pay(&mut manual, cost) {
                    let mut pool = manual.player(One).mana_pool.clone();
                    pool.sort_unstable();
                    manual_leftovers.push(pool);
                }
            }
            let mut automatic = g.clone();
            let success = pay(&mut automatic, cost);
            assert_eq!(success, !manual_leftovers.is_empty(), "{name} pays {cost}");
            assert_eq!(automatic.player(One).battlefield[0].tapped, success);
            if success {
                let mut pool = automatic.player(One).mana_pool.clone();
                pool.sort_unstable();
                assert!(
                    manual_leftovers.contains(&pool),
                    "{name} after {cost}: {pool:?}"
                );
            }
        }
    }
}

#[test]
fn a_land_filter_pays_its_activation_before_earning_a_single_bonus() {
    let mut g = resolved(&["Bubbling Muck"]);
    let urborg = permanent(&mut g, "Urborg, Tomb of Yawgmoth");
    let filter = permanent(&mut g, "Skycloud Expanse");
    g.activate_mana(One, urborg, Black, None).unwrap();
    assert!(pay(&mut g, "B B"));
    g.check_state_effects();
    assert!(g.player(One).battlefield[1].card.has_type("Swamp"));
    assert!(
        g.activate_mana_filter(One, filter, 0, &[White, Blue])
            .is_err()
    );
    assert!(!g.player(One).battlefield[1].tapped);
    let petal = permanent(&mut g, "Lotus Petal");
    g.activate_mana(One, petal, Red, None).unwrap();
    let mut manual = g.clone();
    manual
        .activate_mana_filter(One, filter, 0, &[White, Blue])
        .unwrap();
    assert_eq!(manual.player(One).mana_pool, [1, 2, 4]);
    assert!(pay(&mut g, "W U B"));
    assert!(g.player(One).mana_pool.is_empty());
    assert!(g.player(One).battlefield[1].tapped);
}

#[test]
fn a_land_that_loses_its_island_type_stops_earning_mana_immediately() {
    let mut g = resolved(&["High Tide"]);
    let dual = permanent(&mut g, "Tundra");
    let moon = permanent(&mut g, "Blood Moon");
    g.check_state_effects();
    let mut mountain = g.clone();
    mountain.activate_mana(One, dual, Red, None).unwrap();
    assert_eq!(mountain.player(One).mana_pool, [8]);
    g.move_from_battlefield(One, moon, Destination::Hand)
        .unwrap();
    g.check_state_effects();
    g.activate_mana(One, dual, White, None).unwrap();
    assert_eq!(g.player(One).mana_pool, [1, 2]);
}

#[test]
fn the_flat_picker_holds_both_spells_and_refuses_a_protected_or_empty_library() {
    let mut p = Player::default();
    for name in ["High Tide", "Palinchron", "Stroke of Genius"] {
        p.hand.push(card(name));
    }
    for _ in 0..3 {
        p.put_in_play(card("Island"));
    }
    let mut g = Game::new([p, Player::default()]);
    let mut empty = g.clone();
    g.add_card_to_zone(Two, PlayerZone::Library, card("Forest"));
    g.phase = Phase::Main1;
    let policy = AiPolicy {
        spell_search: Some(Default::default()),
        ..Default::default()
    };
    assert!(choose_priority_play(&mut g, One, policy).is_none());
    for _ in 0..2 {
        permanent(&mut g, "Island");
    }
    assert_eq!(
        g.high_tide_play(One),
        Some(PriorityPlay::Cast(CastFrom::Hand(0), Target::None))
    );
    for name in ["Platinum Angel", "Laboratory Maniac"] {
        let mut trial = g.clone();
        trial.add_card_to_zone(Two, PlayerZone::Battlefield, card(name));
        assert!(trial.high_tide_play(One).is_none(), "{name}");
    }
    empty.phase = Phase::Main1;
    for _ in 0..2 {
        permanent(&mut empty, "Island");
    }
    assert!(empty.high_tide_play(One).is_none());
}

#[test]
fn command_zone_scenarios_restore_the_same_shared_triggers_for_both_seats() {
    let source = resolved(&["High Tide"]);
    let effect = source.player(One).command_zone.last().unwrap().clone();
    let mut before = source.player(One).clone();
    before.command_zone.clear();
    before.put_in_play(card("Island"));
    let mut other = Player::default();
    other.put_in_play(card("Island"));
    let mut empty = Game::new([before.clone(), other.clone()]);
    let own = empty.player(One).battlefield[0].id;
    empty.activate_mana(One, own, Blue, None).unwrap();
    assert_eq!(empty.player(One).mana_pool, [2]);
    other.command_zone.push(effect.clone());
    let mut g = Game::new([before, other]);
    let own = g.player(One).battlefield[0].id;
    g.activate_mana(One, own, Blue, None).unwrap();
    assert_eq!(g.player(One).mana_pool, [2, 2]);
    g.add_card_to_zone(One, PlayerZone::Command, effect);
    let enemy = g.player(Two).battlefield[0].id;
    g.activate_mana(Two, enemy, Blue, None).unwrap();
    assert_eq!(g.player(Two).mana_pool, [2, 2, 2]);
}
