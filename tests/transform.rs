use forge_native::{
    catalog::Catalog,
    duel::parse_card,
    game::{
        Card, CastFrom, Destination, Game, Phase, Player,
        Seat::{One, Two},
        SimulationKind, Target,
        board_ability::{Play, Targets},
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

fn activate(g: &mut Game, source: u64, targets: Targets) -> Result<(), &'static str> {
    g.activate_board_ability(Play {
        source: PermanentRef {
            controller: One,
            id: source,
        },
        ability: 0,
        targets,
    })
}

#[test]
fn two_activations_only_transform_the_same_battlefield_visit_once() {
    let mut p = Player::default();
    p.put_in_play(card("Thraben Gargoyle"));
    let body = &mut p.battlefield[0];
    body.plus_one_counters = 1;
    body.tapped = true;
    let id = body.id;
    for _ in 0..12 {
        p.put_in_play(card("Plains"));
    }
    let mut g = Game::new([p, Player::default()]);
    g.phase = Phase::Combat;
    let physical = g.player(One).battlefield[0].card.game_id.unwrap();
    let visit = g.card_by_id(physical).unwrap().zone_changes;
    for _ in 0..2 {
        activate(&mut g, id, Targets::All).unwrap();
    }
    let mut left = g.simulation_copy(SimulationKind::Standard, true);
    left.move_from_battlefield(One, id, Destination::Hand)
        .unwrap();
    left.resolve_stack().unwrap();
    assert_eq!(left.player(One).hand[0].name, "Thraben Gargoyle");
    g.resolve_stack().unwrap();
    let body = &g.player(One).battlefield[0];
    assert_eq!(body.card.name, "Stonewing Antagonizer");
    let copy = g.simulation_copy(SimulationKind::Standard, true);
    let simulated = copy.card_by_id(physical).unwrap();
    assert_eq!(simulated.name, "Stonewing Antagonizer");
    assert!(body.card.is_transformed() && !simulated.is_transformed());
    assert_eq!(body.power_toughness(), Some((5, 3)));
    assert!(body.tapped && body.keywords().flying && !body.keywords().defender);
    assert_eq!(
        (
            body.card.game_id,
            body.card.zone_changes,
            body.card.printed_mana_value()
        ),
        (Some(physical), visit, 1)
    );
    g.move_from_battlefield(One, id, Destination::Hand).unwrap();
    assert_eq!(g.player(One).hand[0].name, "Thraben Gargoyle");
    assert_eq!(g.player(One).hand[0].game_id, Some(physical));
}

#[test]
fn phyrexian_transform_respects_sorcery_timing_and_can_use_life() {
    let mut p = Player::default();
    p.put_in_play(card("Tarkir Duneshaper"));
    let id = p.battlefield[0].id;
    for _ in 0..4 {
        p.put_in_play(card("Mountain"));
    }
    let mut g = Game::new([p, Player::default()]);
    g.phase = Phase::Combat;
    assert!(activate(&mut g, id, Targets::All).is_err());
    g.phase = Phase::Main1;
    activate(&mut g, id, Targets::All).unwrap();
    assert_eq!(g.player(One).life, 18);
    g.resolve_stack().unwrap();
    let dog = &g.player(One).battlefield[0];
    assert_eq!(dog.card.name, "Burnished Dunestomper");
    assert!(dog.keywords().trample);
    assert_eq!(dog.card.colors, 17);
}

#[test]
fn temporary_copies_use_legal_choices_at_resolution_and_keep_the_original_clone() {
    let mut p = Player::default();
    p.put_in_play(card("Grizzly Bears"));
    p.hand = vec![card("Clone"), card("Cytoshape"), card("Cytoshape")];
    let mut q = Player::default();
    q.put_in_play(card("Kalonian Behemoth"));
    q.put_in_play(card("Kiki-Jiki, Mirror Breaker"));
    q.put_in_play(card("Elite Vanguard"));
    let mut g = Game::new([p, q]);
    g.phase = Phase::Main1;
    let body = |g: &Game, controller, index: usize| PermanentRef {
        controller,
        id: g.player(controller).battlefield[index].id,
    };
    let bears = body(&g, One, 0);
    let shrouded = body(&g, Two, 0);
    let legend = body(&g, Two, 1);
    let vanguard = body(&g, Two, 2);
    g.cast_without_paying(One, 0, Target::None).unwrap();
    g.resolve_clone(Some(bears)).unwrap();
    let host = body(&g, One, 1);
    let physical = g.player(One).battlefield[1].card.game_id.unwrap();
    let visit = g.card_by_id(physical).unwrap().zone_changes;
    assert!(g.cast_without_paying(One, 0, shrouded.target()).is_err());
    g.cast_without_paying(One, 0, host.target()).unwrap();
    assert!(g.resolve_clone(Some(legend)).is_err());
    assert!(g.resolve_clone(None).is_err());
    assert_eq!(g.stack_size(), 1);
    g.resolve_clone(Some(shrouded)).unwrap();
    assert_eq!(g.card_by_id(physical).unwrap().name, "Kalonian Behemoth");
    // The chosen creature can have shroud. The recipient acquires it only after resolution.
    let mut bounced = g.clone();
    bounced
        .move_from_battlefield(One, host.id, Destination::Hand)
        .unwrap();
    assert!(
        bounced
            .player(One)
            .hand
            .iter()
            .any(|c| c.name == "Clone" && c.game_id == Some(physical))
    );
    g.cast_without_paying(One, 0, legend.target()).unwrap();
    g.resolve_clone(Some(vanguard)).unwrap();
    g.phase = Phase::End;
    g.advance().unwrap();
    let clone = &g.player(One).battlefield[1];
    assert!(clone.is_cloned());
    assert_eq!(
        (
            clone.card.name,
            clone.card.zone_changes,
            clone.physical_card().name
        ),
        ("Grizzly Bears", visit, "Clone")
    );
    assert_eq!(
        g.player(Two).battlefield[1].card.name,
        "Kiki-Jiki, Mirror Breaker"
    );
}

#[test]
fn overlapping_temporary_copies_restore_the_physical_card_once_and_fizzle_on_departure() {
    let mut p = Player::default();
    for name in ["Elite Vanguard", "Hill Giant", "Grizzly Bears"] {
        p.put_in_play(card(name));
    }
    p.hand = vec![card("Cytoshape"); 3];
    let mut g = Game::new([p, Player::default()]);
    g.phase = Phase::Main1;
    let refs: Vec<_> = g
        .player(One)
        .battlefield
        .iter()
        .map(|b| PermanentRef {
            controller: One,
            id: b.id,
        })
        .collect();
    for i in [1, 2] {
        g.cast_without_paying(One, 0, refs[0].target()).unwrap();
        g.resolve_clone(Some(refs[i])).unwrap();
        assert_eq!(
            g.player(One).battlefield[0].card.name,
            g.player(One).battlefield[i].card.name
        );
    }
    let mut end = g.clone();
    end.phase = Phase::End;
    end.advance().unwrap();
    assert_eq!(end.player(One).battlefield[0].card.name, "Elite Vanguard");
    assert!(!end.player(One).battlefield[0].is_cloned());
    g.cast_without_paying(One, 0, refs[0].target()).unwrap();
    g.move_from_battlefield(One, refs[0].id, Destination::Hand)
        .unwrap();
    g.resolve_clone(None).unwrap();
    assert_eq!(g.player(One).hand[0].name, "Elite Vanguard");
    assert_eq!(
        g.player(One)
            .graveyard
            .iter()
            .filter(|c| c.name == "Cytoshape")
            .count(),
        3
    );
}

#[test]
fn temporary_copy_stays_beneath_face_down_characteristics_and_expires_after_turning_face_up() {
    let mut p = Player::default();
    p.put_in_play(card("Exalted Angel").face_down_morph().unwrap());
    p.put_in_play(card("Zombie Cutthroat"));
    p.hand.push(card("Cytoshape"));
    let mut game = Game::new([p, Player::default()]);
    game.phase = Phase::Main1;
    let target = PermanentRef {
        controller: One,
        id: game.player(One).battlefield[0].id,
    };
    let source = PermanentRef {
        controller: One,
        id: game.player(One).battlefield[1].id,
    };
    game.cast_without_paying(One, 0, target).unwrap();
    game.resolve_clone(Some(source)).unwrap();
    let mask = &game.player(One).battlefield[0];
    assert!(mask.card.face_down && mask.is_cloned());
    assert_eq!(mask.power_toughness(), Some((2, 2)));
    assert!(game.morph_face(Two, target).is_none());
    let mut bounced = game.clone();
    bounced
        .move_from_battlefield(One, target.id, Destination::Hand)
        .unwrap();
    assert_eq!(bounced.player(One).hand[0].name, "Exalted Angel");
    game.turn_face_up_paying(One, target.id, &forge_native::game::morph::Payment::Life)
        .unwrap();
    let now = &game.player(One).battlefield[0];
    assert!(now.is_cloned() && !now.card.face_down);
    assert_eq!(now.card.name, "Zombie Cutthroat");
    game.phase = Phase::End;
    game.advance().unwrap();
    let restored = &game.player(One).battlefield[0];
    assert!(!restored.card.face_down && !restored.is_cloned());
    assert_eq!(restored.card.name, "Exalted Angel");
}

#[test]
fn sarkhans_emblem_has_separate_counterable_draw_and_discard_triggers() {
    use forge_native::game::loyalty::{self, Cost};
    let mut p = Player::default();
    p.put_in_play(card("Sarkhan, the Dragonspeaker"));
    p.battlefield[0].loyalty_counters = 6;
    p.hand.push(card("Mountain"));
    p.library = vec![card("Mountain"); 6];
    let mut q = Player::default();
    q.hand.push(card("Stifle"));
    q.put_in_play(card("Island"));
    let mut g = Game::new([p, q]);
    g.phase = Phase::Main2;
    let host = &g.player(One).battlefield[0];
    g.activate_loyalty(
        One,
        loyalty::Play {
            source: host.id,
            ability: host
                .card
                .loyalty_abilities
                .iter()
                .position(|a| a.cost == Cost::Remove(6))
                .unwrap(),
            x: 0,
            targets: loyalty::Targets::None,
        },
    )
    .unwrap();
    g.resolve_stack().unwrap();
    assert_eq!(g.player(One).command_zone.len(), 1);
    g.advance().unwrap();
    assert_eq!(g.stack_size(), 1);
    let mut countered = g.clone();
    let trigger = countered.abilities_on_stack().next().unwrap();
    countered
        .cast_with_priority(Two, CastFrom::Hand(0), Target::Ability(trigger.id), 0)
        .unwrap();
    countered.resolve_stack().unwrap();
    assert_eq!(countered.player(One).hand.len(), 1);
    g.resolve_stack().unwrap();
    assert!(g.player(One).hand.is_empty());
    g.phase = Phase::Upkeep;
    g.turn = 3;
    g.advance().unwrap();
    assert_eq!((g.player(One).hand.len(), g.stack_size()), (1, 1));
    g.resolve_stack().unwrap();
    assert_eq!(g.player(One).hand.len(), 3);
}

#[test]
fn moonmist_transforms_humans_on_both_sides_and_checks_each_damage_source() {
    let mut p = Player::default();
    let mut q = Player::default();
    for (player, names) in [
        (
            &mut p,
            &[
                "Kruin Outlaw",
                "Hill Giant",
                "Elite Vanguard",
                "Watchwolf",
                "Forest",
                "Forest",
                "Mountain",
            ][..],
        ),
        (&mut q, &["Reckless Waif", "Watchwolf", "Hill Giant"][..]),
    ] {
        for &name in names {
            player.put_in_play(card(name));
        }
        for body in &mut player.battlefield {
            body.summoning_sick = false;
        }
    }
    p.hand = vec![card("Moonmist"), card("Shock")];
    let mut g = Game::new([p, q]);
    g.phase = Phase::Main1;
    g.cast_main(0, Target::None).unwrap();
    g.resolve_stack().unwrap();
    assert_eq!(
        g.player(One).battlefield[0].card.name,
        "Terror of Kruin Pass"
    );
    assert_eq!(g.player(Two).battlefield[0].card.name, "Merciless Predator");
    assert_eq!(g.player(One).battlefield[2].card.name, "Elite Vanguard");
    g.cast_main(0, Target::Player(Two)).unwrap();
    g.resolve_stack().unwrap();
    let mut cleanup = g.clone();
    cleanup.phase = Phase::End;
    cleanup.advance().unwrap();
    assert!(cleanup.player(One).command_zone.is_empty());
    g.phase = Phase::Combat;
    let mut unpreventable = g.clone();
    unpreventable.add_card_to_zone(
        Two,
        forge_native::game::card_identity::PlayerZone::Battlefield,
        card("Everlasting Torment"),
    );
    unpreventable.combat(&[(2, None)]).unwrap();
    assert_eq!(unpreventable.player(Two).life, 16);
    g.combat(&[(1, Some(1)), (2, None), (3, Some(2))]).unwrap();
    assert_eq!(g.player(Two).life, 18);
    // Both Wolves deal lethal damage to opposing Giants. Neither Giant deals damage back.
    for seat in [One, Two] {
        assert!(
            g.player(seat)
                .graveyard
                .iter()
                .any(|c| c.name == "Hill Giant")
        );
        let wolf = g
            .player(seat)
            .battlefield
            .iter()
            .find(|b| b.card.name == "Watchwolf")
            .unwrap();
        assert_eq!(wolf.marked_damage(), 0);
    }
}

#[test]
fn werewolves_count_last_turns_spells_separately_for_each_player() {
    use forge_native::game::card_identity::PlayerZone;
    let mut p = Player::default();
    let mut q = Player::default();
    for seat in [&mut p, &mut q] {
        for _ in 0..2 {
            seat.put_in_play(card("Mountain"));
        }
    }
    p.hand = vec![card("Shock"), card("Shock"), card("Shock")];
    q.hand.push(card("Shock"));
    let mut game = Game::new([p, q]);
    let waif = game.add_card_to_zone(One, PlayerZone::Battlefield, card("Reckless Waif"));
    let outlaw = game.add_card_to_zone(One, PlayerZone::Battlefield, card("Kruin Outlaw"));
    game.phase = Phase::End;
    game.advance().unwrap();
    assert_eq!(game.stack_size(), 2);
    game.resolve_stack().unwrap();
    assert_eq!(game.card_by_id(waif).unwrap().name, "Merciless Predator");
    assert_eq!(
        game.card_by_id(outlaw).unwrap().name,
        "Terror of Kruin Pass"
    );
    assert!(
        game.player(One)
            .battlefield
            .iter()
            .filter(|b| b.card.has_type("Werewolf"))
            .all(|b| b.keywords().menace)
    );
    game.phase = Phase::Main1;
    for seat in [One, Two] {
        game.cast_with_priority(seat, CastFrom::Hand(0), Target::Player(seat.opponent()), 0)
            .unwrap();
        game.resolve_stack().unwrap();
    }
    game.phase = Phase::End;
    game.advance().unwrap();
    assert_eq!(game.stack_size(), 0);
    assert!(game.card_by_id(outlaw).unwrap().is_transformed());
    game.phase = Phase::Main1;
    for _ in 0..2 {
        game.cast_with_priority(One, CastFrom::Hand(0), Target::Player(Two), 0)
            .unwrap();
        game.resolve_stack().unwrap();
    }
    game.phase = Phase::End;
    game.advance().unwrap();
    assert_eq!(game.stack_size(), 2);
    game.resolve_stack().unwrap();
    assert_eq!(game.card_by_id(waif).unwrap().name, "Reckless Waif");
    assert_eq!(game.card_by_id(outlaw).unwrap().name, "Kruin Outlaw");
}

#[test]
fn fables_chapters_create_loot_and_return_the_same_card_on_a_new_visit() {
    let mut p = Player::default();
    for _ in 0..3 {
        p.put_in_play(card("Mountain"));
    }
    p.hand = vec![
        card("Fable of the Mirror-Breaker"),
        card("Island"),
        card("Forest"),
    ];
    p.library = vec![card("Hill Giant"), card("Llanowar Elves")];
    let mut q = Player::default();
    q.hand.push(card("Stifle"));
    q.put_in_play(card("Island"));
    let mut g = Game::new([p, q]);
    g.phase = Phase::Main1;
    g.cast_main(0, Target::None).unwrap();
    g.resolve_top().unwrap();
    let saga = g.player(One).battlefield.last().unwrap();
    assert_eq!(
        (saga.card.name, saga.lore_counters, g.stack_size()),
        ("Fable of the Mirror-Breaker", 1, 1)
    );
    let physical = saga.card.game_id.unwrap();
    let visit = saga.card.zone_changes;
    g.resolve_stack().unwrap();
    assert_eq!(
        g.player(One).battlefield.last().unwrap().card.name,
        "Goblin Shaman Token"
    );
    g.phase = Phase::Draw;
    g.advance().unwrap();
    assert!(g.resolve_top_choosing_discards(|_, _| vec![0, 0]).is_err());
    assert_eq!(g.stack_size(), 1);
    g.resolve_top_choosing_discards(|hand, n| {
        assert_eq!((hand.len(), n), (2, 2));
        vec![0, 1]
    })
    .unwrap();
    assert_eq!(
        g.player(One)
            .hand
            .iter()
            .map(|c| c.name)
            .collect::<Vec<_>>(),
        ["Llanowar Elves", "Hill Giant"]
    );
    g.phase = Phase::Draw;
    g.advance().unwrap();
    let mut denied = g.simulation_copy(SimulationKind::Standard, true);
    let trigger = denied.abilities_on_stack().next().unwrap();
    denied
        .cast_with_priority(Two, CastFrom::Hand(0), Target::Ability(trigger.id), 0)
        .unwrap();
    denied.resolve_stack().unwrap();
    assert!(
        denied
            .player(One)
            .graveyard
            .iter()
            .any(|c| c.game_id == Some(physical) && !c.is_transformed())
    );
    g.resolve_stack().unwrap();
    let reflection = g
        .player(One)
        .battlefield
        .iter()
        .find(|b| b.card.game_id == Some(physical))
        .unwrap();
    assert_eq!(reflection.card.name, "Reflection of Kiki-Jiki");
    assert_eq!(reflection.lore_counters, 0);
    assert!(reflection.card.zone_changes > visit && reflection.summoning_sick);
    assert_eq!(reflection.card.printed_mana_value(), 3);
}

#[test]
fn token_copies_keep_both_faces_and_haste_and_share_a_counterable_end_step_trigger() {
    let mut p = Player::default();
    for name in [
        "Kiki-Jiki, Mirror Breaker",
        "Thraben Gargoyle",
        "Parallel Lives",
    ] {
        p.put_in_play(card(name));
    }
    let kiki = p.battlefield[0].id;
    let gargoyle = PermanentRef {
        controller: One,
        id: p.battlefield[1].id,
    };
    let mut q = Player::default();
    q.hand.push(card("Stifle"));
    q.put_in_play(card("Island"));
    let mut g = Game::new([p, q]);
    g.phase = Phase::Main2;
    assert!(g.transform_permanent(gargoyle));
    assert!(
        activate(
            &mut g,
            kiki,
            Targets::One(PermanentRef {
                controller: One,
                id: kiki
            })
        )
        .is_err()
    );
    activate(&mut g, kiki, Targets::One(gargoyle)).unwrap();
    g.resolve_stack().unwrap();
    let tokens: Vec<_> = g
        .player(One)
        .battlefield
        .iter()
        .filter(|b| b.card.is_token)
        .map(|b| (b.id, b.card.game_id.unwrap()))
        .collect();
    assert_eq!(tokens.len(), 2);
    assert_ne!(tokens[0].1, tokens[1].1);
    let mut sim = g.simulation_copy(SimulationKind::Standard, true);
    for &(id, physical) in &tokens {
        let token = sim.card_by_id(physical).unwrap();
        assert_eq!(token.name, "Stonewing Antagonizer");
        assert_eq!(token.printed_mana_value(), 0);
        assert_eq!(token.other_face().unwrap().name, "Thraben Gargoyle");
        assert!(token.is_token && token.keywords.haste && token.is_transformed());
        assert!(sim.transform_permanent(PermanentRef {
            controller: One,
            id
        }));
        assert!(sim.card_by_id(physical).unwrap().keywords.haste);
    }
    assert!(
        g.player(One)
            .battlefield
            .iter()
            .filter(|b| b.card.is_token)
            .all(|b| b.card.is_transformed())
    );
    g.advance().unwrap();
    assert_eq!(g.stack_size(), 1);
    let trigger = g.abilities_on_stack().next().unwrap();
    g.cast_with_priority(Two, CastFrom::Hand(0), Target::Ability(trigger.id), 0)
        .unwrap();
    g.resolve_stack().unwrap();
    assert_eq!(
        g.player(One)
            .battlefield
            .iter()
            .filter(|b| b.card.is_token)
            .count(),
        2
    );
    sim.advance().unwrap();
    sim.resolve_stack().unwrap();
    assert!(!sim.player(One).battlefield.iter().any(|b| b.card.is_token));
}

#[test]
fn a_saga_waits_for_its_earlier_chapters_after_proliferate_and_stifle() {
    use forge_native::game::{CounterRecipient, card_identity::PlayerZone};
    let mut p = Player::default();
    p.put_in_play(card("Doubling Season"));
    for _ in 0..7 {
        p.put_in_play(card("Plains"));
    }
    p.hand.push(card("History of Benalia"));
    let mut q = Player::default();
    q.hand.push(card("Stifle"));
    q.put_in_play(card("Island"));
    let mut game = Game::new([p, q]);
    game.phase = Phase::Main1;
    game.cast_main(0, Target::None).unwrap();
    game.resolve_top().unwrap();
    let history = game.player(One).battlefield.last().unwrap();
    let id = history.id;
    assert_eq!((history.lore_counters, game.stack_size()), (2, 2));
    game.add_card_to_zone(One, PlayerZone::Battlefield, card("Karn's Bastion"));
    let bastion = game.player(One).battlefield.last().unwrap().id;
    game.activate_proliferate(One, bastion).unwrap();
    game.resolve_proliferate_selection(&[CounterRecipient::Permanent {
        controller: One,
        id,
    }])
    .unwrap();
    assert_eq!(game.stack_size(), 3);
    assert_eq!(
        game.player(One)
            .battlefield
            .iter()
            .find(|b| b.id == id)
            .unwrap()
            .lore_counters,
        4
    );
    let last_chapter = game.abilities_on_stack().next_back().unwrap();
    game.cast_with_priority(Two, CastFrom::Hand(0), Target::Ability(last_chapter.id), 0)
        .unwrap();
    game.resolve_top().unwrap();
    game.resolve_top().unwrap();
    assert_eq!(game.stack_size(), 1);
    assert!(game.player(One).battlefield.iter().any(|b| b.id == id));
    game.resolve_stack().unwrap();
    assert_eq!(game.player(One).graveyard[0].name, "History of Benalia");
    let knights: Vec<_> = game
        .player(One)
        .battlefield
        .iter()
        .filter(|b| b.card.has_type("Knight"))
        .collect();
    assert_eq!(knights.len(), 4);
    assert!(knights.iter().all(|b| b.power_toughness() == Some((2, 2))));
}

#[test]
fn delver_peeks_at_resolution_and_only_reveals_when_chosen() {
    fn upkeep(top: &str) -> Game<'static> {
        let mut p = Player::default();
        p.put_in_play(card("Delver of Secrets"));
        p.library = vec![card("Island"), card(top)];
        let mut q = Player::default();
        q.hand.push(card("Stifle"));
        Game::new([p, q])
    }
    let body = PermanentRef {
        controller: One,
        id: 0,
    };
    for top in ["Lightning Bolt", "Ponder", "Forest"] {
        let g = upkeep(top);
        assert_eq!(g.stack_size(), 1);
        let mut private = g.clone();
        assert!(
            private
                .resolve_peek_with(Two, |_| panic!("opponent saw the card"))
                .is_err()
        );
        private
            .resolve_peek_with(One, |c| {
                assert_eq!(c.name, top);
                false
            })
            .unwrap();
        assert_eq!(private.stack_size(), 0);
        assert!(private.known_library_top(One, Two).is_none());
        for reveal in [Some(false), Some(true), None] {
            let mut copy = g.clone();
            if let Some(reveal) = reveal {
                copy.resolve_peek_reveal(reveal).unwrap()
            } else {
                copy.resolve_stack().unwrap()
            }
            let showed = reveal.unwrap_or(top != "Forest");
            assert_eq!(copy.known_library_top(One, One).unwrap().name, top);
            assert_eq!(
                copy.known_library_top(One, Two).map(|c| c.name),
                showed.then_some(top)
            );
            assert_eq!(
                copy.player(One).battlefield[0].card.is_transformed(),
                showed && top != "Forest"
            );
            assert_eq!(copy.player(One).library.len(), 2);
            copy.shuffle_library(One);
            assert!(copy.known_library_top(One, One).is_none());
        }
        let mut lost = g.clone();
        lost.move_from_battlefield(One, 0, Destination::Hand)
            .unwrap();
        lost.resolve_peek_reveal(true).unwrap();
        assert_eq!(lost.known_library_top(One, Two).unwrap().name, top);
        assert_eq!(lost.player(One).hand[0].name, "Delver of Secrets");
        let mut already = g.clone();
        assert!(already.transform_permanent(body));
        already.resolve_peek_reveal(true).unwrap();
        assert_eq!(
            already.player(One).battlefield[0].card.name,
            "Insectile Aberration"
        );
        let mut stifled = g;
        let target = stifled.stack_targets().next().unwrap().1;
        stifled.cast_without_paying(Two, 0, target).unwrap();
        stifled.resolve_stack().unwrap();
        assert!(stifled.known_library_top(One, One).is_none());
    }
    let mut p = Player::default();
    p.put_in_play(card("Delver of Secrets"));
    let mut empty = Game::new([p, Player::default()]);
    empty.resolve_stack().unwrap();
    assert_eq!(
        empty.player(One).battlefield[0].card.name,
        "Delver of Secrets"
    );
}

#[test]
fn heliod_discount_counts_actual_opposing_draws_in_this_turn_and_branch() {
    let (mut p, mut q) = (Player::default(), Player::default());
    for name in ["Mountain", "Plains", "Heliod, the Radiant Dawn"] {
        p.put_in_play(card(name));
    }
    let heliod = PermanentRef {
        controller: One,
        id: p.battlefield.last().unwrap().id,
    };
    p.hand.push(card("Hill Giant"));
    q.library = vec![card("Island"); 12];
    q.graveyard.push(card("Stinkweed Imp"));
    let mut g = Game::new([p, q]);
    g.phase = Phase::Main2;
    assert!(g.transform_permanent(heliod));
    let dredger = g.player(Two).graveyard[0].graveyard_id.unwrap();
    g.draw_with_dredge(Two, Some(dredger)).unwrap();
    g.draw_cards(Two, 1);
    let play = |g: &mut Game| g.cast_with_priority(One, CastFrom::Hand(0), Target::None, 0);
    assert!(play(&mut g).is_err());
    let mut next = g.simulation_copy(SimulationKind::Standard, true);
    next.draw_cards(Two, 1);
    assert!(play(&mut g).is_err());
    assert!(play(&mut next.clone()).is_ok());
    next.phase = Phase::End;
    next.advance().unwrap();
    assert_eq!(next.active, Two);
    assert!(play(&mut next).is_err());
}

#[test]
fn heliod_return_requires_a_legal_nongod_enchantment_in_the_same_graveyard_visit() {
    use forge_native::game::card_identity::PlayerZone;
    let mut p = Player::default();
    for _ in 0..4 {
        p.put_in_play(card("Plains"));
    }
    p.hand.push(card("Heliod, the Radiant Dawn"));
    p.graveyard.extend([
        card("Heliod, the Radiant Dawn"),
        card("Runeclaw Bear"),
        card("Rancor"),
    ]);
    let mut g = Game::new([p, Player::default()]);
    g.phase = Phase::Main1;
    g.cast_main(0, Target::None).unwrap();
    g.resolve_top().unwrap();
    let choose = |g: &mut Game, i: usize| {
        let id = g.player(One).graveyard[i].graveyard_id.unwrap();
        g.choose_entry_card_target(Target::Graveyard {
            owner: One,
            first: id,
            second: None,
        })
    };
    assert!(choose(&mut g, 0).is_err());
    assert!(choose(&mut g, 1).is_err());
    choose(&mut g, 2).unwrap();
    assert!(g.resolve_entry_return(false).is_err());
    g.move_from_graveyard(One, 2, Destination::Exile).unwrap();
    g.add_card_to_zone(One, PlayerZone::Graveyard, card("Rancor"));
    g.resolve_stack().unwrap();
    assert!(g.player(One).hand.is_empty());
    assert!(g.player(One).graveyard.iter().any(|c| c.name == "Rancor"));
}

#[test]
fn ratadrabik_replaces_copied_characteristic_defining_stats() {
    let mut p = Player::default();
    for _ in 0..5 {
        p.put_in_play(card("Island"));
    }
    for name in ["Ratadrabik of Urborg", "Dakkon Blackblade"] {
        p.put_in_play(card(name));
    }
    let mut g = Game::new([p, Player::default()]);
    g.check_state_effects();
    let dakkon = g
        .player(One)
        .battlefield
        .iter()
        .find(|b| b.card.name == "Dakkon Blackblade")
        .unwrap();
    assert_eq!(dakkon.power_toughness(), Some((5, 5)));
    g.move_from_battlefield(One, dakkon.id, Destination::Graveyard)
        .unwrap();
    g.check_state_effects();
    let mut copy = g.simulation_copy(SimulationKind::Standard, true);
    for game in [&mut g, &mut copy] {
        game.resolve_stack().unwrap();
        let token = game
            .player(One)
            .battlefield
            .iter()
            .find(|b| b.card.is_token)
            .unwrap();
        assert_eq!(token.power_toughness(), Some((2, 2)));
        assert!(token.card.has_type("Zombie") && !token.card.has_type("Legendary"));
    }
}
