use forge_native::{
    catalog::Catalog,
    duel::parse_card,
    game::{
        Card, Game, Phase, Player,
        Seat::{One, Two},
        Target,
        card_identity::PlayerZone,
        cauldron::GraveyardCard,
        depths::PermanentRef,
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
fn targeted_mana_uses_priority_before_payment_and_colors_are_chosen_on_resolution() {
    let mut p = Player::default();
    p.put_in_play(card("Deathrite Shaman"));
    p.battlefield[0].summoning_sick = false;
    p.hand.push(card("Dark Ritual"));
    let mut g = Game::new([p, Player::default()]);
    g.phase = Phase::Main1;
    g.add_card_to_zone(Two, PlayerZone::Graveyard, card("Island"));
    let play = g.graveyard_exile_plays(One)[0].1;
    assert!(g.cast_main(0, Target::None).is_err());
    let mut invalid = play;
    invalid.ability = 1;
    assert!(g.activate_graveyard_exile(One, invalid).is_err());
    assert!(!g.player(One).battlefield[0].tapped);
    g.activate_graveyard_exile(One, play).unwrap();
    assert!(g.player(One).mana_pool.is_empty());
    assert!(g.graveyard_exile_plays(One).is_empty());
    assert!(g.resolve_graveyard_mana(Color::Colorless).is_err());
    assert_eq!(g.stack_size(), 1);
    let mut auto = g.clone();
    auto.resolve_top().unwrap();
    auto.cast_main(0, Target::None).unwrap();
    auto.resolve_stack().unwrap();
    assert_eq!(auto.player(One).mana_pool, vec![1 << Color::Black as u8; 3]);
    g.resolve_graveyard_mana(Color::Blue).unwrap();
    assert!(g.cast_main(0, Target::None).is_err());
    assert_eq!(g.player(Two).exile[0].name, "Island");
}

#[test]
fn a_granted_exile_ability_survives_the_cauldron_leaving_while_it_is_on_the_stack() {
    let mut p = Player::default();
    for n in ["Agatha's Soul Cauldron", "Grizzly Bears", "Swamp"] {
        p.put_in_play(card(n));
    }
    p.battlefield[1].summoning_sick = false;
    let mut g = Game::new([p, Player::default()]);
    g.phase = Phase::Main1;
    g.add_card_to_zone(Two, PlayerZone::Graveyard, card("Deathrite Shaman"));
    g.add_card_to_zone(Two, PlayerZone::Graveyard, card("Lightning Bolt"));
    let target = GraveyardCard {
        owner: Two,
        id: g.player(Two).graveyard[0].graveyard_id.unwrap(),
    };
    let cauldron = PermanentRef {
        controller: One,
        id: g.player(One).battlefield[0].id,
    };
    let bear = g.player(One).battlefield[1].id;
    g.activate_cauldron_exile(cauldron, target).unwrap();
    g.resolve_cauldron_exile(Some(bear)).unwrap();
    g.resolve_stack().unwrap();
    let plays = g.graveyard_exile_plays(One);
    assert_eq!(plays.len(), 1);
    assert_eq!(plays[0].1.source, bear);
    g.activate_graveyard_exile(One, plays[0].1).unwrap();
    g.move_from_battlefield(One, cauldron.id, forge_native::game::Destination::Hand)
        .unwrap();
    g.resolve_stack().unwrap();
    assert_eq!(g.player(Two).life, 18);
    assert_eq!(g.player(Two).exile.len(), 2);
    assert!(
        g.player(One).battlefield[0]
            .card
            .graveyard_exilers
            .is_empty()
    );
}

#[test]
fn the_heuristic_can_exile_the_reanimation_target_before_the_spell_resolves() {
    let mut p = Player::default();
    p.put_in_play(card("Swamp"));
    p.hand.push(card("Reanimate"));
    let mut other = Player::default();
    other.put_in_play(card("Deathrite Shaman"));
    other.battlefield[0].summoning_sick = false;
    other.put_in_play(card("Forest"));
    let mut g = Game::new([p, other]);
    g.phase = Phase::Main1;
    g.add_card_to_zone(One, PlayerZone::Graveyard, card("Serra Angel"));
    let id = g.player(One).graveyard[0].graveyard_id.unwrap();
    g.cast_main(
        0,
        Target::Graveyard {
            owner: One,
            first: id,
            second: None,
        },
    )
    .unwrap();
    g.resolve_with_responses().unwrap();
    assert_eq!(g.player(One).exile[0].name, "Serra Angel");
    assert_eq!(g.player(One).life, 20);
    assert_eq!(g.player(Two).life, 22);
}

#[test]
fn the_same_rootwalla_grants_fresh_activations_when_the_cauldron_exiles_it() {
    let mut p = Player::default();
    for n in [
        "Necrotic Ooze",
        "Agatha's Soul Cauldron",
        "Forest",
        "Forest",
        "Forest",
        "Forest",
    ] {
        p.put_in_play(card(n));
    }
    let mut g = Game::new([p, Player::default()]);
    g.phase = Phase::Main1;
    g.add_card_to_zone(Two, PlayerZone::Graveyard, card("Basking Rootwalla"));
    g.check_state_effects();
    let ooze = PermanentRef {
        controller: One,
        id: g.player(One).battlefield[0].id,
    };
    let cauldron = PermanentRef {
        controller: One,
        id: g.player(One).battlefield[1].id,
    };
    let grave = GraveyardCard {
        owner: Two,
        id: g.player(Two).graveyard[0].graveyard_id.unwrap(),
    };
    g.choose_graveyard_definition(ooze, Some(grave)).unwrap();
    g.activate_self_pump(One, ooze.id).unwrap();
    g.resolve_stack().unwrap();
    assert!(!g.can_pay_self_pump(One, ooze.id));
    g.activate_cauldron_exile(cauldron, grave).unwrap();
    g.resolve_cauldron_exile(Some(ooze.id)).unwrap();
    g.resolve_stack().unwrap();
    assert!(g.choose_graveyard_definition(ooze, Some(grave)).is_err());
    let exile = g.player(Two).exile[0].exile_id.unwrap();
    g.choose_activated_definition(ooze, Some((Two, exile)))
        .unwrap();
    assert_eq!(g.player(One).battlefield[0].self_pump_activations(), 0);
    g.activate_self_pump(One, ooze.id).unwrap();
    g.resolve_stack().unwrap();
    assert_eq!(g.player(One).battlefield[0].power_toughness(), Some((9, 8)));
    assert_eq!(g.player(One).battlefield[0].self_pump_activations(), 1);
}

#[test]
fn an_ooze_uses_each_affordable_grant_without_explicit_donor_selection() {
    let mut p = Player::default();
    p.put_in_play(card("Necrotic Ooze"));
    for _ in 0..6 {
        p.put_in_play(card("Forest"));
    }
    let mut g = Game::new([p, Player::default()]);
    g.phase = Phase::Main1;
    g.add_card_to_zone(One, PlayerZone::Graveyard, card("Blazing Rootwalla"));
    g.add_card_to_zone(One, PlayerZone::Graveyard, card("Basking Rootwalla"));
    g.add_card_to_zone(Two, PlayerZone::Graveyard, card("Basking Rootwalla"));
    g.check_state_effects();
    let ooze = g.player(One).battlefield[0].id;
    g.activate_self_pump(One, ooze).unwrap();
    g.activate_self_pump(One, ooze).unwrap();
    assert!(g.activate_self_pump(One, ooze).is_err());
    g.resolve_stack().unwrap();
    assert_eq!(g.player(One).battlefield[0].power_toughness(), Some((8, 7)));
}

#[test]
fn an_ooze_can_use_a_dead_shamans_ability_after_it_loses_that_ability() {
    let mut p = Player::default();
    p.put_in_play(card("Necrotic Ooze"));
    p.battlefield[0].summoning_sick = false;
    let mut g = Game::new([p, Player::default()]);
    g.phase = Phase::Main1;
    g.add_card_to_zone(One, PlayerZone::Graveyard, card("Deathrite Shaman"));
    g.add_card_to_zone(Two, PlayerZone::Graveyard, card("Bayou"));
    g.check_state_effects();
    let plays = g.graveyard_exile_plays(One);
    assert_eq!(plays.len(), 1);
    g.activate_graveyard_exile(One, plays[0].1).unwrap();
    g.exile_from_graveyard(One, 0).unwrap();
    assert!(
        g.player(One).battlefield[0]
            .card
            .graveyard_exilers
            .is_empty()
    );
    g.resolve_graveyard_mana(Color::Red).unwrap();
    assert_eq!(g.player(One).mana_pool, vec![1 << Color::Red as u8]);
}
