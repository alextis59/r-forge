use forge_native::{
    catalog::Catalog,
    duel::parse_card,
    game::{
        Card, Destination, Game, Phase, Player,
        Seat::{One, Two},
        Target,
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
fn player(names: &[&str]) -> Player<'static> {
    let mut p = Player::default();
    for &name in names {
        p.put_in_play(card(name));
    }
    p
}

#[test]
fn helm_checks_all_three_names_on_resolution_and_only_equips_its_new_token() {
    let p = player(&["Helm of Kaldra", "Sword of Kaldra", "Plains", "Plains"]);
    let mut g = Game::new([p, Player::default()]);
    g.phase = Phase::Main1;
    assert!(g.can_activate_tokens(One, 0));
    assert!(!g.discovers_token_activation(One, 0));
    g.activate_tokens(One, 0).unwrap();
    let mut absent = g.clone();
    absent.resolve_stack().unwrap();
    assert!(
        absent
            .player(One)
            .battlefield
            .iter()
            .all(|b| !b.card.is_token)
    );
    g.add_card_to_zone(One, PlayerZone::Battlefield, card("Shield of Kaldra"));
    g.check_state_effects();
    g.resolve_stack().unwrap();
    let first = g.player(One).battlefield.last().unwrap().id;
    assert_eq!(
        g.player(One).battlefield.last().unwrap().power_toughness(),
        Some((9, 9))
    );
    g.activate_tokens(One, 0).unwrap();
    g.resolve_stack().unwrap();
    let p = g.player(One);
    let tokens: Vec<_> = p.battlefield.iter().filter(|b| b.card.is_token).collect();
    assert_eq!(tokens.len(), 1);
    assert_ne!(tokens[0].id, first);
    let k = tokens[0].keywords();
    assert!(k.haste && k.first_strike && k.trample && k.indestructible);
    assert_eq!(tokens[0].power_toughness(), Some((9, 9)));
    assert!(
        p.battlefield
            .iter()
            .filter(|b| b.card.has_type("Equipment"))
            .all(|b| b.equipment_target(One)
                == Some(PermanentRef {
                    controller: One,
                    id: tokens[0].id
                }))
    );
}

#[test]
fn sword_exile_trigger_can_be_countered_and_cannot_follow_a_returned_card() {
    let mut p = player(&["Sword of Kaldra", "Prodigal Pyromancer"]);
    p.battlefield[0].attached_to = Some(1);
    let mut q = player(&["Darksteel Myr", "Island"]);
    q.hand.push(card("Stifle"));
    let mut g = Game::new([p, q]);
    g.phase = Phase::Main1;
    g.activate_damage(
        One,
        1,
        Target::Creature {
            controller: Two,
            id: 0,
        },
    )
    .unwrap();
    g.resolve_top().unwrap();
    let mut countered = g.clone();
    let trigger = countered.abilities_on_stack().next().unwrap();
    countered
        .cast_without_paying(Two, 0, Target::Ability(trigger.id))
        .unwrap();
    countered.resolve_stack().unwrap();
    assert_eq!(countered.player(Two).battlefield[0].marked_damage(), 1);
    g.move_from_battlefield(Two, 0, Destination::Hand).unwrap();
    let i = g.player(Two).hand.len() - 1;
    // Recast using flash before the original Sword trigger resolves.
    g.add_card_to_zone(Two, PlayerZone::Battlefield, card("Vedalken Orrery"));
    g.check_state_effects();
    g.cast_without_paying(Two, i, Target::None).unwrap();
    g.resolve_stack().unwrap();
    assert!(g.player(Two).exile.is_empty());
    let myr = g
        .player(Two)
        .battlefield
        .iter()
        .find(|b| b.card.name == "Darksteel Myr")
        .unwrap();
    assert_ne!(myr.id, 0);
    assert_eq!(myr.marked_damage(), 0);
}

#[test]
fn equipment_grants_end_as_soon_as_the_equipment_leaves() {
    let names = [
        "Accorder's Shield",
        "Chitinous Cloak",
        "Fireshrieker",
        "Gorgon Flail",
        "No-Dachi",
        "Ranger's Longbow",
        "Brawler's Plate",
    ];
    let mut p = player(&["Grizzly Bears"]);
    for n in names {
        p.put_in_play(card(n));
        p.battlefield.last_mut().unwrap().attached_to = Some(0);
    }
    let mut g = Game::new([p, Player::default()]);
    let b = &g.player(One).battlefield[0];
    let k = b.keywords();
    assert!(
        k.vigilance
            && k.menace
            && k.double_strike
            && b.has_deathtouch()
            && k.first_strike
            && k.reach
            && k.trample
    );
    for i in 1..=names.len() {
        g.move_from_battlefield(One, i as u64, Destination::Graveyard)
            .unwrap();
    }
    let b = &g.player(One).battlefield[0];
    assert_eq!(b.power_toughness(), Some((2, 2)));
    assert_eq!(b.keywords(), card("Grizzly Bears").keywords);
    assert!(!b.has_deathtouch());
}

#[test]
fn each_named_equipment_can_choose_a_different_doubled_token() {
    let p = player(&[
        "Helm of Kaldra",
        "Sword of Kaldra",
        "Shield of Kaldra",
        "Doubling Season",
        "Mirror Gallery",
        "Plains",
    ]);
    let mut g = Game::new([p, Player::default()]);
    g.phase = Phase::Main1;
    g.activate_tokens(One, 0).unwrap();
    let mut history = g.checkpoint_history();
    let before = history.capture(&g).unwrap();
    for bad in [
        &[(0, 1), (1, 0), (2, 2)][..],
        &[(0, 1), (1, 0)],
        &[(0, 1), (1, 0), (2, 0), (0, 1)],
    ] {
        assert!(g.resolve_token_attachments(bad).is_err());
        assert_eq!(g.stack_size(), 1);
        assert!(g.player(One).battlefield.iter().all(|b| !b.card.is_token));
    }
    g.resolve_token_attachments(&[(2, 0), (0, 1), (1, 0)])
        .unwrap();
    let tokens: Vec<_> = g
        .player(One)
        .battlefield
        .iter()
        .filter(|b| b.card.is_token)
        .collect();
    assert_eq!(tokens.len(), 2);
    assert_eq!(tokens[0].power_toughness(), Some((9, 9)));
    assert!(tokens[0].has_indestructible() && !tokens[0].has_haste());
    assert_eq!(tokens[1].power_toughness(), Some((4, 4)));
    assert!(tokens[1].has_haste() && !tokens[1].has_indestructible());
    assert!(history.restore(&mut g, &before));
    assert_eq!(g.stack_size(), 1);
    assert!(g.player(One).battlefield.iter().all(|b| !b.card.is_token));
}
