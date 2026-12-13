use forge_native::{
    catalog::Catalog,
    duel::parse_card,
    game::{
        Card, CastFrom, Game, Phase, Player,
        Seat::{One, Two},
        SpellMana, Target,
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
fn evoke_game(script: &'static str) -> Game<'static> {
    let mut p = Player::default();
    p.hand = vec![
        card("Elvish Spirit Guide"),
        parse_card(script).unwrap(),
        card("Shock"),
        card("Grizzly Bears"),
    ];
    let mut g = Game::new([p, Player::default()]);
    g.phase = Phase::Main1;
    g
}

#[test]
fn colored_evoke_payment_tracks_the_chosen_physical_card_and_reserves_it_from_mana_abilities() {
    let script = "Name:Pitch test\nManaCost:4 G\nTypes:Creature Elemental\nPT:2/2\nK:Evoke:ExileFromHand<1/Card.Green+Other/green card>\n";
    for exile_index in [0, 3] {
        let mut g = evoke_game(script);
        for bad in [
            None,
            g.player(One).hand[1].game_id,
            g.player(One).hand[2].game_id,
        ] {
            assert!(
                g.cast_hand_with_mana(One, 1, Target::None, 0, SpellMana::Evoke(bad))
                    .is_err()
            );
            assert_eq!(g.player(One).hand.len(), 4);
        }
        let chosen = g.player(One).hand[exile_index].game_id;
        g.cast_hand_with_mana(One, 1, Target::None, 0, SpellMana::Evoke(chosen))
            .unwrap();
        assert_eq!(g.player(One).exile[0].game_id, chosen);
        g.resolve_top().unwrap();
        assert!(g.player(One).battlefield[0].evoked);
        assert_eq!(g.stack_size(), 1);
        g.resolve_top().unwrap();
        assert_eq!(g.player(One).graveyard[0].name, "Pitch test");
    }
    let mut taxed = evoke_game(script);
    taxed.add_card_to_zone(
        Two,
        forge_native::game::card_identity::PlayerZone::Battlefield,
        card("Sphere of Resistance"),
    );
    let guide = taxed.player(One).hand[0].game_id;
    assert!(
        taxed
            .cast_hand_with_mana(One, 1, Target::None, 0, SpellMana::Evoke(guide))
            .is_err()
    );
    let bear = taxed.player(One).hand[3].game_id;
    taxed
        .cast_hand_with_mana(One, 1, Target::None, 0, SpellMana::Evoke(bear))
        .unwrap();
    assert_eq!(taxed.player(One).exile.len(), 2);
}

#[test]
fn evoke_life_cost_is_committed_only_on_an_affordable_cast() {
    let script = "Name:Life test\nManaCost:5 B\nTypes:Creature Elemental\nPT:3/3\nK:Evoke:1 B B PayLife<3>\n";
    for (life, lands, legal) in [(2, 3, false), (4, 2, false), (4, 3, true), (3, 3, true)] {
        let mut p = Player::default();
        p.life = life;
        for _ in 0..lands {
            p.put_in_play(card("Swamp"));
        }
        p.hand.push(parse_card(script).unwrap());
        let mut g = Game::new([p, Player::default()]);
        g.phase = Phase::Main1;
        let result = g.cast_from_with_mana(
            One,
            CastFrom::Hand(0),
            Target::None,
            0,
            SpellMana::Evoke(None),
        );
        assert_eq!(result.is_ok(), legal);
        assert_eq!(g.player(One).life, if legal { life - 3 } else { life });
        assert_eq!(
            g.player(One)
                .battlefield
                .iter()
                .filter(|b| b.tapped)
                .count(),
            if legal { 3 } else { 0 }
        );
        if legal && life == 3 {
            assert_eq!(g.outcome, forge_native::game::Outcome::Win(Two));
        }
    }
}

#[test]
fn grief_reveals_the_whole_hand_and_requires_an_eligible_discard() {
    use forge_native::game::{GameLogEntry, GameLogVerbosity};
    let mut p = Player::default();
    p.hand = ["Grief", "Gravedigger"].map(card).into();
    let mut q = Player::default();
    q.hand = ["Swamp", "Hill Giant", "Grizzly Bears"].map(card).into();
    let mut g = Game::new([p, q]);
    g.phase = Phase::Main1;
    g.cast_hand_with_mana(
        One,
        0,
        Target::None,
        0,
        SpellMana::Evoke(g.player(One).hand[1].game_id),
    )
    .unwrap();
    g.resolve_top().unwrap();
    assert!(g.choose_entry_card_target(One.into()).is_err());
    g.choose_entry_card_target(Two.into()).unwrap();
    for invalid in [None, Some(0), Some(9)] {
        assert!(g.resolve_revealed_discard(invalid).is_err());
        assert_eq!(g.stack_size(), 2);
    }
    g.resolve_revealed_discard(Some(2)).unwrap();
    assert_eq!(g.player(Two).graveyard[0].name, "Grizzly Bears");
    let revealed: Vec<_> = g
        .game_log(GameLogVerbosity::High)
        .filter_map(|e| match e {
            GameLogEntry::Revealed { player: Two, name } => Some(name.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(revealed, ["Grizzly Bears", "Hill Giant", "Swamp"]);
    g.resolve_stack().unwrap();
    assert_eq!(g.player(One).graveyard[0].name, "Grief");
    assert_eq!(g.player(One).exile[0].name, "Gravedigger");
}

fn shriekmaw_in_play(opponents: &[&str]) -> Game<'static> {
    let mut caster = Player::default();
    for _ in 0..5 {
        caster.put_in_play(card("Swamp"));
    }
    caster.hand.push(card("Shriekmaw"));
    let mut enemy = Player::default();
    for name in opponents {
        enemy.put_in_play(card(name));
    }
    let mut g = Game::new([caster, enemy]);
    g.phase = Phase::Main2;
    g.cast_main(0, Target::None).unwrap();
    g.resolve_top().unwrap();
    g
}

#[test]
fn shriekmaw_rechecks_its_target_and_the_trigger_outlives_its_source() {
    use forge_native::game::{Destination, depths::PermanentRef};
    let mut g = shriekmaw_in_play(&[
        "Juggernaut",
        "Black Knight",
        "White Knight",
        "Grizzly Bears",
        "Hill Giant",
    ]);
    let target = |g: &Game, name| PermanentRef {
        controller: Two,
        id: g
            .player(Two)
            .battlefield
            .iter()
            .find(|b| b.card.name == name)
            .unwrap()
            .id,
    };
    for name in ["Juggernaut", "Black Knight", "White Knight"] {
        assert!(
            g.choose_triggered_destroy_target(target(&g, name)).is_err(),
            "{name}"
        );
    }
    let bear = target(&g, "Grizzly Bears");
    g.choose_triggered_destroy_target(bear).unwrap();
    let mut removed = g.clone();
    removed
        .move_from_battlefield(Two, bear.id, Destination::Hand)
        .unwrap();
    removed.resolve_stack().unwrap();
    assert!(removed.player(Two).graveyard.is_empty());
    assert_eq!(removed.player(Two).hand[0].name, "Grizzly Bears");
    let source = g.player(One).battlefield.last().unwrap().id;
    g.move_from_battlefield(One, source, Destination::Exile)
        .unwrap();
    g.resolve_stack().unwrap();
    assert_eq!(g.player(Two).graveyard[0].name, "Grizzly Bears");
    assert_eq!(g.player(One).exile[0].name, "Shriekmaw");
}

#[test]
fn shriekmaw_allows_regeneration_and_announces_no_trigger_without_a_legal_target() {
    let mut g = shriekmaw_in_play(&["Forest", "River Boa"]);
    let boa = g.player(Two).battlefield[1].id;
    assert_eq!(g.regeneration_response(Two), Some(boa));
    g.activate_regeneration(Two, boa).unwrap();
    g.resolve_stack().unwrap();
    assert!(g.player(Two).graveyard.is_empty());
    assert!(g.player(Two).battlefield[1].tapped);
    assert_eq!(g.player(Two).battlefield[1].regeneration_shields(), 0);
    let g = shriekmaw_in_play(&["Darksteel Myr", "Black Knight", "White Knight"]);
    assert_eq!(g.stack_size(), 0);
}

#[test]
fn evoking_shriekmaw_requires_an_enemy_matching_its_ai_instruction() {
    use forge_native::duel::{AiPolicy, PriorityPlay, choose_priority_play};
    for (victim, approved) in [
        ("Darksteel Myr", false),
        ("Black Knight", false),
        ("Grizzly Bears", true),
    ] {
        let mut p = Player::default();
        p.put_in_play(card("Swamp"));
        p.put_in_play(card("Swamp"));
        p.put_in_play(card("Grizzly Bears"));
        p.hand.push(card("Shriekmaw"));
        let mut enemy = Player::default();
        enemy.put_in_play(card(victim));
        let mut g = Game::new([p, enemy]);
        g.phase = Phase::Main2;
        assert_eq!(
            matches!(
                choose_priority_play(&mut g, One, AiPolicy::default()),
                Some(PriorityPlay::Evoke {
                    source: CastFrom::Hand(0),
                    exile: None
                })
            ),
            approved,
            "{victim}"
        );
    }
}

#[test]
fn nekrataal_ignores_a_regeneration_shield_on_its_target() {
    let mut caster = Player::default();
    for _ in 0..4 {
        caster.put_in_play(card("Swamp"));
    }
    caster.hand.push(card("Nekrataal"));
    let mut enemy = Player::default();
    enemy.put_in_play(card("Forest"));
    enemy.put_in_play(card("River Boa"));
    let mut g = Game::new([caster, enemy]);
    g.phase = Phase::Main2;
    g.cast_main(0, Target::None).unwrap();
    g.resolve_top().unwrap();
    let boa = g.player(Two).battlefield[1].id;
    assert_eq!(g.regeneration_response(Two), None);
    g.activate_regeneration(Two, boa).unwrap();
    g.resolve_top().unwrap();
    assert_eq!(g.player(Two).battlefield[1].regeneration_shields(), 1);
    g.resolve_stack().unwrap();
    assert_eq!(g.player(Two).graveyard[0].name, "River Boa");
}
