use forge_native::{
    catalog::Catalog,
    duel::parse_card,
    game::{
        Card, CastFrom, Game, Phase, Player,
        Seat::{One, Two},
        Target,
        card_identity::PlayerZone,
        graveyard_spell_copies::{Cast, Face},
        rooms::Door,
    },
};
use std::sync::OnceLock;

fn card(name: &str) -> Card<'static> {
    static DATA: OnceLock<Catalog> = OnceLock::new();
    parse_card(
        DATA.get_or_init(|| Catalog::installed().unwrap())
            .get(name)
            .unwrap(),
    )
    .unwrap()
}
fn entry(yard: &[&str], friendly: &[&str], opposing: &[&str]) -> Game<'static> {
    let (mut p, mut q) = (Player::default(), Player::default());
    for name in ["Island", "Island", "Swamp", "Swamp", "Swamp", "Swamp"]
        .into_iter()
        .chain(friendly.iter().copied())
    {
        p.put_in_play(card(name));
    }
    for &name in opposing {
        q.put_in_play(card(name));
    }
    p.library = vec![card("Plains"); 12];
    p.graveyard = yard.iter().map(|n| card(n)).collect();
    p.hand.push(card("Uldaros Theorix"));
    let mut game = Game::new([p, q]);
    game.phase = Phase::Main1;
    game.cast_from(CastFrom::Hand(0), Target::None).unwrap();
    game.resolve_top().unwrap();
    game
}
fn id(g: &Game, name: &str) -> u64 {
    g.player(One)
        .graveyard
        .iter()
        .find(|c| c.name == name)
        .unwrap()
        .graveyard_id
        .unwrap()
}

#[test]
fn targets_have_distinct_types_and_visits_and_declining_still_exiles_the_originals() {
    let mut g = entry(&["Memnite", "Ornithopter", "Mountain", "Shock"], &[], &[]);
    let memnite = id(&g, "Memnite");
    let thopter = id(&g, "Ornithopter");
    let shock = id(&g, "Shock");
    let land = id(&g, "Mountain");
    let picks = [
        ("Artifact", memnite),
        ("Creature", thopter),
        ("Instant", shock),
    ];
    g.choose_graveyard_spell_copy_targets(&picks).unwrap();
    for bad in [
        &[("Creature", memnite), ("Artifact", memnite)][..],
        &[("Artifact", memnite), ("Artifact", thopter)],
        &[("Creature", land)],
        &[("Sorcery", shock)],
        &[("Instant", u64::MAX)],
    ] {
        assert!(g.choose_graveyard_spell_copy_targets(bad).is_err());
    }
    let mut returned = g.clone();
    returned
        .move_from_graveyard(One, 0, forge_native::game::Destination::Hand)
        .unwrap();
    returned.add_card_to_zone(One, PlayerZone::Graveyard, card("Memnite"));
    assert!(
        returned
            .resolve_graveyard_spell_copies(&[Cast::new(memnite, Target::None)])
            .is_err()
    );
    returned.resolve_graveyard_spell_copies(&[]).unwrap();
    assert_eq!(returned.player(One).exile.len(), 2);
    assert!(
        returned
            .player(One)
            .graveyard
            .iter()
            .any(|c| c.name == "Memnite")
    );
    g.resolve_graveyard_spell_copies(&[]).unwrap();
    assert_eq!(g.player(One).exile.len(), 3);
    assert!(g.player(One).exile.iter().all(|c| !c.is_token));
    assert_eq!(g.stack_size(), 0);
}

#[test]
fn casting_a_copy_of_a_champion_exiles_the_chosen_goblin_as_an_additional_cost() {
    let champion = "Champion of the Weird";
    let mut game = entry(&[champion], &["Raging Goblin", "Goblin Guide"], &[]);
    let visit = id(&game, champion);
    game.choose_graveyard_spell_copy_targets(&[("Creature", visit)])
        .unwrap();
    let goblin = game
        .player(One)
        .battlefield
        .iter()
        .find(|b| b.card.name == "Goblin Guide")
        .unwrap()
        .card
        .game_id;
    let mut cast = Cast::new(visit, Target::None);
    cast.behold = game.player(One).graveyard[0].game_id;
    assert!(game.resolve_graveyard_spell_copies(&[cast]).is_err());
    assert_eq!(game.stack_size(), 1);
    assert!(game.player(One).exile.is_empty());
    cast.behold = goblin;
    game.resolve_graveyard_spell_copies(&[cast]).unwrap();
    game.resolve_top().unwrap();
    let token = game
        .player(One)
        .battlefield
        .iter()
        .find(|b| b.card.name == champion && b.card.is_token)
        .unwrap()
        .id;
    assert!(game.player(One).exile.iter().any(|c| c.game_id == goblin));
    game.move_from_battlefield(One, token, forge_native::game::Destination::Graveyard)
        .unwrap();
    game.resolve_top().unwrap();
    assert!(game.player(One).hand.iter().any(|c| c.game_id == goblin));
    assert_eq!(game.player(One).exile[0].name, champion);
}

#[test]
fn over_budget_or_duplicate_casts_restore_the_trigger_and_can_be_retried_in_a_different_order() {
    let mut g = entry(&["Craw Wurm", "Shock"], &[], &[]);
    let wurm = id(&g, "Craw Wurm");
    let shock = id(&g, "Shock");
    g.choose_graveyard_spell_copy_targets(&[("Creature", wurm), ("Instant", shock)])
        .unwrap();
    let burn = Cast::new(shock, Target::Player(Two));
    let beast = Cast::new(wurm, Target::None);
    for invalid in [
        &[beast, burn][..],
        &[burn, beast],
        &[burn, burn],
        &[Cast::new(shock, Target::None)],
    ] {
        assert!(g.resolve_graveyard_spell_copies(invalid).is_err());
        assert_eq!(g.stack_size(), 1);
        assert!(g.player(One).exile.is_empty());
        assert_eq!(g.player(One).graveyard.len(), 2);
    }
    g.resolve_graveyard_spell_copies(&[burn]).unwrap();
    let printed = g
        .player(One)
        .exile
        .iter()
        .find(|c| c.name == "Shock")
        .unwrap()
        .game_id;
    let copy = g.stack_cards().next().unwrap();
    assert!(copy.is_token && copy.game_id != printed);
    g.resolve_stack().unwrap();
    assert_eq!(g.player(Two).life, 18);
    assert_eq!(g.player(One).exile.len(), 2);
    assert!(g.player(One).graveyard.is_empty());
}

#[test]
fn multiple_casts_finish_before_cast_triggers_are_put_on_the_stack_in_turn_order() {
    let mut g = entry(
        &["Shock", "Lava Spike"],
        &["Young Pyromancer"],
        &["Void Mirror"],
    );
    let shock = id(&g, "Shock");
    let spike = id(&g, "Lava Spike");
    g.choose_graveyard_spell_copy_targets(&[("Instant", shock), ("Sorcery", spike)])
        .unwrap();
    let target = Target::Player(Two);
    g.resolve_graveyard_spell_copies(&[Cast::new(spike, target), Cast::new(shock, target)])
        .unwrap();
    assert_eq!(g.stack_size(), 6);
    let order = g
        .stack_targets()
        .map(|(seat, target)| (seat, matches!(target, Target::Spell(_))))
        .collect::<Vec<_>>();
    assert_eq!(
        order,
        [
            (One, true),
            (One, true),
            (One, false),
            (One, false),
            (Two, false),
            (Two, false)
        ]
    );
    g.resolve_stack().unwrap();
    assert_eq!(g.player(Two).life, 20);
    assert_eq!(
        g.player(One)
            .battlefield
            .iter()
            .filter(|b| b.card.is_token && b.card.has_type("Elemental"))
            .count(),
        2
    );
}

#[test]
fn the_selected_room_door_and_omen_each_contribute_only_their_own_mana_value() {
    let mut g = entry(&["Bottomless Pool", "Marang River Regent"], &[], &[]);
    let room = g.player(One).graveyard[0].graveyard_id.unwrap();
    let dragon = id(&g, "Marang River Regent");
    g.choose_graveyard_spell_copy_targets(&[("Enchantment", room), ("Creature", dragon)])
        .unwrap();
    let mut spell = Cast::new(dragon, Target::None);
    spell.face = Face::Omen;
    let mut door = Cast::new(room, Target::None);
    door.face = Face::Door(Door::Right);
    assert!(g.resolve_graveyard_spell_copies(&[spell, door]).is_err());
    door.face = Face::Door(Door::Left);
    g.resolve_graveyard_spell_copies(&[spell, door]).unwrap();
    assert!(g.stack_cards().all(|c| c.is_token));
    assert!(g.stack_cards().any(|c| c.is_omen_spell()));
    assert_eq!(g.player(One).exile.len(), 2);
    g.resolve_stack().unwrap();
    assert_eq!(g.player(One).exile.len(), 2);
    assert!(
        !g.player(One)
            .library
            .iter()
            .any(|c| c.is_token || c.name == "Marang River Regent")
    );
}

#[test]
fn the_adventure_half_of_a_castable_copy_resolves_without_granting_a_creature_cast() {
    let mut g = entry(&["Merfolk Secretkeeper"], &[], &[]);
    let visit = id(&g, "Merfolk Secretkeeper");
    g.choose_graveyard_spell_copy_targets(&[("Creature", visit)])
        .unwrap();
    let mut spell = Cast::new(visit, Target::Player(One));
    spell.face = Face::Adventure;
    g.resolve_graveyard_spell_copies(&[spell]).unwrap();
    assert!(
        g.stack_cards()
            .any(|card| card.is_token && card.is_adventure_spell())
    );
    g.resolve_stack().unwrap();
    assert_eq!(g.player(One).graveyard.len(), 4);
    assert_eq!(g.player(One).exile.len(), 1);
    let exiled = &g.player(One).exile[0];
    assert_eq!(exiled.name, "Merfolk Secretkeeper");
    assert_eq!(g.adventure_caster(One, exiled.exile_id.unwrap()), None);
    assert!(g.granted_exile_sources(One).next().is_none());
}
