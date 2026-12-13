use forge_native::{
    catalog::Catalog,
    duel::{PriorityPlay, parse_card, simulation_candidates},
    game::{
        Card, CastFrom, Destination, Game, Phase, Player,
        Seat::{One, Two},
        SpellMana, Target,
        card_identity::CardId,
        split_card::Half::{Left, Right},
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

fn game(lands: &[&str], library: &[&str]) -> Game<'static> {
    let mut p = Player::default();
    for &land in lands {
        p.put_in_play(card(land));
    }
    p.hand.push(card("Fire // Ice"));
    p.library = library.iter().map(|name| card(name)).collect();
    let mut q = Player::default();
    q.put_in_play(card("Island"));
    q.put_in_play(card("Raging Goblin"));
    let mut g = Game::new([p, q]);
    g.phase = Phase::Main2;
    g
}

fn targets(g: &Game) -> [Target; 2] {
    [0, 1].map(|i| Target::Creature {
        controller: Two,
        id: g.player(Two).battlefield[i].id,
    })
}

fn trace(g: &Game, physical: CardId, step: &str) {
    let p = g.player(One);
    let q = g.player(Two);
    let split = g.card_by_id(physical).unwrap();
    let zone = match g.top_spell_id().and_then(|id| g.spell_on_stack(id)) {
        Some((spell, _)) if spell.game_id == Some(physical) => "Stack",
        _ if p.hand.iter().any(|c| c.game_id == Some(physical)) => "Hand",
        _ if p.graveyard.iter().any(|c| c.game_id == Some(physical)) => "Graveyard",
        _ => panic!("missing card"),
    };
    println!(
        "TRACE split-spell|{step}|{zone}|{}|{}|{}|{}|{}|{}|{}",
        split.display_name(),
        split.printed_mana_value(),
        q.life,
        q.battlefield.iter().any(|b| b.card.name == "Raging Goblin"),
        q.battlefield[0].tapped,
        p.hand.len(),
        p.library.len()
    );
}

#[test]
fn fire_divides_damage_and_restores_the_combined_card_after_resolution() {
    let mut g = game(&["Mountain", "Plains"], &["Forest"; 6]);
    let physical = g.player(One).hand[0].game_id.unwrap();
    let [_island, goblin] = targets(&g);
    let source = CastFrom::Hand(0);
    trace(&g, physical, "fire-hand");
    let printed = g.card_by_id(physical).unwrap();
    assert_eq!(printed.display_name(), "Fire // Ice");
    assert!(printed.is_named("Ice") && printed.is_named("Fire"));
    assert_eq!(printed.printed_mana_value(), 4);
    assert!(
        g.cast_split_dividing_damage(One, source, Left, &[])
            .is_err()
    );
    assert!(
        g.cast_split_dividing_damage(One, source, Left, &[(goblin, 1), (goblin, 1)])
            .is_err()
    );
    assert!(g.cast_from(source, Target::None).is_err());
    assert!(g.player(One).battlefield.iter().all(|body| !body.tapped));
    g.cast_split_dividing_damage(One, source, Left, &[(goblin, 1), (Target::Player(Two), 1)])
        .unwrap();
    let cast = g.card_by_id(physical).unwrap();
    assert_eq!(cast.display_name(), "Fire");
    assert_eq!(cast.printed_mana_value(), 2);
    assert_eq!(cast.colors, card("Shock").colors);
    trace(&g, physical, "fire-stack");
    g.resolve_top().unwrap();
    assert_eq!(g.player(Two).life, 19);
    assert_eq!(g.player(Two).graveyard[0].name, "Raging Goblin");
    assert_eq!(g.player(One).graveyard[0].game_id, Some(physical));
    trace(&g, physical, "fire-graveyard");
}

#[test]
fn ice_targets_a_land_and_draws_using_its_own_mana_cost() {
    let mut g = game(&["Island", "Plains"], &["Forest"; 6]);
    let physical = g.player(One).hand[0].game_id.unwrap();
    let [island, _goblin] = targets(&g);
    let source = CastFrom::Hand(0);
    trace(&g, physical, "ice-hand");
    assert!(
        g.cast_split_spell(
            One,
            source,
            Left,
            Target::Player(Two),
            0,
            SpellMana::Printed
        )
        .is_err()
    );
    assert_eq!(g.player(One).hand[0].display_name(), "Fire // Ice");
    assert_eq!(
        g.actionable_hand(One, std::time::Duration::from_secs(2)),
        vec![0]
    );
    g.cast_split_spell(One, source, Right, island, 0, SpellMana::Printed)
        .unwrap();
    assert!(g.resolve_top_tap_or_untap(false).is_err());
    trace(&g, physical, "ice-stack");
    g.resolve_top().unwrap();
    assert!(g.player(Two).battlefield[0].tapped);
    assert_eq!(g.player(One).hand[0].name, "Forest");
    assert_eq!(g.player(One).graveyard[0].display_name(), "Fire // Ice");
    trace(&g, physical, "ice-graveyard");
}

#[test]
fn a_missing_target_neither_reassigns_fire_damage_nor_allows_ice_to_draw() {
    let mut g = game(&["Mountain", "Island"], &["Forest"; 6]);
    let [island, goblin] = targets(&g);
    let mut ice = g.clone();
    g.cast_split_dividing_damage(
        One,
        CastFrom::Hand(0),
        Left,
        &[(goblin, 1), (Target::Player(Two), 1)],
    )
    .unwrap();
    let Target::Creature { id, .. } = goblin else {
        unreachable!()
    };
    g.move_from_battlefield(Two, id, Destination::Hand).unwrap();
    g.resolve_top().unwrap();
    assert_eq!(g.player(Two).life, 19);

    ice.cast_split_spell(One, CastFrom::Hand(0), Right, island, 0, SpellMana::Printed)
        .unwrap();
    let Target::Creature { id, .. } = island else {
        unreachable!()
    };
    ice.move_from_battlefield(Two, id, Destination::Hand)
        .unwrap();
    ice.resolve_top().unwrap();
    assert!(ice.player(One).hand.is_empty());
    assert_eq!(ice.player(One).library.len(), 6);
}

#[test]
fn the_simulator_can_play_either_half_from_the_same_hand_card() {
    let g = game(&["Mountain", "Island"], &["Forest"; 6]);
    let plays = simulation_candidates(&g, One);
    for half in [Left, Right] {
        let candidate = plays.iter().find(|p| {
            matches!(p.action, PriorityPlay::SplitSpell { half: played, .. } if half == played)
        }).unwrap();
        let after = candidate.simulate(&g, One).unwrap();
        assert_eq!(after.player(One).graveyard[0].display_name(), "Fire // Ice");
    }
    assert_eq!(g.player(One).hand[0].display_name(), "Fire // Ice");
}
