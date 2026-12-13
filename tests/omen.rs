use forge_native::{
    catalog::Catalog,
    duel::parse_card,
    game::{
        Card, CastFrom, Destination, Game, Phase, Player,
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
fn player(lands: usize, hand: &[&str]) -> Player<'static> {
    let mut p = Player::default();
    for _ in 0..lands {
        p.put_in_play(card("Island"));
    }
    p.hand = hand.iter().map(|name| card(name)).collect();
    p.library = vec![card("Forest"); 10];
    p
}

#[test]
fn casting_the_omen_uses_the_instants_characteristics_and_shuffles_the_creature_into_its_owners_library()
 {
    let mut p = player(4, &["Marang River Regent"]);
    p.hand[0].owner = Some(Two);
    let mut g = Game::with_starting_player([p, player(2, &[])], Two);
    g.phase = Phase::Combat;
    let id = g.player(One).hand[0].game_id;
    assert!(
        g.cast_with_priority(One, CastFrom::Hand(0), Target::None, 0)
            .is_err()
    );
    assert!(
        g.cast_omen(
            One,
            CastFrom::Hand(0),
            Target::Player(Two),
            0,
            SpellMana::Printed
        )
        .is_err()
    );
    assert_eq!(g.player(One).hand[0].name, "Marang River Regent");
    assert_eq!(g.player(One).hand[0].game_id, id);
    g.cast_omen(One, CastFrom::Hand(0), Target::None, 0, SpellMana::Printed)
        .unwrap();
    let on_stack = g.spell_on_stack(g.top_spell_id().unwrap()).unwrap().0;
    assert_eq!(
        (
            on_stack.name,
            on_stack.printed_mana_value(),
            on_stack.is_omen_spell()
        ),
        ("Coil and Catch", 4, true)
    );
    assert!(on_stack.has_type("Instant") && !on_stack.has_type("Creature"));
    assert_eq!(on_stack.game_id, id);
    g.resolve_stack().unwrap();
    assert_eq!(
        (
            g.player(One).hand.len(),
            g.player(One).graveyard.len(),
            g.player(One).library.len()
        ),
        (2, 1, 7)
    );
    let physical = g
        .player(Two)
        .library
        .iter()
        .find(|c| c.game_id == id)
        .unwrap();
    assert_eq!(physical.name, "Marang River Regent");
    assert!(physical.omen_spell().is_some() && !physical.is_omen_spell());
    assert_eq!(g.player(Two).library.len(), 11);
}

#[test]
fn countering_or_returning_an_omen_from_the_stack_restores_the_front_without_shuffling() {
    for (response, destination) in [
        ("Counterspell", Destination::Graveyard),
        ("Remand", Destination::Hand),
    ] {
        let mut g = Game::new([player(4, &["Marang River Regent"]), player(2, &[response])]);
        g.phase = Phase::Main1;
        let library = g
            .player(One)
            .library
            .iter()
            .map(|c| c.game_id)
            .collect::<Vec<_>>();
        let source = g.player(One).hand[0].game_id;
        g.cast_omen(One, CastFrom::Hand(0), Target::None, 0, SpellMana::Printed)
            .unwrap();
        let id = g.top_spell_id().unwrap();
        g.cast_with_priority(Two, CastFrom::Hand(0), Target::Spell(id), 0)
            .unwrap();
        g.resolve_stack().unwrap();
        assert_eq!(
            library,
            g.player(One)
                .library
                .iter()
                .map(|c| c.game_id)
                .collect::<Vec<_>>()
        );
        let target = if destination == Destination::Hand {
            &g.player(One).hand
        } else {
            &g.player(One).graveyard
        };
        assert_eq!(target.len(), 1);
        assert_eq!(
            (target[0].game_id, target[0].name),
            (source, "Marang River Regent")
        );
    }
}

#[test]
fn the_regent_locks_distinct_other_nonlands_rechecks_each_visit_and_allows_its_controller_to_decline()
 {
    let mut p = player(6, &["Marang River Regent"]);
    p.put_in_play(card("Sol Ring"));
    let mut q = player(1, &[]);
    for n in ["Grizzly Bears", "Llanowar Elves", "Slippery Bogle"] {
        q.put_in_play(card(n));
    }
    let mut g = Game::new([p, q]);
    g.phase = Phase::Main1;
    g.cast_from(CastFrom::Hand(0), Target::None).unwrap();
    g.resolve_top().unwrap();
    let r = |controller, i: usize| PermanentRef {
        controller,
        id: g.player(controller).battlefield[i].id,
    };
    let (land, ring, regent, bear, elf, hexproof) = (
        r(One, 0),
        r(One, 6),
        r(One, 7),
        r(Two, 1),
        r(Two, 2),
        r(Two, 3),
    );
    for targets in [
        &[regent][..],
        &[land],
        &[hexproof],
        &[bear, bear],
        &[ring, bear, elf],
    ] {
        assert!(g.choose_triggered_return_targets(targets).is_err());
    }
    assert!(g.choose_triggered_exile_targets(&[bear]).is_err());
    let mut declined = g.clone();
    declined.choose_triggered_return_targets(&[]).unwrap();
    declined.resolve_stack().unwrap();
    assert!(declined.player(Two).hand.is_empty());

    g.choose_triggered_return_targets(&[bear, ring]).unwrap();
    g.move_from_battlefield(Two, bear.id, Destination::Hand)
        .unwrap();
    g.put_from_hand_onto_battlefield(Two, 0).unwrap();
    g.move_from_battlefield(One, regent.id, Destination::Exile)
        .unwrap();
    g.resolve_stack().unwrap();
    assert!(g.player(Two).hand.is_empty());
    assert_eq!(g.player(One).hand[0].name, "Sol Ring");
}

#[test]
fn the_omen_obeys_zone_permissions_and_a_copied_regent_keeps_its_entry_trigger() {
    let mut p = player(6, &["Yawgmoth's Will"]);
    p.put_in_play(card("Swamp"));
    let mut g = Game::new([p, player(0, &[])]);
    g.phase = Phase::Main1;
    g.add_card_to_zone(One, PlayerZone::Graveyard, card("Marang River Regent"));
    let grave = g.player(One).graveyard[0].graveyard_id.unwrap();
    assert!(
        g.cast_omen(
            One,
            CastFrom::Graveyard(grave),
            Target::None,
            0,
            SpellMana::Printed
        )
        .is_err()
    );
    assert_eq!(g.player(One).graveyard[0].name, "Marang River Regent");
    g.cast_from(CastFrom::Hand(0), Target::None).unwrap();
    g.resolve_stack().unwrap();
    g.cast_omen(
        One,
        CastFrom::Graveyard(grave),
        Target::None,
        0,
        SpellMana::Printed,
    )
    .unwrap();
    g.resolve_stack().unwrap();
    assert!(
        g.player(One)
            .library
            .iter()
            .any(|c| c.name == "Marang River Regent")
    );

    let mut p = player(5, &["Devastating Onslaught"]);
    p.put_in_play(card("Mountain"));
    p.put_in_play(card("Marang River Regent"));
    let mut q = player(0, &[]);
    for _ in 0..3 {
        q.put_in_play(card("Grizzly Bears"));
    }
    let mut g = Game::new([p, q]);
    g.phase = Phase::Main1;
    let regent = g.player(One).battlefield.last().unwrap().id;
    g.cast_from_x(
        CastFrom::Hand(0),
        Target::Creature {
            controller: One,
            id: regent,
        },
        2,
    )
    .unwrap();
    g.resolve_top().unwrap();
    assert_eq!(
        g.player(One)
            .battlefield
            .iter()
            .filter(|b| b.card.is_token && b.card.name == "Marang River Regent")
            .count(),
        2
    );
    assert_eq!(g.stack_size(), 2);
    g.resolve_stack().unwrap();
    assert!(g.player(Two).hand.len() >= 2);
}

#[test]
fn granting_flying_in_response_causes_charring_bite_to_lose_its_target() {
    let mut p = player(0, &["Twinmaw Stormbrood"]);
    p.put_in_play(card("Mountain"));
    p.put_in_play(card("Island"));
    let mut q = player(1, &[]);
    q.put_in_play(card("Grizzly Bears"));
    let mut g = Game::new([p, q]);
    g.phase = Phase::Main1;
    let id = g.player(Two).battlefield[1].id;
    let target = Target::Creature {
        controller: Two,
        id,
    };
    g.cast_omen(One, CastFrom::Hand(0), target, 0, SpellMana::Printed)
        .unwrap();
    g.add_card_to_zone(Two, PlayerZone::Graveyard, card("Wonder"));
    assert!(g.player(Two).battlefield[1].keywords().flying);
    g.resolve_stack().unwrap();
    assert_eq!(g.player(Two).battlefield[1].marked_damage(), 0);
    assert_eq!(g.player(One).library.len(), 10);
    assert_eq!(g.player(One).graveyard[0].name, "Twinmaw Stormbrood");
}

#[test]
fn the_adventure_caster_can_cast_an_opponents_card_from_its_owners_exile() {
    let mut p = player(0, &["Foulmire Knight"]);
    p.hand[0].owner = Some(Two);
    for _ in 0..4 {
        p.put_in_play(card("Swamp"));
    }
    let mut g = Game::with_starting_player([p, player(0, &[])], Two);
    g.phase = Phase::Combat;
    let physical = g.player(One).hand[0].game_id;
    assert_eq!(
        g.actionable_hand(One, std::time::Duration::from_secs(2)),
        vec![0]
    );
    g.cast_adventure(One, CastFrom::Hand(0), Target::None, 0, SpellMana::Printed)
        .unwrap();
    let top = g.spell_on_stack(g.top_spell_id().unwrap()).unwrap().0;
    assert_eq!(
        (top.name, top.printed_mana_value(), top.game_id),
        ("Profane Insight", 3, physical)
    );
    g.resolve_stack().unwrap();
    assert_eq!((g.player(One).life, g.player(One).hand.len()), (19, 1));
    let exiled = &g.player(Two).exile[0];
    let visit = exiled.exile_id.unwrap();
    assert_eq!((exiled.name, exiled.game_id), ("Foulmire Knight", physical));
    assert_eq!(g.adventure_caster(Two, visit), Some(One));
    let source = CastFrom::GrantedExile {
        owner: Two,
        id: visit,
    };
    assert_eq!(g.granted_exile_sources(One).collect::<Vec<_>>(), [source]);
    assert!(g.granted_exile_sources(Two).next().is_none());
    assert!(g.cast_with_priority(One, source, Target::None, 0).is_err());
    g.active = One;
    g.phase = Phase::Main1;
    g.cast_from(source, Target::None).unwrap();
    g.resolve_stack().unwrap();
    assert_eq!(g.adventure_caster(Two, visit), None);
    assert!(
        g.player(One)
            .battlefield
            .iter()
            .any(|b| b.card.game_id == physical && b.card.owner == Some(Two))
    );
}
