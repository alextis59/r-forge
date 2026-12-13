use forge_native::{
    catalog::Catalog,
    duel::parse_card,
    game::{
        Attack, Card, CastFrom, Destination, Game, Phase, Player, Seat,
        Seat::{One, Three, Two},
        Target,
        card_identity::PlayerZone,
        depths::PermanentRef,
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
    .unwrap_or_else(|error| panic!("{name}: {error}"))
}

fn fixture(own_board: &[&str], other_board: &[&str]) -> Game<'static> {
    let players = [own_board, other_board].map(|board| {
        let mut player = Player::default();
        for &name in board {
            player.put_in_play(card(name));
        }
        player.library = ["Mountain", "Plains"].map(card).to_vec();
        player
    });
    let mut game = Game::new(players);
    game.phase = Phase::Main1;
    game
}

fn reference(game: &Game, seat: Seat, name: &str) -> PermanentRef {
    PermanentRef {
        controller: seat,
        id: game
            .player(seat)
            .battlefield
            .iter()
            .find(|body| body.card.name == name)
            .unwrap_or_else(|| panic!("missing {name}"))
            .id,
    }
}

fn body<'g>(
    game: &'g Game<'static>,
    target: PermanentRef,
) -> &'g forge_native::game::InPlay<'static> {
    game.player(target.controller)
        .battlefield
        .iter()
        .find(|body| body.id == target.id)
        .unwrap()
}

fn trace(game: &Game, scenario: &str, step: &str) {
    let board = |seat| {
        let mut creatures = game
            .player(seat)
            .battlefield
            .iter()
            .filter_map(|b| {
                let (p, t) = b.power_toughness()?;
                Some(format!(
                    "{}={p}/{t}/{}{}",
                    b.card.name,
                    b.plus_one_counters,
                    if b.keywords().menace { "m" } else { "" }
                ))
            })
            .collect::<Vec<_>>();
        creatures.sort_unstable();
        creatures.join(",")
    };
    println!(
        "TRACE phase-target|{scenario}|{step}|{}|{}|{}",
        game.stack_size(),
        board(One),
        board(Two)
    );
}

#[test]
fn controlled_creature_targets_follow_one_battlefield_visit() {
    for mode in ["held", "returned"] {
        let name = format!("aspirant-{mode}");
        let mut game = fixture(
            &["Luminarch Aspirant", "Grizzly Bears", "Rumbling Baloth"],
            &["Silvercoat Lion"],
        );
        let bear = reference(&game, One, "Grizzly Bears");
        let enemy = reference(&game, Two, "Silvercoat Lion");
        let physical = body(&game, bear).card.game_id;
        game.advance().unwrap();
        assert_eq!(game.phase_trigger_targets().unwrap().len(), 1);
        assert!(game.choose_triggered_counter_target(enemy).is_err());
        game.choose_triggered_counter_target(bear).unwrap();
        assert_eq!(game.phase_trigger_targets(), Some(vec![bear]));
        trace(&game, &name, "announced");
        if mode == "returned" {
            game.move_from_battlefield(One, bear.id, Destination::Hand)
                .unwrap();
            game.put_from_hand_onto_battlefield(One, 0).unwrap();
            let current = reference(&game, One, "Grizzly Bears");
            assert_ne!(current, bear);
            assert_eq!(body(&game, current).card.game_id, physical);
        }
        game.resolve_stack().unwrap();
        let current = reference(&game, One, "Grizzly Bears");
        assert_eq!(
            body(&game, current).plus_one_counters,
            u16::from(mode == "held")
        );
        trace(&game, &name, "resolved");
    }
}

#[test]
fn up_to_two_targets_allow_none_and_ward_can_counter_the_whole_trigger() {
    for mode in ["none", "partial", "ward"] {
        let name = format!("bishop-{mode}");
        let mut game = fixture(
            &[
                "Agent Bishop, Man in Black",
                "Grizzly Bears",
                "Silvercoat Lion",
            ],
            &["Tolarian Terror"],
        );
        let bear = reference(&game, One, "Grizzly Bears");
        let lion = reference(&game, One, "Silvercoat Lion");
        let terror = reference(&game, Two, "Tolarian Terror");
        game.advance().unwrap();
        assert!(
            game.choose_triggered_counter_targets(&[bear, lion, terror])
                .is_err()
        );
        assert!(
            game.choose_triggered_counter_targets(&[bear, bear])
                .is_err()
        );
        let chosen = match mode {
            "partial" => [bear, lion].to_vec(),
            "ward" => [bear, terror].to_vec(),
            _ => Vec::new(),
        };
        game.choose_triggered_counter_targets(&chosen).unwrap();
        assert_eq!(game.stack_size(), if mode == "ward" { 2 } else { 1 });
        trace(&game, &name, "announced");
        if mode == "partial" {
            game.move_from_battlefield(One, lion.id, Destination::Exile)
                .unwrap();
        }
        game.resolve_stack().unwrap();
        assert_eq!(
            body(&game, bear).plus_one_counters,
            u16::from(mode == "partial")
        );
        assert_eq!(body(&game, terror).plus_one_counters, 0);
        trace(&game, &name, "resolved");
    }
}

#[test]
fn group_counters_and_targeted_pumps_use_the_sources_current_power() {
    for (name, source, targeted) in [
        ("captain", "Brambleguard Captain", true),
        ("ouroboroid", "Ouroboroid", false),
    ] {
        let mut game = fixture(&[source, "Slippery Bogle", "Forest"], &["Grizzly Bears"]);
        let recipient = reference(&game, One, "Slippery Bogle");
        let host = reference(&game, One, source);
        game.advance().unwrap();
        if targeted {
            game.choose_phase_trigger_targets(&[recipient]).unwrap();
        }
        assert_eq!(game.stack_size(), 1);
        trace(&game, name, "announced");
        game.add_card_to_zone(One, PlayerZone::Hand, card("Giant Growth"));
        game.cast_with_priority(
            One,
            CastFrom::Hand(0),
            Target::Creature {
                controller: One,
                id: host.id,
            },
            0,
        )
        .unwrap();
        game.resolve_stack().unwrap();
        let result = body(&game, recipient);
        if targeted {
            assert_eq!(result.power_toughness(), Some((6, 1)));
        } else {
            assert_eq!(result.plus_one_counters, 4);
        }
        trace(&game, name, "resolved");
    }
}

#[test]
fn celebration_counts_actual_entries_even_when_one_permanent_has_left() {
    for entries in [1, 2] {
        let name = format!("celebration-{entries}");
        let mut game = fixture(&["Belligerent of the Ball", "Grizzly Bears"], &[]);
        let bear = reference(&game, One, "Grizzly Bears");
        for creature in ["Memnite", "Ornithopter"].into_iter().take(entries) {
            game.add_card_to_zone(One, PlayerZone::Hand, card(creature));
            game.cast_with_priority(One, CastFrom::Hand(0), Target::None, 0)
                .unwrap();
            game.resolve_stack().unwrap();
            game.move_from_battlefield(One, reference(&game, One, creature).id, Destination::Exile)
                .unwrap();
        }
        game.advance().unwrap();
        if entries == 2 {
            game.choose_phase_trigger_targets(&[bear]).unwrap();
        }
        assert_eq!(game.stack_size(), usize::from(entries == 2));
        trace(&game, &name, "announced");
        game.resolve_stack().unwrap();
        assert_eq!(body(&game, bear).keywords().menace, entries == 2);
        assert_eq!(
            body(&game, bear).power_toughness(),
            Some((if entries == 2 { 3 } else { 2 }, 2))
        );
        trace(&game, &name, "resolved");
    }
}

#[test]
fn a_tapped_survivor_triggers_in_the_second_main_phase() {
    let mut game = fixture(&["Shrewd Storyteller"], &["Grizzly Bears"]);
    let storyteller = reference(&game, One, "Shrewd Storyteller");
    game.advance().unwrap();
    assert_eq!(game.stack_size(), 0);
    game.declare_attackers(&[0], |_| true).unwrap();
    game.finish_declared_blocks(&[Attack {
        attacker: 0,
        blockers: vec![],
    }])
    .unwrap();
    assert_eq!(game.phase, Phase::CombatEnd);
    game.advance().unwrap();
    assert_eq!(game.phase, Phase::Main2);
    game.choose_triggered_counter_target(storyteller).unwrap();
    game.resolve_top().unwrap();
    assert_eq!(body(&game, storyteller).plus_one_counters, 1);
}

#[test]
fn mandatory_phase_targets_require_an_eligible_permanent() {
    let mut game = fixture(&["Advocate of the Beast"], &["Rumbling Baloth"]);
    game.phase = Phase::Main2;
    game.advance().unwrap();
    assert_eq!(game.stack_size(), 0);
    assert_eq!(game.phase_trigger_targets(), None);
}

#[test]
fn ward_checks_the_targets_team() {
    let mut players = std::array::from_fn(|_| Player::default());
    players[0].put_in_play(card("Agent Bishop, Man in Black"));
    players[1].put_in_play(card("Tolarian Terror"));
    players[2].put_in_play(card("Tolarian Terror"));
    let mut game = Game::before_two_headed_giant(players, One, [0, 0, 1, 1]).unwrap();
    game.phase = Phase::Main1;
    game.advance().unwrap();
    let ally = reference(&game, Two, "Tolarian Terror");
    let enemy = reference(&game, Three, "Tolarian Terror");
    let mut opposed = game.clone();
    game.choose_phase_trigger_targets(&[ally]).unwrap();
    assert_eq!(game.stack_size(), 1);
    game.resolve_top().unwrap();
    assert_eq!(body(&game, ally).plus_one_counters, 1);

    opposed.choose_phase_trigger_targets(&[enemy]).unwrap();
    assert_eq!(opposed.stack_size(), 2);
    opposed.resolve_stack().unwrap();
    assert_eq!(body(&opposed, enemy).plus_one_counters, 0);
}

#[test]
fn coven_counts_distinct_powers_and_rechecks_after_a_response() {
    let mut game = fixture(
        &["Memnite", "Rumbling Baloth", "Forest", "Forest", "Forest"],
        &[],
    );
    game.add_card_to_zone(One, PlayerZone::Hand, card("Contortionist Troupe"));
    game.cast_from_x(CastFrom::Hand(0), Target::None, 2)
        .unwrap();
    game.resolve_top().unwrap();
    let troupe = reference(&game, One, "Contortionist Troupe");
    let memnite = reference(&game, One, "Memnite");
    game.phase = Phase::Main2;
    game.advance().unwrap();
    game.choose_phase_trigger_targets(&[troupe]).unwrap();
    let mut changing_power = game.clone();
    game.resolve_top().unwrap();
    assert_eq!(body(&game, troupe).plus_one_counters, 3);

    changing_power
        .move_from_battlefield(One, memnite.id, Destination::Exile)
        .unwrap();
    changing_power.resolve_top().unwrap();
    assert_eq!(body(&changing_power, troupe).plus_one_counters, 2);
}
