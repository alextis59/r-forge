use forge_native::{
    catalog::Catalog,
    duel::{PriorityPlay, choose_priority_play, parse_card},
    game::{
        BlitzOrigin, Card, CastFrom, Destination, Game, Outcome, Phase, Player,
        Seat::{One, Two},
        SpellMana, Target,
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
fn lands(p: &mut Player<'static>, name: &str, count: usize) {
    for _ in 0..count {
        p.put_in_play(card(name));
    }
}

#[test]
fn blitz_from_graveyard_has_its_own_mana_life_and_discard_costs() {
    use forge_native::game::card_identity::PlayerZone;
    for name in ["Tenacious Underdog", "Sabin, Master Monk"] {
        let discard = name.starts_with("Sabin");
        let mut p = Player::default();
        lands(&mut p, if discard { "Mountain" } else { "Swamp" }, 4);
        p.graveyard.push(card(name));
        let mut game = Game::new([p, Player::default()]);
        game.phase = Phase::Main1;
        let source = CastFrom::Graveyard(game.player(One).graveyard[0].graveyard_id.unwrap());
        let mana = SpellMana::Blitz(BlitzOrigin::Printed);
        assert_eq!(game.spell_mana_options(One, One, source), vec![mana]);
        assert!(game.cast_from(source, Target::None).is_err());
        if discard {
            assert!(
                game.cast_from_with_mana(One, source, Target::None, 0, mana)
                    .is_err()
            );
            game.add_card_to_zone(One, PlayerZone::Hand, card("Lightning Bolt"));
            game.add_card_to_zone(One, PlayerZone::Hand, card("Plains"));
            assert!(
                game.cast_discarding_with_mana(One, source, Target::None, 0, mana, &[8])
                    .is_err()
            );
            assert!(game.player(One).battlefield.iter().all(|b| !b.tapped));
            game.cast_discarding_with_mana(One, source, Target::None, 0, mana, &[1])
                .unwrap();
            assert_eq!(game.player(One).hand[0].name, "Lightning Bolt");
            assert_eq!(game.player(One).graveyard[0].name, "Plains");
        } else {
            game.set_life_total(One, 1);
            assert!(
                game.cast_from_with_mana(One, source, Target::None, 0, mana)
                    .is_err()
            );
            game.set_life_total(One, 2);
            let mut lethal = game.clone();
            lethal
                .cast_from_with_mana(One, source, Target::None, 0, mana)
                .unwrap();
            assert_eq!(lethal.outcome, Outcome::Win(Two));
            game.set_life_total(One, 9);
            assert_eq!(
                choose_priority_play(&mut game, One, Default::default()),
                Some(PriorityPlay::Blitz {
                    source,
                    origin: BlitzOrigin::Printed,
                    x: 0
                })
            );
            game.cast_from_with_mana(One, source, Target::None, 0, mana)
                .unwrap();
            assert_eq!(game.player(One).life, 7);
        }
        game.resolve_top().unwrap();
        let body = game.player(One).battlefield.last().unwrap();
        assert_eq!(body.blitz_instances(), 1);
        assert!(body.has_haste());
    }
}

#[test]
fn henzie_counts_commander_casts_and_exile_replaces_the_blitz_death() {
    let mut p = Player::default();
    for land in ["Forest", "Swamp", "Mountain"] {
        lands(&mut p, land, 1);
    }
    lands(&mut p, "Plains", 4);
    p.hand.push(card("Serra Angel"));
    p.library.push(card("Wastes"));
    let mut q = Player::default();
    q.put_in_play(card("Kalitas, Traitor of Ghet"));
    let mut g = Game::commander_game(
        [p, q],
        [
            vec![card("Henzie \"Toolbox\" Torre")],
            vec![card("Isamaru, Hound of Konda")],
        ],
    )
    .unwrap();
    g.phase = Phase::Main1;
    g.cast_from(CastFrom::Command(0), Target::None).unwrap();
    g.resolve_top().unwrap();
    assert_eq!(g.player(One).commanders[0].command_casts, 1);
    assert!(g.cast_main(0, Target::None).is_err());
    g.cast_hand_with_mana(
        One,
        0,
        Target::None,
        0,
        SpellMana::Blitz(BlitzOrigin::Granted),
    )
    .unwrap();
    g.resolve_top().unwrap();
    let angel = g.player(One).battlefield.last().unwrap();
    assert!(angel.was_blitzed());
    g.phase = Phase::Main2;
    g.advance().unwrap();
    g.resolve_top().unwrap();
    assert_eq!(g.stack_size(), 0);
    assert_eq!(g.player(One).library.len(), 1);
    assert_eq!(g.player(One).exile[0].name, "Serra Angel");
}

#[test]
fn riot_previews_haste_before_blitz_applies_and_reentry_clears_the_blitz_cast() {
    let mut p = Player::default();
    p.put_in_play(card("Henzie \"Toolbox\" Torre"));
    p.put_in_play(card("Rhythm of the Wild"));
    lands(&mut p, "Plains", 10);
    p.hand.push(card("Serra Angel"));
    let mut g = Game::new([p, Player::default()]);
    g.phase = Phase::Main1;
    g.set_life_total(Two, 3);
    g.cast_hand_with_mana(
        One,
        0,
        Target::None,
        0,
        SpellMana::Blitz(BlitzOrigin::Granted),
    )
    .unwrap();
    g.resolve_top().unwrap();
    let body = g.player(One).battlefield.last().unwrap();
    assert!(body.has_haste());
    assert_eq!(body.plus_one_counters, 0);
    g.move_from_battlefield(One, body.id, Destination::Hand)
        .unwrap();
    g.cast_main(0, Target::None).unwrap();
    g.resolve_top().unwrap();
    let b = g.player(One).battlefield.last().unwrap();
    assert!(!b.was_blitzed());
    assert_eq!(b.blitz_instances(), 0);
    assert_eq!(b.plus_one_counters, 0);
    g.phase = Phase::Main2;
    g.advance().unwrap();
    g.resolve_top().unwrap();
    assert_eq!(
        g.player(One).battlefield.last().unwrap().card.name,
        "Serra Angel"
    );
}
