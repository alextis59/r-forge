use forge_native::{
    catalog::Catalog,
    duel::{main_phase_with_limit, parse_card},
    game::{
        Card, CastFrom, Game, Phase, Player,
        Seat::{self, One, Two},
        Target,
        depths::PermanentRef,
        rooms::{
            Action,
            Door::{self, Left, Right},
        },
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
fn player(board: &[&str], hand: &[&str]) -> Player<'static> {
    let mut p = Player::default();
    for &name in board {
        p.put_in_play(card(name));
    }
    p.hand = hand.iter().map(|name| card(name)).collect();
    p
}
fn game(p: Player<'static>, q: Player<'static>) -> Game<'static> {
    let mut g = Game::new([p, q]);
    g.phase = Phase::Main1;
    g
}
fn reference(controller: Seat, id: u64) -> PermanentRef {
    PermanentRef { controller, id }
}
fn set(g: &mut Game, open: &[Door]) {
    g.set_unlocked_doors(reference(One, 0), open).unwrap()
}
fn unlock(g: &mut Game, door: Door) -> Result<(), &'static str> {
    g.play_room_action(One, Action::Unlock { room: 0, door })
}
fn key(g: &mut Game) -> Result<(), &'static str> {
    g.play_room_action(
        One,
        Action::Key {
            source: 1,
            target: 0,
        },
    )
}

#[test]
fn cast_each_door_at_its_cost_and_restore_both_names_when_the_room_leaves() {
    for (door, n, name) in [(Left, 1, "Bottomless Pool"), (Right, 5, "Locker Room")] {
        let mut g = game(
            player(&vec!["Island"; n], &["Bottomless Pool"]),
            player(&[], &["Boomerang"]),
        );
        let room = &g.player(One).hand[0];
        assert_eq!(room.printed_mana_value(), 6);
        assert!(room.is_named("Bottomless Pool") && room.is_named("Locker Room"));
        g.cast_room_door(CastFrom::Hand(0), door).unwrap();
        let spell = g.stack_cards().next().unwrap();
        assert_eq!(
            (spell.display_name(), spell.printed_mana_value()),
            (name, n as u32)
        );
        assert!(g.player(One).battlefield.iter().all(|b| b.tapped));
        g.resolve_stack().unwrap();
        let permanent = &g.player(One).battlefield[n];
        assert_eq!(permanent.card.display_name(), name);
        assert!(permanent.card.door_is_open(door));
        g.cast_without_paying(
            Two,
            0,
            Target::Creature {
                controller: One,
                id: permanent.id,
            },
        )
        .unwrap();
        g.resolve_stack().unwrap();
        assert_eq!(
            g.player(One).hand[0].display_name(),
            "Bottomless Pool // Locker Room"
        );
        assert_eq!(g.player(One).hand[0].printed_mana_value(), 6);
        assert!(!g.player(One).hand[0].door_is_open(door));
    }
}
#[test]
fn a_costly_door_cannot_be_cast_with_one_blue_mana_and_a_countered_door_is_closed() {
    let mut g = game(
        player(&["Island"], &["Bottomless Pool"]),
        player(&[], &["Counterspell"]),
    );
    assert!(g.cast_room_door(CastFrom::Hand(0), Right).is_err());
    assert!(g.stack_size() == 0 && !g.player(One).battlefield[0].tapped);
    g.cast_main(0, Target::None).unwrap();
    let target = g.stack_targets().next().unwrap().1;
    g.cast_without_paying(Two, 0, target).unwrap();
    g.resolve_stack().unwrap();
    let room = &g.player(One).graveyard[0];
    assert_eq!(room.printed_mana_value(), 6);
    assert!(!room.door_is_open(Left));
}

#[test]
fn a_room_put_into_play_has_no_name_or_mana_cost_and_unlocking_is_a_special_action() {
    let mut g = game(
        player(&["Island"], &["Bottomless Pool"]),
        player(&["Runeclaw Bear"], &["Stifle"]),
    );
    g.put_from_hand_onto_battlefield(One, 0).unwrap();
    let r = &g.player(One).battlefield[1].card;
    assert_eq!(
        (r.display_name(), r.printed_mana_value(), r.colors),
        ("", 0, 0)
    );
    assert_eq!(g.stack_size(), 0);
    let play = Action::Unlock {
        room: 1,
        door: Left,
    };
    g.phase = Phase::Combat;
    assert!(g.play_room_action(One, play).is_err());
    g.phase = Phase::Main1;
    assert!(g.play_room_action(Two, play).is_err());
    g.play_room_action(One, play).unwrap();
    assert!(g.player(One).battlefield[1].card.door_is_open(Left));
    assert_eq!(g.stack_size(), 1);
    let target = g.stack_targets().next().unwrap().1;
    g.cast_without_paying(Two, 0, target).unwrap();
    g.resolve_stack().unwrap();
    assert_eq!(g.player(Two).battlefield.len(), 1);
    assert!(g.play_room_action(One, play).is_err());
}

#[test]
fn keys_pay_on_activation_and_locking_an_open_door_never_fires_an_unlock_trigger() {
    let mut g = game(
        player(
            &[
                "Bottomless Pool",
                "Keys to the House",
                "Island",
                "Island",
                "Island",
            ],
            &[],
        ),
        player(&["Runeclaw Bear"], &["Stifle"]),
    );
    set(&mut g, &[Left, Right]);
    key(&mut g).unwrap();
    assert_eq!(g.player(One).graveyard[0].name, "Keys to the House");
    assert!(g.player(One).battlefield[1..].iter().all(|b| b.tapped));
    let mut stifled = g.clone();
    let target = stifled.stack_targets().next().unwrap().1;
    stifled.cast_without_paying(Two, 0, target).unwrap();
    stifled.resolve_stack().unwrap();
    assert!(stifled.player(One).battlefield[0].card.door_is_open(Left));
    g.resolve_door_choice(Left).unwrap();
    assert_eq!(g.stack_size(), 0);
    assert_eq!(
        g.player(One).battlefield[0].card.display_name(),
        "Locker Room"
    );
    assert_eq!(g.player(Two).battlefield.len(), 1);
}

#[test]
fn keys_search_for_a_basic_land_instantly_and_the_selected_card_is_revealed_in_hand() {
    let mut p = player(&["Keys to the House", "Island"], &[]);
    p.library = vec![card("Forest"), card("Grizzly Bears")];
    let mut g = game(p, Player::default());
    g.phase = Phase::Combat;
    g.activate_basic_land_search(One, 0).unwrap();
    assert_eq!(g.stack_size(), 1);
    assert!(g.resolve_hand_search(Some(0)).is_err());
    g.resolve_hand_search(Some(1)).unwrap();
    assert_eq!(g.player(One).hand[0].name, "Forest");
    assert_eq!(g.player(One).hand[0].seen_in_hand_by, Some((Two, g.turn)));
    assert_eq!(g.player(One).battlefield.len(), 1);
}

#[test]
fn keys_fizzle_if_the_target_room_changes_zones_and_returns() {
    let mut g = game(
        player(
            &[
                "Bottomless Pool",
                "Keys to the House",
                "Island",
                "Island",
                "Island",
            ],
            &[],
        ),
        player(&[], &["Boomerang"]),
    );
    key(&mut g).unwrap();
    g.cast_without_paying(
        Two,
        0,
        Target::Creature {
            controller: One,
            id: 0,
        },
    )
    .unwrap();
    g.resolve_top().unwrap();
    g.put_from_hand_onto_battlefield(One, 0).unwrap();
    g.resolve_door_choice(Left).unwrap();
    assert_eq!(
        g.player(One)
            .battlefield
            .last()
            .unwrap()
            .card
            .display_name(),
        ""
    );
    assert_eq!(g.stack_size(), 0);
}

#[test]
fn locker_room_counts_a_simultaneous_combat_damage_event_once() {
    for door in [Left, Right] {
        let mut p = player(&["Bottomless Pool", "Grizzly Bears", "Runeclaw Bear"], &[]);
        p.library.push(card("Island"));
        let mut g = game(p, Player::default());
        set(&mut g, &[door]);
        g.phase = Phase::Combat;
        g.combat(&[(1, None), (2, None)]).unwrap();
        g.resolve_stack().unwrap();
        assert_eq!(g.player(Two).life, 16);
        assert_eq!(g.player(One).hand.len(), usize::from(door == Right));
    }
}

#[test]
fn widows_walk_only_pumps_a_lone_attacker_and_deathtouch_expires_at_cleanup() {
    for declared in [vec![1], vec![1, 2]] {
        let p = player(&["Derelict Attic", "Grizzly Bears", "Runeclaw Bear"], &[]);
        let mut g = game(p, Player::default());
        set(&mut g, &[Right]);
        g.phase = Phase::Combat;
        g.declare_attackers(&declared, |_| true).unwrap();
        assert_eq!(g.stack_size(), usize::from(declared.len() == 1));
        g.resolve_stack().unwrap();
        let bear = &g.player(One).battlefield[1];
        assert_eq!(bear.has_deathtouch(), declared.len() == 1);
        assert_eq!(
            bear.power_toughness(),
            Some((if declared.len() == 1 { 3 } else { 2 }, 2))
        );
        g.phase = Phase::End;
        g.advance().unwrap();
        assert!(!g.player(One).battlefield[1].has_deathtouch());
    }
}

#[test]
fn glassworks_targets_only_an_enemy_creature_and_shattered_yard_only_triggers_on_its_controllers_turn()
 {
    let mut g = game(
        player(&["Glassworks", "Mountain", "Mountain", "Mountain"], &[]),
        player(&["Grizzly Bears"], &[]),
    );
    unlock(&mut g, Left).unwrap();
    g.resolve_stack().unwrap();
    assert_eq!(g.player(Two).graveyard[0].name, "Grizzly Bears");
    set(&mut g, &[Right]);
    g.phase = Phase::Main2;
    g.advance().unwrap();
    g.resolve_stack().unwrap();
    assert_eq!(g.player(Two).life, 19);
    g.advance().unwrap();
    g.phase = Phase::Main2;
    g.advance().unwrap();
    assert_eq!(g.stack_size(), 0);
}

#[test]
fn grand_entryway_creates_the_printed_token_and_rotunda_has_one_trigger_for_up_to_two_targets() {
    let mut g = game(
        player(
            &[
                "Grand Entryway",
                "Plains",
                "Plains",
                "Plains",
                "Plains",
                "Plains",
                "Runeclaw Bear",
            ],
            &[],
        ),
        player(&["Grizzly Bears"], &[]),
    );
    unlock(&mut g, Left).unwrap();
    g.resolve_stack().unwrap();
    let glimmer = g.player(One).battlefield.last().unwrap();
    assert!(
        glimmer.card.is_token
            && glimmer.card.has_type("Enchantment")
            && glimmer.card.has_type("Glimmer")
    );
    unlock(&mut g, Right).unwrap();
    assert_eq!(g.stack_size(), 1);
    let r = reference(One, 6);
    assert!(g.choose_door_targets(&[r, r]).is_err());
    let mut declined = g.clone();
    declined.choose_door_targets(&[]).unwrap();
    declined.resolve_stack().unwrap();
    assert_eq!(declined.player(One).battlefield[6].plus_one_counters, 0);
    g.choose_door_targets(&[r, reference(Two, 0)]).unwrap();
    g.resolve_stack().unwrap();
    assert_eq!(g.player(One).battlefield[6].plus_one_counters, 1);
    assert_eq!(g.player(Two).battlefield[0].plus_one_counters, 1);
}

#[test]
fn normal_main_phase_selects_a_payable_room_spell_and_bounces_the_opposing_creature() {
    let mut g = game(
        player(&["Island"], &["Bottomless Pool"]),
        player(&["Grizzly Bears"], &[]),
    );
    main_phase_with_limit(&mut g, Default::default(), 1).unwrap();
    assert_eq!(g.player(Two).hand[0].name, "Grizzly Bears");
    assert_eq!(
        g.player(One).battlefield[1].card.display_name(),
        "Bottomless Pool"
    );
}

#[test]
fn naming_the_left_door_still_allows_casting_the_right_door_for_free_or_for_mana() {
    let mut g = game(
        player(&["Island"; 5], &["Bottomless Pool"]),
        player(&[], &["Meddling Mage"]),
    );
    g.cast_without_paying(Two, 0, Target::None).unwrap();
    g.resolve_top_naming(Some(&card("Bottomless Pool")))
        .unwrap();
    assert!(g.cast_room_door(CastFrom::Hand(0), Left).is_err());
    assert!(
        g.cast_room_without_paying(One, 0, Left, Target::None)
            .is_err()
    );
    assert_eq!(
        g.player(One).hand[0].display_name(),
        "Bottomless Pool // Locker Room"
    );
    let mut explicit = g.clone();
    explicit
        .cast_room_without_paying(One, 0, Right, Target::None)
        .unwrap();
    let mut free = g.clone();
    free.cast_without_paying(One, 0, Target::None).unwrap();
    g.cast_main(0, Target::None).unwrap();
    for variant in [&g, &free, &explicit] {
        assert_eq!(
            variant.stack_cards().next().unwrap().display_name(),
            "Locker Room"
        );
    }
    let right_face = g.stack_cards().next().unwrap().clone();
    let mut discard = game(
        player(&[], &["Cabal Therapy"]),
        player(&[], &["Bottomless Pool", "Grizzly Bears"]),
    );
    discard
        .cast_without_paying(One, 0, Target::Player(Two))
        .unwrap();
    discard.resolve_top_naming(Some(&right_face)).unwrap();
    assert_eq!(discard.player(Two).hand[0].name, "Grizzly Bears");
    assert_eq!(
        discard.player(Two).graveyard[0].display_name(),
        "Bottomless Pool // Locker Room"
    );
}

#[test]
fn boomerang_can_bounce_a_land_under_either_players_control() {
    for seat in [One, Two] {
        let mut g = game(
            player(&["Island"], &["Boomerang"]),
            player(&["Plains"], &[]),
        );
        let id = g.player(seat).battlefield[0].card.game_id;
        g.cast_without_paying(
            One,
            0,
            Target::Creature {
                controller: seat,
                id: 0,
            },
        )
        .unwrap();
        g.resolve_stack().unwrap();
        assert_eq!(g.player(seat).hand.last().unwrap().game_id, id);
    }
}

#[test]
fn eerie_fires_on_entry_and_each_full_unlock_and_can_be_countered() {
    let mut p = player(
        &["Keys to the House", "Balemurk Leech"],
        &["Derelict Attic"],
    );
    for _ in 0..14 {
        p.put_in_play(card("Swamp"));
    }
    p.library = vec![card("Island"); 4];
    let mut g = game(p, player(&["Balemurk Leech"], &["Stifle"]));
    g.put_from_hand_onto_battlefield(One, 0).unwrap();
    let room = g.player(One).battlefield.last().unwrap().id;
    assert_eq!(g.stack_size(), 1);
    g.resolve_stack().unwrap();
    assert_eq!((g.player(One).life, g.player(Two).life), (20, 19));

    g.play_room_action(One, Action::Unlock { room, door: Left })
        .unwrap();
    assert_eq!(g.stack_size(), 1);
    g.resolve_stack().unwrap();
    assert_eq!((g.player(One).life, g.player(Two).life), (18, 19));
    g.play_room_action(One, Action::Unlock { room, door: Right })
        .unwrap();
    assert_eq!(g.stack_size(), 1);
    let target = g.stack_targets().next().unwrap().1;
    g.cast_without_paying(Two, 0, target).unwrap();
    g.resolve_stack().unwrap();
    assert_eq!(g.player(Two).life, 19);

    g.play_room_action(
        One,
        Action::Key {
            source: 0,
            target: room,
        },
    )
    .unwrap();
    g.resolve_door_choice(Right).unwrap();
    assert_eq!(g.stack_size(), 0);
    g.play_room_action(One, Action::Unlock { room, door: Right })
        .unwrap();
    g.resolve_stack().unwrap();
    assert_eq!(g.player(Two).life, 18);
}

#[test]
fn eerie_sees_the_glimmer_enchantment_token_and_resolves_each_hosts_effect() {
    let mut p = player(
        &[
            "Dashing Bloodsucker",
            "Cult Healer",
            "Gremlin Tamer",
            "Entity Tracker",
            "Plains",
            "Plains",
        ],
        &["Grand Entryway"],
    );
    p.library = vec![card("Plains"); 5];
    let mut g = game(p, Player::default());
    g.cast_room_door(CastFrom::Hand(0), Left).unwrap();
    g.resolve_stack().unwrap();
    let p = g.player(One);
    assert_eq!(p.hand.len(), 2);
    assert_eq!(
        p.battlefield
            .iter()
            .filter(|b| b.card.is_token && b.card.has_type("Gremlin"))
            .count(),
        2
    );
    assert_eq!(
        p.battlefield
            .iter()
            .filter(|b| b.card.is_token && b.card.has_type("Glimmer"))
            .count(),
        1
    );
    assert_eq!(p.battlefield[0].power_toughness(), Some((6, 5)));
    assert!(p.battlefield[0].lifelink_instances() > 0 && p.battlefield[1].lifelink_instances() > 0);
    g.phase = Phase::End;
    g.advance().unwrap();
    let p = g.player(One);
    assert_eq!(p.battlefield[0].power_toughness(), Some((2, 5)));
    assert_eq!(
        p.battlefield[0].lifelink_instances() + p.battlefield[1].lifelink_instances(),
        0
    );
}

#[test]
fn grove_search_costs_targets_and_owner_choices() {
    let mut p = player(&["Sterling Grove", "Worship"], &["Forest"]);
    p.library = vec![card("Forest"), card("Glorious Anthem"), card("Forest")];
    let mut g = game(p, player(&[], &["Disenchant"]));
    g.check_state_effects();
    let protected = Target::Creature {
        controller: One,
        id: 1,
    };
    assert!(g.cast_without_paying(Two, 0, protected).is_err());
    assert!(g.activate_sacrifice_tutor(One, 0).is_err());
    assert_eq!(g.player(One).battlefield.len(), 2);
    g.put_from_hand_onto_battlefield(One, 0).unwrap();
    g.activate_sacrifice_tutor(One, 0).unwrap();
    assert_eq!(g.player(One).graveyard[0].name, "Sterling Grove");
    assert!(!g.player(One).battlefield[0].has_shroud());
    assert!(g.resolve_library_tutor(&[0], None).is_err());
    assert!(g.resolve_library_tutor(&[1], Some(0)).is_err());
    assert_eq!(g.stack_size(), 1);
    let mut miss = g.clone();
    miss.resolve_library_tutor(&[], None).unwrap();
    assert_eq!(miss.player(One).library.len(), 3);
    g.resolve_library_tutor(&[1], None).unwrap();
    assert_eq!(
        g.player(One).library.last().unwrap().name,
        "Glorious Anthem"
    );
    g.cast_without_paying(Two, 0, protected).unwrap();
    g.resolve_top().unwrap();
    assert!(
        g.player(One)
            .battlefield
            .iter()
            .all(|body| body.card.is_land())
    );
}

#[test]
fn secret_arcade_applies_to_the_controller_across_zones_and_parlor_announces_targets() {
    let mut g = game(
        player(&["Bear Cub"], &["Secret Arcade", "Grizzly Bears"]),
        player(&["Silvercoat Lion"], &["Disenchant"]),
    );
    g.cast_room_without_paying(One, 0, Left, Target::None)
        .unwrap();
    g.resolve_top().unwrap();
    let room = reference(One, g.player(One).battlefield[1].id);
    assert!(g.player(One).battlefield[0].card.has_type("Enchantment"));
    assert!(!g.player(Two).battlefield[0].card.has_type("Enchantment"));
    g.set_unlocked_doors(room, &[Left, Right]).unwrap();
    g.cast_without_paying(One, 0, Target::None).unwrap();
    let spell = g.top_spell_id().unwrap();
    assert!(g.spell_on_stack(spell).unwrap().0.has_type("Enchantment"));
    assert!(
        g.choose_door_targets(&[reference(One, 0), reference(Two, 0)])
            .is_err()
    );
    g.choose_door_targets(&[reference(Two, 0)]).unwrap();
    let mut no_target = g.clone();
    no_target.choose_door_targets(&[]).unwrap();
    no_target.resolve_stack().unwrap();
    assert_eq!(no_target.player(One).battlefield[0].plus_one_counters, 0);
    g.cast_without_paying(
        Two,
        0,
        Target::Creature {
            controller: One,
            id: room.id,
        },
    )
    .unwrap();
    g.resolve_top().unwrap();
    assert!(!g.spell_on_stack(spell).unwrap().0.has_type("Enchantment"));
    assert!(!g.player(One).battlefield[0].card.has_type("Enchantment"));
    g.resolve_stack().unwrap();
    assert_eq!(g.player(Two).battlefield[0].plus_one_counters, 2);
    assert!(!g.player(One).battlefield[1].card.has_type("Enchantment"));
}

#[test]
fn a_tutor_with_a_granted_tap_ability_can_supply_mana_before_it_is_sacrificed() {
    let mut grove = card("Sterling Grove");
    grove.mana_ability = card("Forest").mana_production();
    let mut p = Player::default();
    p.put_in_play(grove);
    p.library.push(card("Worship"));
    let mut g = game(p, Player::default());
    g.activate_sacrifice_tutor(One, 0).unwrap();
    assert_eq!(g.player(One).graveyard[0].name, "Sterling Grove");
    assert!(g.player(One).mana_pool.is_empty());
    g.resolve_library_tutor(&[0], None).unwrap();
    assert_eq!(g.player(One).library.last().unwrap().name, "Worship");
}
