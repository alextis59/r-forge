use forge_native::{
    catalog::Catalog,
    duel::parse_card,
    game::{
        Card, CastFrom, Destination, Game, Phase, Player, Seat,
        Seat::{One, Two},
        SpellMana, Target,
        card_identity::PlayerZone,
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
fn host() -> PermanentRef {
    PermanentRef {
        controller: One,
        id: 0,
    }
}
fn game(creature: &str, spells: &[&str]) -> Game<'static> {
    let (mut p, mut q) = (Player::default(), Player::default());
    p.put_in_play(card(creature));
    for name in ["Forest", "Island", "Swamp", "Plains"] {
        for _ in 0..5 {
            p.put_in_play(card(name));
        }
    }
    p.hand = spells.iter().map(|name| card(name)).collect();
    p.library = vec![card("Island"); 12];
    q.library = p.library.clone();
    let mut g = Game::new([p, q]);
    g.phase = Phase::Main1;
    g
}
fn cast(g: &mut Game, seat: Seat, target: PermanentRef) -> Result<(), &'static str> {
    g.cast_from_with_mana(
        seat,
        CastFrom::Hand(0),
        target.target(),
        0,
        SpellMana::Mutate,
    )
}
fn merge(g: &mut Game, top: bool) {
    cast(g, One, host()).unwrap();
    g.resolve_mutate(top).unwrap();
    g.resolve_stack().unwrap();
}

#[test]
fn illegal_targets_leave_the_mana_and_card_available_for_a_normal_cast() {
    for name in [
        "Universal Automaton",
        "Flying Men",
        "Deadly Insect",
        "Forest",
    ] {
        let mut g = game(name, &["Gemrazer"]);
        assert!(cast(&mut g, One, host()).is_err(), "{name}");
        assert!(g.player(One).battlefield.iter().all(|b| !b.tapped));
        g.cast_from(CastFrom::Hand(0), Target::None).unwrap();
        g.resolve_stack().unwrap();
        assert_eq!(
            g.player(One).battlefield.last().unwrap().mutation_count(),
            0
        );
    }
    let mut g = game("Grizzly Bears", &["Gemrazer"]);
    g.add_card_to_zone(Two, PlayerZone::Battlefield, card("Grizzly Bears"));
    assert!(
        cast(
            &mut g,
            One,
            PermanentRef {
                controller: Two,
                id: 0
            }
        )
        .is_err()
    );
}

#[test]
fn losing_a_target_and_reentering_with_the_same_card_id_does_not_merge() {
    let mut g = game("Grizzly Bears", &["Gemrazer"]);
    cast(&mut g, One, host()).unwrap();
    g.move_from_battlefield(One, host().id, Destination::Hand)
        .unwrap();
    let old = g.player(One).hand[0].game_id;
    g.put_from_hand_onto_battlefield(One, 0).unwrap();
    let returned = g.player(One).battlefield.last().unwrap();
    assert_eq!(returned.card.game_id, old);
    assert_ne!(returned.id, host().id);
    g.resolve_stack().unwrap();
    let gem = g.player(One).battlefield.last().unwrap();
    assert_eq!(gem.card.name, "Gemrazer");
    assert_eq!(gem.mutation_count(), 0);
    assert!(g.merged_zone(One).next().is_none());
}

#[test]
fn extra_combat_damage_triggers_are_copiable_and_multiple_mutations_keep_the_host() {
    let mut g = game(
        "Grizzly Bears",
        &["Sea-Dasher Octopus", "Sea-Dasher Octopus", "Clone"],
    );
    let id = g.player(One).battlefield[0].card.game_id;
    merge(&mut g, true);
    merge(&mut g, false);
    let b = &g.player(One).battlefield[0];
    assert_eq!(b.card.game_id, id);
    assert_eq!(b.card.name, "Sea-Dasher Octopus");
    assert_eq!(b.mutation_count(), 2);
    assert_eq!(g.merged_zone(One).count(), 2);
    g.add_card_to_zone(One, PlayerZone::Battlefield, card("Fervor"));
    g.cast_from(CastFrom::Hand(0), Target::None).unwrap();
    g.resolve_stack().unwrap();
    let clone_index = g.player(One).battlefield.len() - 1;
    let copy = &g.player(One).battlefield[clone_index];
    assert_eq!(copy.card.name, "Sea-Dasher Octopus");
    assert_eq!(copy.mutation_count(), 0);
    g.phase = Phase::Combat;
    g.combat(&[(0, None), (clone_index, None)]).unwrap();
    g.resolve_stack().unwrap();
    assert_eq!(g.player(One).hand.len(), 4);
}

#[test]
fn blink_and_undying_return_each_component_as_a_separate_creature() {
    let mut g = game("Young Wolf", &["Gemrazer", "Restoration Angel"]);
    merge(&mut g, true);
    let mut blink = g.clone();
    blink.cast_from(CastFrom::Hand(0), Target::None).unwrap();
    blink.resolve_top().unwrap();
    blink.choose_blink_target(host()).unwrap();
    blink.resolve_blink(true).unwrap();
    for name in ["Young Wolf", "Gemrazer", "Restoration Angel"] {
        assert!(
            blink
                .player(One)
                .battlefield
                .iter()
                .any(|b| b.card.name == name && b.merged_cards().is_empty())
        );
    }
    assert!(blink.player(One).exile.is_empty());
    g.move_from_battlefield(One, 0, Destination::Graveyard)
        .unwrap();
    assert_eq!(g.stack_size(), 1);
    g.resolve_stack().unwrap();
    for name in ["Young Wolf", "Gemrazer"] {
        assert!(
            g.player(One)
                .battlefield
                .iter()
                .any(|b| b.card.name == name && b.plus_one_counters == 1),
            "{name}"
        );
    }
    assert!(g.player(One).graveyard.is_empty());
}

#[test]
fn repeated_mutations_stack_each_trigger_and_keep_the_existing_permanents_counters() {
    let mut g = game(
        "Grizzly Bears",
        &["Glowstone Recluse", "Insatiable Hemophage", "Vulpikeet"],
    );
    merge(&mut g, false);
    assert_eq!(g.player(One).battlefield[0].plus_one_counters, 2);
    merge(&mut g, false);
    assert_eq!((g.player(One).life, g.player(Two).life), (22, 18));
    cast(&mut g, One, host()).unwrap();
    g.resolve_mutate(true).unwrap();
    assert_eq!(g.stack_size(), 3);
    g.move_from_battlefield(One, 0, Destination::Graveyard)
        .unwrap();
    g.resolve_stack().unwrap();
    assert_eq!((g.player(One).life, g.player(Two).life), (25, 15));
    assert_eq!(g.player(One).graveyard.len(), 4);
}

#[test]
fn mutation_tokens_come_from_the_controller_and_the_search_puts_a_basic_land_in_tapped() {
    let mut g = game("Grizzly Bears", &["Cubwarden", "Migratory Greathorn"]);
    merge(&mut g, false);
    let cats = |g: &Game| {
        g.player(One)
            .battlefield
            .iter()
            .filter(|b| b.card.is_token && b.card.has_type("Cat"))
            .count()
    };
    assert_eq!(cats(&g), 2);
    merge(&mut g, true);
    assert_eq!(cats(&g), 4);
    assert_eq!(g.player(One).library.len(), 11);
    assert!(
        g.player(One)
            .battlefield
            .iter()
            .any(|b| b.card.name == "Island" && b.tapped)
    );
}
