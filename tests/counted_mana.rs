use forge_native::{
    catalog::Catalog,
    duel::parse_card,
    game::{Card, Destination, Game, Player, Seat::One, card_identity::PlayerZone},
    mana::Color::{Black, Blue, Colorless, Green, Red, White},
    mana_sources::Source,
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
fn player(permanents: &[&str]) -> Player<'static> {
    let mut p = Player::default();
    for &name in permanents {
        p.put_in_play(card(name));
        p.battlefield.last_mut().unwrap().summoning_sick = false;
    }
    p
}
fn game(own: &[&str], other: &[&str]) -> Game<'static> {
    Game::new([player(own), player(other)])
}
fn pay(g: &mut Game<'static>, cost: &str) -> bool {
    let mut spell = Card::plain("Payment");
    spell.cost = cost.parse().unwrap();
    let i = g.player(One).hand.len();
    g.add_card_to_zone(One, PlayerZone::Hand, spell);
    g.pay_spell_cost(One, i).is_ok()
}
#[test]
fn academy_counts_current_artifacts_and_can_be_activated_for_zero() {
    let mut g = game(&["Tolarian Academy"], &["Memnite"]);
    let id = g.player(One).battlefield[0].id;
    let mut empty = g.clone();
    empty.activate_mana(One, id, Blue, None).unwrap();
    assert!(empty.player(One).mana_pool.is_empty());
    assert!(empty.player(One).battlefield[0].tapped);
    for _ in 0..3 {
        g.add_card_to_zone(One, PlayerZone::Battlefield, card("Memnite"));
    }
    let mut three = g.clone();
    three.activate_mana(One, id, Blue, None).unwrap();
    assert_eq!(three.player(One).mana_pool, [2; 3]);
    let victim = g.player(One).battlefield[1].id;
    g.move_from_battlefield(One, victim, Destination::Hand)
        .unwrap();
    assert!(!pay(&mut g, "U U U"));
    assert!(pay(&mut g, "U"));
    assert_eq!(g.player(One).mana_pool, [2]);
}
#[test]
fn creature_and_enchantment_counts_track_entries_and_summoning_sickness() {
    let mut g = game(
        &[
            "Gaea's Cradle",
            "Circle of Dreams Druid",
            "Grizzly Bears",
            "Serra's Sanctum",
            "Sanctum Weaver",
            "Glorious Anthem",
        ],
        &["Grizzly Bears", "Glorious Anthem"],
    );
    for (i, color, count) in [(0, Green, 3), (1, Green, 3), (3, White, 2), (4, Blue, 2)] {
        let p = g.player(One);
        let mut trial = g.clone();
        let host = p.battlefield[i].id;
        assert_eq!(p.available_mana_estimate(), 10);
        trial.activate_mana(One, host, color, None).unwrap();
        assert_eq!(trial.player(One).mana_pool, vec![1 << color as u8; count]);
    }
    let weaver = g.player(One).battlefield[4].id;
    assert!(
        g.activate_mana_filter(One, weaver, 0, &[White, Blue])
            .is_err()
    );
    g.add_card_to_zone(One, PlayerZone::Hand, card("Circle of Dreams Druid"));
    g.cast_without_paying(One, 0, forge_native::game::Target::None)
        .unwrap();
    g.resolve_stack().unwrap();
    let fresh = g.player(One).battlefield.last().unwrap().id;
    assert!(g.activate_mana(One, fresh, Green, None).is_err());
    let cradle = g.player(One).battlefield[0].id;
    g.activate_mana(One, cradle, Green, None).unwrap();
    assert_eq!(g.player(One).mana_pool, [16; 4]);
}
#[test]
fn coffers_counts_swamps_after_paying_and_stronghold_only_counts_basic_swamps() {
    for (name, cost, expected) in [("Cabal Coffers", 2, 4), ("Cabal Stronghold", 3, 2)] {
        let mut p = player(&[
            name,
            "Swamp",
            "Snow-Covered Swamp",
            "Underground Sea",
            "Badlands",
        ]);
        for body in &mut p.battlefield[1..] {
            body.tapped = true;
        }
        p.mana_pool = vec![8; cost];
        let mut g = Game::new([p, player(&["Swamp"])]);
        let id = g.player(One).battlefield[0].id;
        g.activate_mana(One, id, Black, None).unwrap();
        assert_eq!(g.player(One).mana_pool, vec![4; expected]);
    }
    // Lotus Petal pays the fee only after leaving the battlefield. The synthetic ability
    // uses the same Count$Valid syntax as Academy with Coffers' mana-paid activation.
    let script = "Name:Artifact Converter\nManaCost:no cost\nTypes:Land\nA:AB$ Mana | Cost$ 1 T | Produced$ U | Amount$ N\nSVar:N:Count$Valid Artifact.YouCtrl\nOracle:";
    let mut p = player(&["Lotus Petal", "Memnite"]);
    p.put_in_play(parse_card(script).unwrap());
    let mut g = Game::new([p, Player::default()]);
    let id = g.player(One).battlefield[2].id;
    assert!(g.activate_mana_filter(One, id, 0, &[Blue, Blue]).is_err());
    assert_eq!(g.player(One).battlefield.len(), 3);
    let mut auto = g.clone();
    assert!(!pay(&mut auto, "U U"));
    g.activate_mana(One, id, Blue, None).unwrap();
    assert_eq!(g.player(One).mana_pool, [2]);
    assert_eq!(g.player(One).graveyard[0].name, "Lotus Petal");
}
#[test]
fn defenders_other_gates_and_named_artifacts_use_their_own_predicates() {
    let mut g = game(
        &[
            "Axebane Guardian",
            "Overgrown Battlement",
            "Grizzly Bears",
            "Wall of Omens",
            "Powerstone Shard",
            "Powerstone Shard",
            "Memnite",
        ],
        &["Wall of Omens"],
    );
    let host = g.player(One).battlefield[0].id;
    g.activate_mana_filter(One, host, 0, &[Blue, Green, Red])
        .unwrap();
    assert_eq!(g.player(One).mana_pool, [2, 16, 8]);
    let other = g.player(One).battlefield[1].id;
    g.activate_mana(One, other, Green, None).unwrap();
    let shard = g.player(One).battlefield[4].id;
    g.activate_mana(One, shard, Colorless, None).unwrap();
    assert_eq!(&g.player(One).mana_pool[3..], &[16, 16, 16, 32, 32]);
    let mut p = player(&["Baldur's Gate", "Azorius Guildgate", "Simic Guildgate"]);
    p.mana_pool = vec![2; 2];
    let mut g = Game::new([p, Player::default()]);
    let gate = g.player(One).battlefield[0].id;
    g.activate_mana_filter(One, gate, 0, &[Red, Red]).unwrap();
    assert_eq!(g.player(One).mana_pool, [8, 8]);
    assert_eq!(
        Source::parse(card("Tolarian Academy").script)
            .unwrap()
            .free_units(false)
            .len(),
        0
    );
    assert_eq!(
        Source::parse(card("Circle of Dreams Druid").script)
            .unwrap()
            .free_units(false)
            .len(),
        1
    );
}

#[test]
fn an_empty_academy_cannot_pay_the_fee_of_another_land() {
    let mut g = game(&["Tolarian Academy", "Skycloud Expanse"], &[]);
    assert_eq!(g.player(One).available_mana_estimate(), 0);
    assert!(!pay(&mut g, "W U"));
    assert!(g.player(One).battlefield.iter().all(|b| !b.tapped));
    g.add_card_to_zone(One, PlayerZone::Battlefield, card("Memnite"));
    assert_eq!(g.player(One).available_mana_estimate(), 2);
    assert!(pay(&mut g, "W U"));
}
