use forge_native::{
    catalog::Catalog,
    duel::parse_card,
    game::{
        Card, CastFrom, Destination, Game, Phase, Player,
        Seat::{One, Two},
        Target,
    },
};
use std::sync::OnceLock;
fn card(name: &str) -> Card<'static> {
    static C: OnceLock<Catalog> = OnceLock::new();
    parse_card(
        C.get_or_init(|| Catalog::installed().unwrap())
            .get(name)
            .unwrap(),
    )
    .unwrap()
}
fn fireball(lands: usize) -> Game<'static> {
    let mut p = Player::default();
    for _ in 0..lands {
        p.put_in_play(card("Mountain"));
    }
    p.hand.push(card("Fireball"));
    let mut q = Player::default();
    q.put_in_play(card("Grizzly Bears"));
    q.put_in_play(card("Hill Giant"));
    let mut g = Game::new([p, q]);
    g.phase = Phase::Main1;
    g
}
#[test]
fn fireball_pays_for_extra_targets_and_divides_after_rechecking_legality() {
    let targets = [
        Target::Player(Two),
        Target::Creature {
            controller: Two,
            id: 0,
        },
        Target::Creature {
            controller: Two,
            id: 1,
        },
    ];
    let mut poor = fireball(7);
    assert!(
        poor.cast_evenly_divided_x(One, CastFrom::Hand(0), 5, &targets)
            .is_err()
    );
    assert!(poor.player(One).battlefield.iter().all(|b| !b.tapped));
    let mut g = fireball(8);
    assert!(
        g.cast_evenly_divided_x(One, CastFrom::Hand(0), 5, &[targets[0], targets[0]])
            .is_err()
    );
    g.cast_evenly_divided_x(One, CastFrom::Hand(0), 5, &targets)
        .unwrap();
    assert!(g.player(One).battlefield.iter().all(|b| b.tapped));
    let mut all = g.clone();
    all.resolve_stack().unwrap();
    assert_eq!(all.player(Two).life, 19);
    assert!(
        all.player(Two)
            .battlefield
            .iter()
            .all(|b| b.marked_damage() == 1)
    );
    g.move_from_battlefield(Two, 0, Destination::Hand).unwrap();
    g.resolve_stack().unwrap();
    assert_eq!(g.player(Two).life, 18);
    assert_eq!(g.player(Two).battlefield[0].marked_damage(), 2);
}
#[test]
fn fireball_can_have_zero_targets_or_more_targets_than_damage() {
    let mut g = fireball(2);
    g.cast_evenly_divided_x(One, CastFrom::Hand(0), 1, &[])
        .unwrap();
    g.resolve_stack().unwrap();
    assert_eq!(g.player(One).graveyard[0].name, "Fireball");
    assert_eq!(g.player(Two).life, 20);
    let mut g = fireball(3);
    g.cast_evenly_divided_x(
        One,
        CastFrom::Hand(0),
        1,
        &[Target::Player(One), Target::Player(Two)],
    )
    .unwrap();
    g.resolve_stack().unwrap();
    assert_eq!((g.player(One).life, g.player(Two).life), (20, 20));
    let mut g = fireball(4);
    g.cast_from_x(CastFrom::Hand(0), Target::Player(Two), 3)
        .unwrap();
    g.resolve_stack().unwrap();
    assert_eq!(g.player(Two).life, 17);
}

fn ulamog(victims: usize) -> Game<'static> {
    let mut p = Player::default();
    p.hand.push(card("Ulamog, the Ceaseless Hunger"));
    let mut q = Player::default();
    for _ in 0..victims {
        q.put_in_play(card("Forest"));
    }
    q.hand = vec![card("Counterspell"), card("Stifle")];
    q.library = vec![card("Mountain"); 23];
    let mut g = Game::new([p, q]);
    g.phase = Phase::Main1;
    g.cast_without_paying(One, 0, Target::None).unwrap();
    g
}
#[test]
fn ulamog_cast_trigger_requires_two_distinct_permanents_and_tracks_their_zone_visits() {
    use forge_native::game::depths::PermanentRef;
    assert_eq!(ulamog(1).stack_size(), 1);
    let mut g = ulamog(3);
    let target = |id| PermanentRef {
        controller: Two,
        id,
    };
    assert_eq!(g.stack_size(), 2);
    assert!(
        g.choose_cast_exile_targets(&[target(0), target(0)])
            .is_err()
    );
    g.choose_cast_exile_targets(&[target(1), target(2)])
        .unwrap();
    let mut stifled = g.clone();
    let ability = stifled.stack_targets().next_back().unwrap().1;
    stifled.cast_without_paying(Two, 1, ability).unwrap();
    stifled.resolve_stack().unwrap();
    assert!(stifled.player(Two).exile.is_empty());
    assert_eq!(
        stifled.player(One).battlefield[0].card.name,
        "Ulamog, the Ceaseless Hunger"
    );
    g.move_from_battlefield(Two, 1, Destination::Hand).unwrap();
    g.cast_without_paying(Two, 0, Target::Spell(g.top_spell_id().unwrap()))
        .unwrap();
    g.resolve_stack().unwrap();
    assert_eq!(g.player(Two).exile.len(), 1);
    assert_eq!(g.player(Two).battlefield[0].id, 0);
    assert!(g.player(One).battlefield.is_empty());
}
#[test]
fn ulamog_exiles_up_to_twenty_cards_from_the_defending_library_when_it_attacks() {
    for available in [0, 5, 20, 23] {
        let mut p = Player::default();
        p.put_in_play(card("Ulamog, the Ceaseless Hunger"));
        p.battlefield[0].summoning_sick = false;
        let mut q = Player::default();
        q.library = vec![card("Mountain"); available];
        let mut g = Game::new([p, q]);
        g.phase = Phase::Combat;
        g.declare_attackers(&[0], |_| true).unwrap();
        assert_eq!(g.stack_size(), 1);
        g.move_from_battlefield(One, 0, Destination::Hand).unwrap();
        g.resolve_stack().unwrap();
        assert_eq!(g.player(Two).exile.len(), available.min(20));
        assert_eq!(g.player(Two).library.len(), available.saturating_sub(20));
        assert_eq!(g.outcome, forge_native::game::Outcome::InProgress);
    }
}

#[test]
fn expedition_map_can_find_a_nonbasic_land_but_cannot_find_a_spell() {
    let mut p = Player::default();
    for n in ["Expedition Map", "Mountain", "Mountain"] {
        p.put_in_play(card(n));
    }
    p.library = vec![card("Dark Depths"), card("Fireball")];
    let mut g = Game::new([p, Player::default()]);
    g.activate_basic_land_search(One, 0).unwrap();
    assert!(g.resolve_hand_search(Some(0)).is_err());
    assert_eq!(g.stack_size(), 1);
    g.resolve_hand_search(Some(1)).unwrap();
    assert_eq!(g.player(One).hand[0].name, "Dark Depths");
    assert_eq!(g.player(One).graveyard[0].name, "Expedition Map");
}

#[test]
fn resolving_channel_registers_the_effect_source_and_leaves_manual_payment_choices_open() {
    let mut p = Player::default();
    p.hand = ["Channel", "Expedition Map", "Banefire"].map(card).into();
    for n in ["Forest", "Forest", "Mountain"] {
        p.put_in_play(card(n));
    }
    let mut g = Game::new([p, Player::default()]);
    g.phase = Phase::Main1;
    g.cast_main(0, Target::None).unwrap();
    g.resolve_stack().unwrap();
    assert_eq!(
        g.player(One)
            .command_mana_sources()
            .next()
            .unwrap()
            .effect_source
            .unwrap()
            .0,
        "Channel"
    );
    assert!(g.can_pay_ai_spell(One, CastFrom::Hand(1), Target::Player(Two), 15));
    assert!(!g.can_pay_ai_spell(One, CastFrom::Hand(1), Target::Player(Two), 16));
    g.cast_main(0, Target::None).unwrap();
    g.resolve_top().unwrap();
    assert_eq!(g.player(One).available_mana_estimate(), 15);
    assert!(!g.can_pay_ai_spell(One, CastFrom::Hand(0), Target::Player(Two), 1));
    assert_eq!(g.player(One).life, 20);
}

#[test]
fn copying_fireball_preserves_x_and_the_count_of_targets_and_allows_different_recipients() {
    let mut g = fireball(8);
    g.add_card_to_zone(
        One,
        forge_native::game::card_identity::PlayerZone::Hand,
        card("Twincast"),
    );
    let bear = Target::Creature {
        controller: Two,
        id: 0,
    };
    g.cast_evenly_divided_x(One, CastFrom::Hand(0), 5, &[Target::Player(Two), bear])
        .unwrap();
    let id = g.top_spell_id().unwrap();
    g.cast_without_paying(One, 0, Target::Spell(id)).unwrap();
    assert!(g.resolve_copy_spell_targets(&[bear]).is_err());
    g.resolve_copy_spell_targets(&[Target::Player(One), Target::Player(Two)])
        .unwrap();
    g.resolve_stack().unwrap();
    assert_eq!((g.player(One).life, g.player(Two).life), (18, 16));
}
