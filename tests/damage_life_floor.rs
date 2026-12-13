use forge_native::{
    catalog::Catalog,
    duel::{AiPolicy, PriorityPlay, choose_priority_play, main_phase_with_limit, parse_card},
    game::{
        Card, CastFrom, Game, Outcome, Phase, Player,
        Seat::{One, Two},
        Target,
        card_identity::PlayerZone,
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

#[test]
fn worship_preserves_white_mana_for_near_death_experience() {
    let policy = AiPolicy {
        spell_search: Some(Default::default()),
        ..Default::default()
    };
    for (plains, casts_both) in [(5, true), (3, false)] {
        let mut p = Player::default();
        for (land, count) in [("Plains", plains), ("Forest", 9 - plains)] {
            for _ in 0..count {
                p.put_in_play(card(land));
            }
        }
        p.hand = vec![card("Near-Death Experience"), card("Worship")];
        let mut g = Game::new([p, Player::default()]);
        g.phase = Phase::Main1;
        assert_eq!(
            choose_priority_play(&mut g, One, policy),
            Some(PriorityPlay::Cast(CastFrom::Hand(1), Target::None))
        );
        main_phase_with_limit(&mut g, policy, 1).unwrap();
        assert!(
            g.player(One)
                .battlefield
                .iter()
                .any(|b| b.card.name == "Worship")
        );
        let second = Some(PriorityPlay::Cast(CastFrom::Hand(0), Target::None));
        assert_eq!(
            choose_priority_play(&mut g, One, policy) == second,
            casts_both
        );
        main_phase_with_limit(&mut g, policy, 1).unwrap();
        assert_eq!(
            g.player(One)
                .battlefield
                .iter()
                .any(|b| b.card.name == "Near-Death Experience"),
            casts_both
        );
    }
}
fn cast(g: &mut Game<'static>, name: &str, target: Target) {
    let i = g.player(One).hand.len();
    g.add_card_to_zone(One, PlayerZone::Hand, card(name));
    g.cast_without_paying(One, i, target).unwrap();
    g.resolve_top().unwrap();
}

#[test]
fn damage_at_one_life_still_gains_lifelink_and_losing_the_last_creature_removes_the_floor() {
    let (mut p, mut q) = (Player::default(), Player::default());
    p.put_in_play(card("Soulfire Grand Master"));
    q.put_in_play(card("Worship"));
    q.put_in_play(card("Grizzly Bears"));
    let mut g = Game::new([p, q]);
    g.phase = Phase::Main1;
    g.set_life_total(One, 10);
    g.set_life_total(Two, 1);
    cast(&mut g, "Lightning Bolt", Target::Player(Two));
    assert_eq!((g.player(One).life, g.player(Two).life), (13, 1));
    let bear = g
        .player(Two)
        .battlefield
        .iter()
        .find(|b| b.card.name == "Grizzly Bears")
        .unwrap()
        .id;
    cast(
        &mut g,
        "Doom Blade",
        Target::Creature {
            controller: Two,
            id: bear,
        },
    );
    cast(&mut g, "Lightning Bolt", Target::Player(Two));
    assert_eq!((g.player(One).life, g.player(Two).life), (16, -2));
    assert_eq!(g.outcome, Outcome::Win(One));
}

#[test]
fn callous_giant_checks_each_damage_event_and_respects_unpreventability() {
    for (mode, spell, expected) in [
        ("at-limit", "Lightning Bolt", Some(0)),
        ("over-limit", "Flame Slash", None),
        ("unpreventable", "Lightning Bolt", Some(3)),
    ] {
        let mut defender = Player::default();
        defender.put_in_play(card("Callous Giant"));
        let mut game = Game::new([Player::default(), defender]);
        game.phase = Phase::Main1;
        let target = Target::Creature {
            controller: Two,
            id: game.player(Two).battlefield[0].id,
        };
        if mode == "unpreventable" {
            cast(&mut game, "Skullcrack", Two.into());
        }
        cast(&mut game, spell, target);
        if mode == "at-limit" {
            cast(&mut game, spell, target);
        }
        let marked = game
            .player(Two)
            .battlefield
            .first()
            .map(|b| b.marked_damage());
        assert_eq!(marked, expected);
        println!(
            "TRACE self-prevention|{mode}|{}|{}",
            game.player(Two).life,
            marked.map_or_else(|| "dead".into(), |n| n.to_string())
        );
    }
}

#[test]
fn diamond_weapon_prevents_combat_damage_but_takes_spell_damage() {
    let (mut actor, mut defender) = (Player::default(), Player::default());
    actor.put_in_play(card("Grizzly Bears"));
    actor.battlefield[0].summoning_sick = false;
    defender.put_in_play(card("Diamond Weapon"));
    let mut game = Game::new([actor, defender]);
    game.phase = Phase::Combat;
    game.combat(&[(0, Some(0))]).unwrap();
    assert_eq!(game.player(Two).battlefield[0].marked_damage(), 0);
    println!("TRACE self-prevention|diamond-combat|0");
    let target = Target::Creature {
        controller: Two,
        id: game.player(Two).battlefield[0].id,
    };
    cast(&mut game, "Lightning Bolt", target);
    let marked = game.player(Two).battlefield[0].marked_damage();
    assert_eq!(marked, 3);
    println!("TRACE self-prevention|diamond-spell|{marked}");
}
