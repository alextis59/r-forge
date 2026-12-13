use forge_native::{
    catalog::Catalog,
    duel::parse_card,
    game::{
        Card, CastFrom, Game, Phase, Player,
        Seat::{One, Two},
        Target,
        depths::PermanentRef,
    },
};
use std::sync::OnceLock;

fn card(name: &str) -> Card<'static> {
    static CARDS: OnceLock<Catalog> = OnceLock::new();
    parse_card(
        CARDS
            .get_or_init(|| Catalog::installed().unwrap())
            .get(name)
            .unwrap(),
    )
    .unwrap()
}
fn player(board: &[&str], hand: &[&str]) -> Player<'static> {
    let mut p = Player::default();
    for name in board {
        p.put_in_play(card(name));
    }
    p.hand = hand.iter().map(|name| card(name)).collect();
    p
}
fn main2(p: Player<'static>, q: Player<'static>) -> Game<'static> {
    let mut g = Game::new([p, q]);
    g.phase = Phase::Main2;
    g
}

#[test]
fn manifesting_two_cards_preserves_identity_and_hides_their_printed_entry_abilities() {
    let mut p = player(
        &["Forest", "Island", "Island", "Island", "Island"],
        &["Ethereal Ambush"],
    );
    p.library = vec![card("Mox Diamond"), card("Island")];
    let mut g = main2(p, Player::default());
    let expected: Vec<_> = g
        .player(One)
        .library
        .iter()
        .rev()
        .map(|c| (c.name, c.game_id.unwrap()))
        .collect();
    assert_ne!(expected[0].1, expected[1].1);
    g.cast_main(0, Target::None).unwrap();
    g.resolve_top().unwrap();
    for (index, (name, physical)) in expected.into_iter().enumerate() {
        let body = &g.player(One).battlefield[5 + index];
        let id = body.id;
        let target = PermanentRef {
            controller: One,
            id,
        };
        assert!(body.card.is_manifested());
        assert_eq!(body.card.game_id, Some(physical));
        assert_eq!(g.morph_face(One, target).unwrap().name, name);
        assert!(g.morph_face(Two, target).is_none());
        assert!(g.unmanifest(One, id).is_err());
    }
    let id = g.player(One).battlefield[6].id;
    g.move_from_battlefield(One, id, forge_native::game::Destination::Hand)
        .unwrap();
    assert_eq!(g.player(One).hand[0].name, "Mox Diamond");
    assert!(!g.player(One).hand[0].is_manifested());
    assert_eq!(g.stack_size(), 0);
}

#[test]
fn revealing_a_manifested_creature_enables_its_graveyard_bonus_without_a_new_entry() {
    let mut p = player(&["Plains", "Plains", "Swamp", "Forest"], &["Soul Summons"]);
    p.library.push(card("Wight of the Reliquary"));
    p.graveyard.push(card("Hill Giant"));
    let mut g = main2(p, Player::default());
    g.cast_main(0, Target::None).unwrap();
    g.resolve_top().unwrap();
    let body = g.player(One).battlefield.last().unwrap();
    let (id, physical, visits) = (body.id, body.card.game_id, body.card.zone_changes);
    assert_eq!(body.power_toughness(), Some((2, 2)));
    g.unmanifest(One, id).unwrap();
    let body = g.player(One).battlefield.last().unwrap();
    assert_eq!(
        (body.id, body.card.game_id, body.card.zone_changes),
        (id, physical, visits)
    );
    assert_eq!(body.power_toughness(), Some((3, 3)));
    assert!(body.summoning_sick && body.card.keywords.vigilance);
}

#[test]
fn a_manifested_ripper_can_reveal_a_black_card_when_it_cannot_pay_its_mana_cost() {
    use forge_native::game::morph::Payment;
    let mut p = player(&["Plains", "Plains"], &["Soul Summons", "Doom Blade"]);
    p.library.push(card("Ruthless Ripper"));
    let mut g = main2(p, Player::default());
    g.cast_main(0, Target::None).unwrap();
    g.resolve_top().unwrap();
    let id = g.player(One).battlefield.last().unwrap().id;
    assert!(g.unmanifest(One, id).is_err());
    assert!(
        g.player(One)
            .battlefield
            .last()
            .unwrap()
            .card
            .is_manifested()
    );
    g.turn_face_up_paying(One, id, &Payment::Reveal(0)).unwrap();
    assert_eq!(g.stack_size(), 1);
    assert_eq!(g.player(Two).life, 20);
    g.resolve_top().unwrap();
    assert_eq!(g.player(Two).life, 18);
    assert!(g.player(One).hand[0].seen_in_hand_by.is_some());
}

#[test]
fn reality_shift_manifests_for_the_last_controller_and_exiles_to_the_owner() {
    let mut p = player(
        &["Swamp", "Island", "Island"],
        &["Reanimate", "Reality Shift"],
    );
    p.library.push(card("Ornithopter"));
    let mut q = player(&[], &[]);
    q.graveyard.push(card("Grizzly Bears"));
    q.library.push(card("Forest"));
    let mut g = main2(p, q);
    let target = Target::Graveyard {
        owner: Two,
        first: g.player(Two).graveyard[0].graveyard_id.unwrap(),
        second: None,
    };
    g.cast_main(0, target).unwrap();
    g.resolve_top().unwrap();
    let victim = g.player(One).battlefield.last().unwrap().id;
    g.cast_main(
        0,
        Target::Creature {
            controller: One,
            id: victim,
        },
    )
    .unwrap();
    g.resolve_top().unwrap();
    assert_eq!(g.player(Two).exile[0].name, "Grizzly Bears");
    assert_eq!(g.player(Two).library.len(), 1);
    let manifested = g.player(One).battlefield.last().unwrap();
    assert!(manifested.card.is_manifested());
    let target = PermanentRef {
        controller: One,
        id: manifested.id,
    };
    assert_eq!(g.morph_face(One, target).unwrap().name, "Ornithopter");
    assert!(g.morph_face(Two, target).is_none());
}
#[test]
fn a_face_down_spell_uses_creature_taxes_and_both_zones_hide_the_printed_characteristics() {
    let mut g = main2(
        player(&["Plains"; 3], &["Exalted Angel"]),
        player(&["Thorn of Amethyst"], &[]),
    );
    let source = CastFrom::Hand(0);
    let physical = g.player(One).hand[0].game_id;
    assert!(g.can_cast_morph(One, source));
    g.cast_morph(One, source).unwrap();
    let stack_id = g.top_spell_id().unwrap();
    assert_eq!(
        g.morph_spell_face(One, stack_id).unwrap().name,
        "Exalted Angel"
    );
    assert!(g.morph_spell_face(Two, stack_id).is_none());
    let masked = g.stack_cards().next().unwrap();
    assert!(masked.face_down && masked.no_mana_cost);
    assert_eq!(
        (
            masked.name,
            masked.types,
            masked.colors,
            masked.printed_mana_value()
        ),
        ("", "Creature", 0, 0)
    );
    assert!(!format!("{masked:?}").contains("Exalted Angel"));
    assert_eq!(masked.game_id, physical);
    g.resolve_top().unwrap();
    let body = &g.player(One).battlefield[3];
    let target = PermanentRef {
        controller: One,
        id: body.id,
    };
    assert_eq!(body.power_toughness(), Some((2, 2)));
    assert!(!body.card.keywords.flying);
    assert!(g.morph_face(Two, target).is_none());
    assert_eq!(g.morph_face(One, target).unwrap().game_id, physical);
    assert!(g.turn_face_up(One, target.id, None).is_err());
    assert!(g.player(One).battlefield[3].card.face_down);

    let mut taxed = main2(
        player(&["Plains"; 3], &["Exalted Angel"]),
        player(&["Sphere of Resistance"], &[]),
    );
    assert!(taxed.cast_morph(One, source).is_err());
    assert_eq!(taxed.stack_size(), 0);
    assert_eq!(taxed.player(One).hand[0].name, "Exalted Angel");
    assert!(taxed.player(One).battlefield.iter().all(|b| !b.tapped));
}

#[test]
fn copying_a_face_down_permanent_produces_a_face_up_nameless_creature() {
    let mut p = player(&["Island"; 4], &["Clone"]);
    p.put_in_play(card("Exalted Angel").face_down_morph().unwrap());
    let mut g = main2(p, player(&["Island"], &["Unsummon"]));
    let source = PermanentRef {
        controller: One,
        id: g.player(One).battlefield[4].id,
    };
    g.cast_main(0, Target::None).unwrap();
    g.resolve_clone(Some(source)).unwrap();
    let copy = &g.player(One).battlefield[5];
    assert_eq!(copy.power_toughness(), Some((2, 2)));
    assert_eq!(copy.card.name, "");
    assert!(!copy.card.face_down);
    let id = copy.id;
    assert!(g.turn_up_rule(One, id).is_none());
    g.cast_with_priority(
        Two,
        CastFrom::Hand(0),
        Target::Creature {
            controller: One,
            id,
        },
        0,
    )
    .unwrap();
    g.resolve_top().unwrap();
    assert_eq!(g.player(One).hand[0].name, "Clone");
    assert!(g.player(One).battlefield[4].card.face_down);
}

#[test]
fn a_reveal_cost_must_be_paid_before_the_life_loss_trigger_can_be_countered() {
    let mut p = player(&[], &["Island", "Doom Blade"]);
    p.put_in_play(card("Ruthless Ripper").face_down_morph().unwrap());
    let mut g = main2(p, player(&["Island"], &["Stifle"]));
    let id = g.player(One).battlefield[0].id;
    for wrong in [None, Some(0), Some(2)] {
        assert!(g.turn_face_up(One, id, wrong).is_err());
        assert_eq!(g.stack_size(), 0);
        assert!(g.player(One).battlefield[0].card.face_down);
    }
    g.turn_face_up_targeting(
        One,
        id,
        &forge_native::game::morph::Payment::Reveal(1),
        Some(One),
    )
    .unwrap();
    assert_eq!(g.player(One).hand.len(), 2);
    assert!(g.player(One).hand[1].seen_in_hand_by.is_some());
    assert_eq!(g.player(One).battlefield[0].card.name, "Ruthless Ripper");
    assert_eq!(g.player(One).life, 20);
    let target = g.stack_targets().next_back().unwrap().1;
    g.cast_with_priority(Two, CastFrom::Hand(0), target, 0)
        .unwrap();
    g.resolve_stack().unwrap();
    assert_eq!(g.player(One).life, 20);
    assert!(g.turn_face_up(One, id, Some(1)).is_err());
}

#[test]
fn a_face_down_land_is_a_creature_spell_and_turns_up_as_the_same_permanent() {
    let mut g = main2(
        player(&["Island"; 5], &["Zoetic Cavern"]),
        Player::default(),
    );
    let source = CastFrom::Hand(0);
    g.cast_morph(One, source).unwrap();
    g.resolve_top().unwrap();
    let id = g.player(One).battlefield[5].id;
    let physical = g.player(One).battlefield[5].card.game_id;
    assert!(g.player(One).battlefield[5].power_toughness().is_some());
    g.turn_face_up(One, id, None).unwrap();
    let land = &g.player(One).battlefield[5];
    assert_eq!((land.id, land.card.game_id), (id, physical));
    assert!(land.card.is_land());
    assert_eq!(land.power_toughness(), None);
    assert_eq!(g.stack_size(), 0);
}

fn hidden_game(
    name: &str,
    board: &[&str],
    hand: &[&str],
    q: Player<'static>,
) -> (Game<'static>, u64) {
    let mut p = player(board, hand);
    p.put_in_play(card(name).face_down_morph().unwrap());
    p.library = vec![card("Plains"), card("Forest")];
    let g = main2(p, q);
    let id = g.player(One).battlefield.last().unwrap().id;
    (g, id)
}

#[test]
fn fathom_seer_returns_two_distinct_islands_before_the_draw_trigger() {
    use forge_native::game::morph::Payment;
    let (mut g, id) = hidden_game(
        "Fathom Seer",
        &["Island", "Plains", "Island"],
        &[],
        Player::default(),
    );
    let lands: Vec<_> = g.player(One).battlefield.iter().map(|b| b.id).collect();
    assert_eq!(
        g.morph_face(
            One,
            PermanentRef {
                controller: One,
                id
            }
        )
        .unwrap()
        .game_id,
        g.player(One).battlefield[3].card.game_id
    );
    for invalid in [
        vec![lands[0]],
        vec![lands[0], lands[0]],
        vec![lands[0], lands[1]],
    ] {
        assert!(
            g.turn_face_up_paying(One, id, &Payment::Permanents(invalid))
                .is_err()
        );
        assert!(g.player(One).hand.is_empty());
    }
    g.turn_face_up_paying(One, id, &Payment::Permanents(vec![lands[0], lands[2]]))
        .unwrap();
    assert_eq!(
        g.player(One)
            .hand
            .iter()
            .map(|c| c.name)
            .collect::<Vec<_>>(),
        ["Island", "Island"]
    );
    assert_eq!(g.stack_size(), 1);
    assert_eq!(g.player(One).battlefield[1].card.name, "Fathom Seer");
    g.resolve_top().unwrap();
    assert_eq!(
        g.player(One)
            .hand
            .iter()
            .map(|c| c.name)
            .collect::<Vec<_>>(),
        ["Island", "Island", "Forest", "Plains"]
    );
}

#[test]
fn putrid_raptor_discards_a_zombie_and_zombie_cutthroat_can_pay_its_last_five_life() {
    use forge_native::game::morph::Payment;
    let (mut g, id) = hidden_game(
        "Putrid Raptor",
        &[],
        &["Mountain", "Scathe Zombies"],
        Player::default(),
    );
    assert!(
        g.turn_face_up_paying(One, id, &Payment::Discard(0))
            .is_err()
    );
    assert_eq!(g.player(One).hand.len(), 2);
    g.turn_face_up_paying(One, id, &Payment::Discard(1))
        .unwrap();
    assert_eq!(g.player(One).graveyard[0].name, "Scathe Zombies");
    assert_eq!(g.player(One).battlefield[0].power_toughness(), Some((4, 4)));
    for life in [4, 5] {
        let mut p = player(&[], &[]);
        p.life = life;
        p.put_in_play(card("Zombie Cutthroat").face_down_morph().unwrap());
        let mut g = main2(p, Player::default());
        let id = g.player(One).battlefield[0].id;
        let paid = g.turn_face_up_paying(One, id, &Payment::Life);
        if life == 4 {
            assert!(paid.is_err());
            assert!(g.player(One).battlefield[0].card.face_down);
            assert_eq!(g.player(One).life, 4);
        } else {
            paid.unwrap();
            assert_eq!(g.player(One).life, 0);
            assert_ne!(g.outcome, forge_native::game::Outcome::InProgress);
        }
    }
}

#[test]
fn bane_spends_x_once_and_all_creatures_shrink_when_its_trigger_resolves() {
    use forge_native::game::morph::Payment;
    let (mut g, id) = hidden_game(
        "Bane of the Living",
        &["Swamp", "Swamp", "Mountain", "Mountain", "Grizzly Bears"],
        &[],
        player(&["Grizzly Bears"], &[]),
    );
    assert!(g.turn_face_up_paying(One, id, &Payment::Mana(3)).is_err());
    assert!(g.player(One).battlefield.iter().all(|b| !b.tapped));
    g.turn_face_up_paying(One, id, &Payment::Mana(2)).unwrap();
    assert_eq!(g.player(Two).battlefield[0].power_toughness(), Some((2, 2)));
    g.resolve_top().unwrap();
    for who in [One, Two] {
        assert_eq!(g.player(who).graveyard[0].name, "Grizzly Bears");
    }
    assert_eq!(
        g.player(One).battlefield.last().unwrap().power_toughness(),
        Some((2, 1))
    );
}

#[test]
fn warbreak_trumpeter_pays_x_twice_and_creates_x_goblins_on_resolution() {
    use forge_native::game::morph::Payment;
    let (mut g, id) = hidden_game(
        "Warbreak Trumpeter",
        &["Mountain"; 5],
        &[],
        Player::default(),
    );
    assert!(g.turn_face_up_paying(One, id, &Payment::Mana(3)).is_err());
    g.turn_face_up_paying(One, id, &Payment::Mana(2)).unwrap();
    assert_eq!(
        g.player(One)
            .battlefield
            .iter()
            .filter(|b| b.tapped)
            .count(),
        5
    );
    assert_eq!(g.player(One).battlefield.len(), 6);
    g.resolve_top().unwrap();
    let tokens: Vec<_> = g
        .player(One)
        .battlefield
        .iter()
        .filter(|b| b.card.is_token)
        .collect();
    assert_eq!(tokens.len(), 2);
    assert!(
        tokens
            .iter()
            .all(|b| b.card.has_type("Goblin") && b.power_toughness() == Some((1, 1)))
    );
}

#[test]
fn skirk_volcanist_sacrifices_two_mountains_and_keeps_the_allocation_if_a_target_leaves() {
    use forge_native::game::morph::Payment;
    let (mut g, id) = hidden_game(
        "Skirk Volcanist",
        &["Mountain", "Mountain"],
        &[],
        player(&["Grizzly Bears", "Hill Giant", "Island"], &["Unsummon"]),
    );
    let mountains = Payment::Permanents(
        g.player(One).battlefield[..2]
            .iter()
            .map(|b| b.id)
            .collect(),
    );
    let creature = |i: usize| Target::Creature {
        controller: Two,
        id: g.player(Two).battlefield[i].id,
    };
    let (bear, giant) = (creature(0), creature(1));
    let invalid = vec![
        vec![],
        vec![(bear, 1)],
        vec![(bear, 3), (giant, 0)],
        vec![(bear, 1), (bear, 2)],
        vec![(Two.into(), 3)],
    ];
    for shares in invalid {
        assert!(
            g.turn_face_up_dividing_damage(One, id, &mountains, &shares)
                .is_err()
        );
        assert_eq!(g.player(One).battlefield.len(), 3);
    }
    g.turn_face_up_dividing_damage(One, id, &mountains, &[(bear, 2), (giant, 1)])
        .unwrap();
    assert_eq!(g.player(One).graveyard.len(), 2);
    assert_eq!(g.stack_size(), 1);
    g.cast_with_priority(Two, CastFrom::Hand(0), bear, 0)
        .unwrap();
    g.resolve_stack().unwrap();
    assert_eq!(g.player(Two).hand[0].name, "Grizzly Bears");
    assert_eq!(g.player(Two).battlefield[0].marked_damage(), 1);
}

#[test]
fn mystic_forge_checks_the_characteristics_of_the_proposed_face_down_spell() {
    for top in ["Exalted Angel", "Zoetic Cavern"] {
        let mut p = player(&["Plains"; 3], &[]);
        p.library.push(card(top));
        let mut denied = main2(p.clone(), Player::default());
        assert!(denied.cast_morph(One, CastFrom::LibraryTop).is_err());
        p.put_in_play(card("Mystic Forge"));
        let mut g = main2(p, Player::default());
        assert!(
            g.cast_from_x(CastFrom::LibraryTop, Target::None, 0)
                .is_err()
        );
        assert!(g.can_cast_morph(One, CastFrom::LibraryTop));
        g.cast_morph(One, CastFrom::LibraryTop).unwrap();
        assert!(g.player(One).library.is_empty());
        let id = g.top_spell_id().unwrap();
        assert_eq!(g.morph_spell_face(One, id).unwrap().name, top);
        assert!(g.morph_spell_face(Two, id).is_none());
        g.resolve_top().unwrap();
        assert_eq!(g.player(One).battlefield[4].power_toughness(), Some((2, 2)));
    }
}

#[test]
fn a_face_down_spell_left_on_the_stack_is_revealed_when_the_game_ends() {
    let mut p = player(&["Plains"; 3], &["Exalted Angel"]);
    p.life = 2;
    let mut g = main2(p, player(&["Mountain"], &["Shock"]));
    g.cast_morph(One, CastFrom::Hand(0)).unwrap();
    let id = g.top_spell_id().unwrap();
    assert!(g.morph_spell_face(Two, id).is_none());
    g.cast_with_priority(Two, CastFrom::Hand(0), One.into(), 0)
        .unwrap();
    g.resolve_top().unwrap();
    assert_eq!(g.outcome, forge_native::game::Outcome::Win(Two));
    assert_eq!(g.morph_spell_face(Two, id).unwrap().name, "Exalted Angel");
}

#[test]
fn spells_can_turn_permanents_down_and_up_without_paying_morph() {
    let mut g = main2(
        player(&[], &["Backslide", "Cyber Conversion", "Break Open"]),
        player(&["Grizzly Bears", "Ruthless Ripper"], &[]),
    );
    let bear = Target::Creature {
        controller: Two,
        id: 0,
    };
    let ripper = Target::Creature {
        controller: Two,
        id: 1,
    };
    assert!(g.cast_without_paying(One, 0, bear).is_err());
    assert!(g.cast_without_paying(One, 2, ripper).is_err());
    g.cast_without_paying(One, 0, ripper).unwrap();
    g.resolve_stack().unwrap();
    assert!(g.player(Two).battlefield[1].card.face_down);
    g.cast_without_paying(One, 0, bear).unwrap();
    g.resolve_stack().unwrap();
    let cyber = &g.player(Two).battlefield[0];
    assert!(cyber.card.has_type("Artifact") && cyber.card.has_type("Cyberman"));
    assert_eq!(cyber.power_toughness(), Some((2, 2)));
    g.cast_without_paying(One, 0, ripper).unwrap();
    g.resolve_top().unwrap();
    assert_eq!(g.stack_size(), 1);
    assert_eq!(g.player(Two).battlefield[1].card.name, "Ruthless Ripper");
    g.resolve_stack().unwrap();
    assert_eq!(g.player(One).life, 18);
}

#[test]
fn ixidron_turns_other_nontoken_creatures_face_down_and_counts_both_sides() {
    let mut p = player(&["Grizzly Bears", "Delver of Secrets"], &["Ixidron"]);
    let mut token = card("Grizzly Bears");
    token.is_token = true;
    p.put_in_play(token);
    let mut g = main2(p, player(&["Ruthless Ripper"], &[]));
    g.resolve_stack().unwrap();
    g.cast_without_paying(One, 0, Target::None).unwrap();
    g.resolve_stack().unwrap();
    let p = g.player(One);
    assert!(
        p.battlefield[0].card.face_down
            && !p.battlefield[1].card.face_down
            && !p.battlefield[2].card.face_down
    );
    assert!(g.player(Two).battlefield[0].card.face_down);
    assert_eq!(p.battlefield[3].power_toughness(), Some((2, 2)));
    assert!(g.turn_permanent_face_up(PermanentRef {
        controller: Two,
        id: 0
    }));
    assert_eq!(g.player(One).battlefield[3].power_toughness(), Some((1, 1)));
    assert!(g.turn_permanent_face_up(PermanentRef {
        controller: One,
        id: 0
    }));
    assert_eq!(g.player(One).graveyard.last().unwrap().name, "Ixidron");
}

#[test]
fn break_open_reveals_a_manifested_instant_and_leaves_it_face_down() {
    use forge_native::game::{GameLogEntry, GameLogVerbosity};
    let mut p = player(&[], &["Ethereal Ambush"]);
    p.library = vec![card("Mountain"), card("Lightning Bolt")];
    let mut g = main2(p, player(&[], &["Break Open"]));
    g.cast_without_paying(One, 0, Target::None).unwrap();
    g.resolve_stack().unwrap();
    g.cast_without_paying(
        Two,
        0,
        Target::Creature {
            controller: One,
            id: 0,
        },
    )
    .unwrap();
    g.resolve_stack().unwrap();
    assert!(g.player(One).battlefield[0].card.face_down);
    assert!(
        g.game_log(GameLogVerbosity::High).any(
            |e| matches!(e, GameLogEntry::Revealed{player:One,name} if name=="Lightning Bolt")
        )
    );
}

#[test]
fn showstopping_surprise_turns_the_source_up_before_damage_and_waits_to_stack_its_trigger() {
    let mut p = player(&["Grizzly Bears"], &["Showstopping Surprise"]);
    p.put_in_play(card("Ruthless Ripper").face_down_morph().unwrap());
    let mut g = main2(p, player(&["Colossal Dreadmaw"], &[]));
    g.cast_without_paying(
        One,
        0,
        Target::Creature {
            controller: One,
            id: 1,
        },
    )
    .unwrap();
    g.resolve_top().unwrap();
    assert_eq!(g.player(One).battlefield[0].card.name, "Ruthless Ripper");
    assert!(
        g.player(One)
            .graveyard
            .iter()
            .any(|c| c.name == "Grizzly Bears")
    );
    assert!(g.player(Two).battlefield.is_empty());
    assert_eq!(g.player(Two).life, 20);
    assert_eq!(g.stack_size(), 1);
    g.resolve_stack().unwrap();
    assert_eq!(g.player(Two).life, 18);
}

#[test]
fn ixidor_buffs_both_players_face_down_creatures_and_its_ability_pays_no_morph_cost() {
    use forge_native::game::board_ability::{Play, Targets};
    let mut p = player(
        &["Ixidor, Reality Sculptor", "Island", "Island", "Island"],
        &[],
    );
    p.put_in_play(card("Ruthless Ripper").face_down_morph().unwrap());
    let mut q = Player::default();
    q.put_in_play(card("Exalted Angel").face_down_morph().unwrap());
    let mut g = main2(p, q);
    assert_eq!(g.player(One).battlefield[4].power_toughness(), Some((3, 3)));
    assert_eq!(g.player(Two).battlefield[0].power_toughness(), Some((3, 3)));
    let activate = |target| Play {
        source: PermanentRef {
            controller: One,
            id: 0,
        },
        ability: 0,
        targets: Targets::One(target),
    };
    assert!(
        g.activate_board_ability(activate(PermanentRef {
            controller: One,
            id: 0
        }))
        .is_err()
    );
    g.activate_board_ability(activate(PermanentRef {
        controller: One,
        id: 4,
    }))
    .unwrap();
    assert_eq!(g.player(One).battlefield[4].power_toughness(), Some((3, 3)));
    g.resolve_stack().unwrap();
    assert_eq!(g.player(One).battlefield[4].power_toughness(), Some((1, 1)));
    assert_eq!(g.player(Two).life, 18);
    assert_eq!(g.player(Two).battlefield[0].power_toughness(), Some((3, 3)));
}
