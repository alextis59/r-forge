use forge_native::{
    catalog::Catalog,
    duel::parse_card,
    game::{
        Card, CastFrom, Game, Phase, Player,
        Seat::{One, Two},
        Target,
    },
    mana::Color,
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
fn board(cards: &[&str], hand: &[&str]) -> Player<'static> {
    let mut p = Player::default();
    for name in cards {
        p.put_in_play(card(name));
        p.battlefield.last_mut().unwrap().summoning_sick = false;
    }
    p.hand = hand.iter().map(|name| card(name)).collect();
    p.library = vec![card("Island"); 8];
    p
}
fn own(id: u64) -> Target {
    Target::Creature {
        controller: One,
        id,
    }
}

#[test]
fn a_regeneration_shield_is_spent_per_destruction_and_expires_at_cleanup() {
    let p = board(&["Drudge Skeletons", "Swamp", "Swamp", "Swamp"], &[]);
    let id = p.battlefield[0].id;
    let q = board(
        &["Mountain", "Mountain"],
        &["Lightning Bolt", "Lightning Bolt"],
    );
    let mut g = Game::new([p, q]);
    for n in 1..=3 {
        g.activate_regeneration(One, id).unwrap();
        assert_eq!(g.player(One).battlefield[0].regeneration_shields(), n - 1);
        g.resolve_top().unwrap();
        assert_eq!(g.player(One).battlefield[0].regeneration_shields(), n);
    }
    for left in [2, 1] {
        g.cast_with_priority(Two, CastFrom::Hand(0), own(id), 0)
            .unwrap();
        g.resolve_top().unwrap();
        let b = &g.player(One).battlefield[0];
        assert!(b.tapped && b.marked_damage() == 0);
        assert_eq!(b.regeneration_shields(), left);
    }
    g.phase = Phase::End;
    g.advance().unwrap();
    assert_eq!(g.player(One).battlefield[0].regeneration_shields(), 0);
}
#[test]
fn regeneration_cannot_replace_wrath_sacrifice_or_zero_toughness() {
    let p = board(&["Drudge Skeletons", "Swamp", "Phyrexian Altar"], &[]);
    let id = p.battlefield[0].id;
    let altar = p.battlefield[2].id;
    let q = board(&["Plains", "Plains", "Plains", "Plains"], &["Wrath of God"]);
    let mut g = Game::new([p, q]);
    g.active = Two;
    g.phase = Phase::Main1;
    g.activate_regeneration(One, id).unwrap();
    g.resolve_top().unwrap();
    let mut sac = g.clone();
    sac.activate_mana(One, altar, Color::Blue, Some(id))
        .unwrap();
    assert_eq!(sac.player(One).graveyard[0].name, "Drudge Skeletons");
    g.cast_main(0, Target::None).unwrap();
    g.resolve_top().unwrap();
    assert_eq!(g.player(One).graveyard[0].name, "Drudge Skeletons");

    let p = board(&["Swamp"], &[]);
    let mut p = p;
    p.put_in_play(card("Golgari Grave-Troll"));
    p.battlefield[1].plus_one_counters = 1;
    let id = p.battlefield[1].id;
    let mut g = Game::new([p, Player::default()]);
    g.activate_regeneration(One, id).unwrap();
    assert_eq!(g.player(One).graveyard[0].name, "Golgari Grave-Troll");
    g.resolve_top().unwrap();
    assert!(g.player(One).battlefield.iter().all(|b| b.id != id));
}
#[test]
fn stinkweed_imps_trigger_survives_the_imp_and_only_destroys_the_damaged_creature() {
    for shield in [false, true] {
        let p = board(&["Stinkweed Imp"], &[]);
        let mut q = board(&["Hill Giant", "Swamp"], &[]);
        if shield {
            // Use the same 3/3 blocker with a real additional regeneration ability.
            q.battlefield[0].card.regeneration = card("Drudge Skeletons").regeneration;
        }
        // The Imp attacks in the air; let the defending Giant block flying creatures.
        q.battlefield[0].card.keywords.reach = true;
        let mut g = Game::new([p, q]);
        g.phase = Phase::Combat;
        g.combat(&[(0, Some(0))]).unwrap();
        assert!(
            g.player(One)
                .graveyard
                .iter()
                .any(|c| c.name == "Stinkweed Imp")
        );
        let body = g
            .player(Two)
            .battlefield
            .iter()
            .find(|b| b.card.name == "Hill Giant");
        assert_eq!(body.is_some(), shield);
        if let Some(body) = body {
            assert!(body.tapped);
            assert_eq!(body.marked_damage(), 0);
        }
    }
}

#[test]
fn a_first_strike_regeneration_removes_the_attacker_before_its_damage_step() {
    let p = board(&["Drudge Skeletons", "Swamp"], &[]);
    let id = p.battlefield[0].id;
    let q = board(&["Youthful Knight"], &[]);
    let mut g = Game::new([p, q]);
    g.activate_regeneration(One, id).unwrap();
    g.resolve_top().unwrap();
    g.phase = Phase::Combat;
    g.combat(&[(0, Some(0))]).unwrap();
    assert_eq!(g.player(One).battlefield[0].regeneration_shields(), 0);
    assert_eq!(g.player(One).battlefield[0].marked_damage(), 0);
    assert_eq!(g.player(Two).battlefield[0].marked_damage(), 0);
}
#[test]
fn color_choice_is_made_on_resolution_and_expires_at_cleanup() {
    let p = board(&["Mother of Runes", "Giver of Runes", "Grizzly Bears"], &[]);
    let mother = p.battlefield[0].id;
    let giver = p.battlefield[1].id;
    let bears = p.battlefield[2].id;
    let mut g = Game::new([
        p,
        board(
            &["Mountain", "Mountain"],
            &["Lightning Bolt", "Lightning Bolt"],
        ),
    ]);
    assert!(g.activate_protection(One, giver, own(giver)).is_err());
    g.activate_protection(One, giver, own(bears)).unwrap();
    g.resolve_protection(Color::Colorless).unwrap();
    assert!(!g.player(One).battlefield[2].targetable_from(Two, One, 0));
    g.cast_with_priority(Two, CastFrom::Hand(0), own(bears), 0)
        .unwrap();
    g.activate_protection(One, mother, own(bears)).unwrap();
    assert!(g.resolve_protection(Color::Colorless).is_err());
    assert_eq!(g.stack_size(), 2);
    g.resolve_protection(Color::Red).unwrap();
    g.resolve_top().unwrap();
    assert!(
        g.cast_with_priority(Two, CastFrom::Hand(0), own(bears), 0)
            .is_err()
    );
    assert_eq!(g.player(One).battlefield[2].marked_damage(), 0);
    g.phase = Phase::End;
    g.advance().unwrap();
    assert!(g.player(One).battlefield[2].targetable_from(Two, One, 0));
    g.cast_with_priority(Two, CastFrom::Hand(0), own(bears), 0)
        .unwrap();
    g.resolve_top().unwrap();
    assert_eq!(g.player(One).graveyard[0].name, "Grizzly Bears");
}

#[test]
fn regeneration_only_spends_mana_for_damage_a_shield_can_replace() {
    for infect in [false, true] {
        let p = board(&["Drudge Skeletons", "Swamp"], &[]);
        let mut q = board(&["Prodigal Sorcerer"], &[]);
        // Exercise the same activated damage effect as it would work with infect granted to its source.
        q.battlefield[0].card.keywords.infect = infect;
        let id = p.battlefield[0].id;
        let ping = q.battlefield[0].id;
        let mut g = Game::new([p, q]);
        g.activate_damage(Two, ping, own(id)).unwrap();
        assert_eq!(g.regeneration_response(One), (!infect).then_some(id));
        g.resolve_with_responses().unwrap();
        let p = g.player(One);
        assert_eq!(p.battlefield.iter().any(|b| b.id == id), !infect);
        assert_eq!(
            p.battlefield
                .iter()
                .find(|b| b.card.name == "Swamp")
                .unwrap()
                .tapped,
            !infect
        );
    }
    let p = board(&["Drudge Skeletons", "Phyrexian Altar"], &[]);
    let id = p.battlefield[0].id;
    let mut g = Game::new([p, Player::default()]);
    g.activate_regeneration(One, id).unwrap();
    assert_eq!(g.player(One).graveyard[0].name, "Drudge Skeletons");
    g.resolve_top().unwrap();
    assert_eq!(g.player(One).battlefield.len(), 1);
    assert_eq!(g.player(One).battlefield[0].regeneration_shields(), 0);
}

#[test]
fn removing_whispersilk_cloak_reopens_both_targeting_and_blocking() {
    use forge_native::game::Destination;
    let mut p = Player::default();
    for n in ["Hill Giant", "Whispersilk Cloak", "Plains", "Plains"] {
        p.put_in_play(card(n));
    }
    let mut q = Player::default();
    q.put_in_play(card("Runeclaw Bear"));
    q.put_in_play(card("Island"));
    q.hand.push(card("Unsummon"));
    let mut g = Game::new([p, q]);
    g.phase = Phase::Main2;
    let target = g.player(One).battlefield[0].id;
    let gear = g.player(One).battlefield[1].id;
    g.equip(gear, target).unwrap();
    let mut response = g.clone();
    response
        .cast_with_priority(
            Two,
            CastFrom::Hand(0),
            Target::Creature {
                controller: One,
                id: target,
            },
            0,
        )
        .unwrap();
    response.resolve_stack().unwrap();
    assert!(
        response
            .player(One)
            .battlefield
            .iter()
            .find(|b| b.id == gear)
            .unwrap()
            .attached_to
            .is_none()
    );
    g.resolve_stack().unwrap();
    assert_eq!(g.player(One).battlefield[0].shroud_instances(), 1);
    assert!(
        g.cast_with_priority(
            Two,
            CastFrom::Hand(0),
            Target::Creature {
                controller: One,
                id: target
            },
            0
        )
        .is_err()
    );
    g.phase = Phase::Combat;
    assert_eq!(g.combat(&[(0, Some(0))]), Err("illegal blocker"));
    g.move_from_battlefield(One, gear, Destination::Hand)
        .unwrap();
    assert_eq!(g.player(One).battlefield[0].shroud_instances(), 0);
    g.combat(&[(0, Some(0))]).unwrap();
    assert_eq!(g.player(Two).life, 20);
}

#[test]
fn monstrosity_checks_the_permanent_on_resolution_and_survives_counter_removal() {
    let mut p = board(&["Fleecemane Lion", "Vampire Hexmage"], &[]);
    for _ in 0..3 {
        for land in ["Plains", "Forest", "Plains", "Forest", "Plains"] {
            p.put_in_play(card(land));
        }
    }
    let mut g = Game::new([
        p,
        board(&["Swamp", "Swamp", "Swamp", "Swamp"], &["Damnation"]),
    ]);
    let lion = g.player(One).battlefield[0].id;
    for _ in 0..2 {
        g.activate_monstrosity(One, lion, 0).unwrap();
    }
    assert!(!g.player(One).battlefield[0].monstrous);
    assert_eq!(g.stack_size(), 2);
    g.resolve_stack().unwrap();
    let creature = &g.player(One).battlefield[0];
    assert_eq!(creature.power_toughness(), Some((4, 4)));
    assert!(!creature.targetable_by(Two, One));
    use forge_native::game::depths::{Action, PermanentRef};
    let own_ref = |id| PermanentRef {
        controller: One,
        id,
    };
    g.activate_permanent_ability(
        own_ref(g.player(One).battlefield[1].id),
        Action::Wipe(own_ref(lion)),
    )
    .unwrap();
    g.resolve_top().unwrap();
    g.activate_monstrosity(One, lion, 0).unwrap();
    g.resolve_top().unwrap();
    let creature = &g.player(One).battlefield[0];
    assert!(creature.monstrous);
    assert_eq!(creature.power_toughness(), Some((3, 3)));
    g.active = Two;
    g.phase = Phase::Main1;
    g.cast_main(0, Target::None).unwrap();
    g.resolve_top().unwrap();
    assert!(g.player(One).battlefield.iter().any(|body| body.id == lion));
}

#[test]
fn monstrosity_uses_the_announced_x_and_does_not_follow_a_blinked_creature() {
    let variable = parse_card("Name:Variable monster\nTypes:Creature Beast\nManaCost:0\nK:Flash\nPT:1/1\nA:AB$ PutCounter | Cost$ X X G | Monstrosity$ X").unwrap();
    let mut p = board(&["Forest", "Forest", "Forest", "Forest", "Forest"], &[]);
    p.put_in_play(variable.clone());
    let mut g = Game::new([p, board(&[], &[])]);
    let id = g.player(One).battlefield.last().unwrap().id;
    assert!(g.activate_monstrosity(One, id, 3).is_err());
    g.activate_monstrosity(One, id, 2).unwrap();
    let mut copy = g.clone();
    copy.resolve_top().unwrap();
    assert_eq!(
        copy.player(One)
            .battlefield
            .last()
            .unwrap()
            .plus_one_counters,
        2
    );
    g.move_from_battlefield(One, id, forge_native::game::Destination::Hand)
        .unwrap();
    g.cast_with_priority(One, CastFrom::Hand(0), Target::None, 0)
        .unwrap();
    g.resolve_top().unwrap();
    g.resolve_top().unwrap();
    let returned = g.player(One).battlefield.last().unwrap();
    assert!(!returned.monstrous);
    assert_eq!(returned.plus_one_counters, 0);
    assert!(
        g.player(One)
            .battlefield
            .iter()
            .filter(|b| b.card.is_land())
            .all(|b| b.tapped)
    );
}

#[test]
fn foretell_keeps_priority_and_plot_requires_sorcery_timing() {
    let p = board(
        &[
            "Mountain", "Mountain", "Mountain", "Mountain", "Island", "Island",
        ],
        &["Shock", "Behold the Multiverse", "Slickshot Show-Off"],
    );
    let mut g = Game::new([p, board(&[], &[])]);
    g.phase = Phase::Main2;
    g.cast_with_priority(One, CastFrom::Hand(0), Target::Player(Two), 0)
        .unwrap();
    assert!(g.defer_card(One, 1).is_err());
    g.defer_card(One, 0).unwrap();
    assert_eq!(g.stack_size(), 1);
    let foretold = CastFrom::Deferred(g.player(One).exile[0].exile_id.unwrap());
    assert!(
        g.cast_with_priority(One, foretold, Target::None, 0)
            .is_err()
    );
    assert!(g.visible_exile(One, Two).next().unwrap().is_none());
    g.resolve_stack().unwrap();
    g.defer_card(One, 0).unwrap();
    let plot = CastFrom::Deferred(g.player(One).exile[1].exile_id.unwrap());
    assert_eq!(
        g.visible_exile(One, Two).nth(1).unwrap().unwrap().name,
        "Slickshot Show-Off"
    );
    assert!(g.cast_with_priority(One, plot, Target::None, 0).is_err());
    g.turn += 1;
    g.active = Two;
    assert!(g.cast_with_priority(One, plot, Target::None, 0).is_err());
    g.turn += 1;
    g.active = One;
    g.cast_with_priority(One, plot, Target::None, 0).unwrap();
    g.resolve_top().unwrap();
    assert!(
        g.player(One)
            .battlefield
            .iter()
            .any(|c| c.card.name == "Slickshot Show-Off")
    );
}

#[test]
fn slickshot_triggers_on_its_controllers_noncreature_spell_and_resets_at_cleanup() {
    let mut g = Game::new([
        board(&["Slickshot Show-Off", "Mountain"], &["Shock"]),
        board(&["Mountain"], &["Shock"]),
    ]);
    g.phase = Phase::Main2;
    g.cast_with_priority(Two, CastFrom::Hand(0), Target::Player(One), 0)
        .unwrap();
    assert_eq!(g.stack_size(), 1);
    g.resolve_top().unwrap();
    g.cast_with_priority(One, CastFrom::Hand(0), Target::Player(Two), 0)
        .unwrap();
    assert_eq!(g.stack_size(), 2);
    assert_eq!(g.player(One).battlefield[0].power_toughness(), Some((1, 2)));
    g.resolve_top().unwrap();
    assert_eq!(g.player(One).battlefield[0].power_toughness(), Some((3, 2)));
    g.resolve_top().unwrap();
    let turn = g.turn;
    while g.turn == turn {
        g.advance().unwrap();
    }
    assert_eq!(g.player(One).battlefield[0].power_toughness(), Some((1, 2)));
}

#[test]
fn reinforce_then_scavenge_uses_independent_costs_and_targets() {
    use forge_native::game::{depths::PermanentRef, zone_counter::Source};
    let mut p = board(&["Grizzly Bears", "Hill Giant"], &["Bannerhide Krushok"]);
    for _ in 0..9 {
        p.put_in_play(card("Forest"));
    }
    let mut g = Game::new([p, board(&[], &[])]);
    g.phase = Phase::Combat;
    let bear = PermanentRef {
        controller: One,
        id: g.player(One).battlefield[0].id,
    };
    let giant = PermanentRef {
        controller: One,
        id: g.player(One).battlefield[1].id,
    };
    g.activate_zone_counters(One, Source::Reinforce(0), bear, 0)
        .unwrap();
    let grave = g.player(One).graveyard[0].graveyard_id.unwrap();
    assert_eq!(g.player(One).battlefield[0].plus_one_counters, 0);
    assert!(
        g.activate_zone_counters(One, Source::Scavenge(grave), giant, 0)
            .is_err()
    );
    g.resolve_top().unwrap();
    assert_eq!(g.player(One).battlefield[0].plus_one_counters, 2);
    g.phase = Phase::Main2;
    g.activate_zone_counters(One, Source::Scavenge(grave), giant, 0)
        .unwrap();
    assert!(g.player(One).graveyard.is_empty());
    assert_eq!(g.player(One).exile[0].name, "Bannerhide Krushok");
    g.resolve_top().unwrap();
    assert_eq!(g.player(One).battlefield[1].plus_one_counters, 4);
}
#[test]
fn reinforce_x_checks_new_targets_and_keeps_costs_when_the_target_leaves() {
    use forge_native::game::{depths::PermanentRef, zone_counter::Source};
    let variable=parse_card("Name:Variable reinforcement\nTypes:Creature Beast\nPT:2/2\nManaCost:1 G\nK:Reinforce:X:X G G").unwrap();
    let mut p = board(
        &[
            "Grizzly Bears",
            "Forest",
            "Forest",
            "Forest",
            "Forest",
            "Forest",
        ],
        &[],
    );
    p.hand.push(variable);
    let mut g = Game::new([p, board(&[], &[])]);
    let target = PermanentRef {
        controller: One,
        id: g.player(One).battlefield[0].id,
    };
    assert!(
        g.activate_zone_counters(One, Source::Reinforce(0), target, 4)
            .is_err()
    );
    g.activate_zone_counters(One, Source::Reinforce(0), target, 3)
        .unwrap();
    let mut resolved = g.clone();
    resolved.resolve_top().unwrap();
    assert_eq!(resolved.player(One).battlefield[0].plus_one_counters, 3);
    g.move_from_battlefield(One, target.id, forge_native::game::Destination::Hand)
        .unwrap();
    g.resolve_top().unwrap();
    assert_eq!(g.player(One).graveyard[0].name, "Variable reinforcement");
    assert!(g.player(One).battlefield.iter().all(|b| b.tapped));
}
