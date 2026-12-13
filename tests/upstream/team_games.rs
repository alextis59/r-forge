use super::installed_card;
use forge_native::{
    duel::PriorityPlay,
    game::{
        CastFrom, CombatDefender, Game, Outcome, Phase, Player, PlayerResult, Seat,
        Seat::{Four, One, Three, Two},
        TableAttack, TableBlock, Target,
        card_identity::PlayerZone,
        depths::PermanentRef,
    },
    netplay::{
        JavaString,
        gui::{GuiEvent, game_view::GameSnapshot},
        match_host::{SnapshotInfo, snapshot_for_viewer},
        object_stream::{TrackableFields, TrackedView, Value},
    },
};

fn team_players() -> [Player<'static>; 4] {
    let bear = installed_card("Runeclaw Bear");
    std::array::from_fn(|_| {
        let mut player = Player::default();
        player.library = vec![bear.clone(); 10];
        player
    })
}

fn start_giant_game(players: [Player<'static>; 4]) -> Game<'static> {
    let mut game = Game::before_two_headed_giant(players, One, [0, 0, 1, 1]).unwrap();
    game.phase = Phase::Main1;
    game
}

fn two_headed_giant() -> Game<'static> {
    start_giant_game(team_players())
}

fn giant_combat(boards: [&[&str]; 4]) -> Game<'static> {
    let mut players = team_players();
    for (seat, (player, cards)) in players.iter_mut().zip(boards).enumerate() {
        for &name in cards {
            player.put_in_play(installed_card(name));
            player.battlefield.last_mut().unwrap().summoning_sick = seat >= 2;
        }
    }
    let mut game = start_giant_game(players);
    game.advance().unwrap();
    assert_eq!(game.phase, Phase::Combat);
    game
}

fn combatant(game: &Game, controller: Seat, index: usize) -> PermanentRef {
    PermanentRef {
        controller,
        id: game.player(controller).battlefield[index].id,
    }
}

fn bothAttackWithABear(game: &mut Game) {
    let attacks = [One, Two].map(|seat| TableAttack {
        attacker: combatant(game, seat, 0),
        defender: CombatDefender::Player(Three),
    });
    game.declare_table_attackers(&attacks).unwrap();
    while let Some(prompt) = game.pending_trigger_order() {
        game.order_priority_triggers(
            prompt.chooser,
            &(0..prompt.entries.len()).collect::<Vec<_>>(),
        )
        .unwrap();
    }
    game.resolve_stack().unwrap();
    game.declare_table_blockers(&[]).unwrap();
}

#[test]
fn aPlayerAttacksTriggerFiresForEachAttackingPlayer() {
    let mut game = giant_combat([
        &["Grizzly Bears", "Combat Calligrapher"],
        &["Grizzly Bears"],
        &[],
        &[],
    ]);
    bothAttackWithABear(&mut game);
    for seat in [One, Two] {
        let inks: Vec<_> = game
            .player(seat)
            .battlefield
            .iter()
            .filter(|body| body.card.has_type("Inkling"))
            .collect();
        assert_eq!(inks.len(), 1);
        assert!(inks[0].is_attacking() && inks[0].tapped);
    }
}

#[test]
fn theSecondAttackingPlayersWheneverYouAttackFires() {
    let mut game = giant_combat([
        &["Grizzly Bears"],
        &["Grizzly Bears", "Adeline, Resplendent Cathar"],
        &[],
        &[],
    ]);
    bothAttackWithABear(&mut game);
    let humans: Vec<_> = game
        .player(Two)
        .battlefield
        .iter()
        .filter(|body| body.card.is_token && body.card.has_type("Human"))
        .collect();
    assert_eq!(humans.len(), 2);
    assert!(humans.iter().all(|body| body.is_attacking() && body.tapped));
    assert_eq!(
        game.player(Two).battlefield[1].power_toughness(),
        Some((4, 4))
    );
}

#[test]
fn aPlayerCanBlockForTheirTeammate() {
    let mut game = giant_combat([&["Grizzly Bears"], &[], &[], &["Grizzly Bears"]]);
    let attacker = combatant(&game, One, 0);
    let blocker = combatant(&game, Four, 0);
    game.declare_table_attackers(&[TableAttack {
        attacker,
        defender: CombatDefender::Player(Three),
    }])
    .unwrap();
    assert!(game.table_player_is_attacked(Four));
    assert!(game.can_block_at_table(TableBlock { attacker, blocker }));
}

#[test]
fn aTeammateCanCompleteAMenaceBlock() {
    let mut game = giant_combat([
        &["Boggart Brute"],
        &[],
        &["Grizzly Bears"],
        &["Grizzly Bears"],
    ]);
    let attacker = combatant(&game, One, 0);
    let first = combatant(&game, Three, 0);
    game.declare_table_attackers(&[TableAttack {
        attacker,
        defender: CombatDefender::Player(Three),
    }])
    .unwrap();
    assert!(
        game.validate_table_block_draft(&[TableBlock {
            attacker,
            blocker: first
        }])
        .is_ok()
    );
}

#[test]
fn anIllegalTeamBlockIsDeclaredAgain() {
    let mut game = giant_combat([
        &["Boggart Brute"],
        &[],
        &["Grizzly Bears"],
        &["Grizzly Bears"],
    ]);
    let attacker = combatant(&game, One, 0);
    let [first, second] = [Three, Four].map(|seat| combatant(&game, seat, 0));
    game.declare_table_attackers(&[TableAttack {
        attacker,
        defender: CombatDefender::Player(Three),
    }])
    .unwrap();
    let mut second_choices = 0;
    game.collect_table_blockers(|seat, _, rejection| {
        if seat == Three {
            return Ok(vec![TableBlock {
                attacker,
                blocker: first,
            }]);
        }
        assert_eq!(seat, Four);
        second_choices += 1;
        if second_choices == 1 {
            assert_eq!(rejection, None);
            return Ok(Vec::new());
        }
        assert_eq!(rejection, Some("menace requires two blockers"));
        Ok(vec![TableBlock {
            attacker,
            blocker: second,
        }])
    })
    .unwrap();
    game.advance().unwrap();
    game.advance().unwrap();
    assert_eq!(
        second_choices, 2,
        "the team should be asked to declare its block again"
    );
    assert_eq!(game.phase, Phase::CombatEnd);
    assert_eq!(
        game.player(Three).life,
        30,
        "the menace creature should be blocked"
    );
    assert!(
        game.player(One)
            .graveyard
            .iter()
            .any(|card| card.name == "Boggart Brute")
    );
}

#[test]
fn attackLimitsApplyToTheTeamsCombinedAttack() {
    let game = giant_combat([
        &["Grizzly Bears"],
        &["Grizzly Bears"],
        &["Silent Arbiter"],
        &[],
    ]);
    let attacks = [One, Two].map(|seat| TableAttack {
        attacker: combatant(&game, seat, 0),
        defender: CombatDefender::Player(Three),
    });
    assert_eq!(
        game.validate_table_attackers(&attacks),
        Err("too many attackers")
    );
}

#[test]
fn eachTeammateMeetsTheirOwnAttackRequirement() {
    let game = giant_combat([
        &["Grizzly Bears"],
        &["Grizzly Bears"],
        &["Trove of Temptation"],
        &[],
    ]);
    let attacks = [One, Two].map(|seat| TableAttack {
        attacker: combatant(&game, seat, 0),
        defender: CombatDefender::Player(Three),
    });
    assert!(game.validate_table_attackers(&attacks[1..]).is_err());
    assert!(game.validate_table_attackers(&attacks).is_ok());
    let wrong_defender = attacks.map(|attack| TableAttack {
        defender: CombatDefender::Player(Four),
        ..attack
    });
    assert!(game.validate_table_attackers(&wrong_defender).is_err());
}

#[test]
fn eachAttackersControllerAssignsItsDamage() {
    use forge_native::game::human_combat::View;
    let mut game = giant_combat([&[], &["Craw Wurm"], &["Grizzly Bears"], &["Grizzly Bears"]]);
    let attacker = combatant(&game, Two, 0);
    let cards = [Three, Four].map(|seat| game.player(seat).battlefield[0].card.game_id.unwrap());
    let attacker_card = game.player(Two).battlefield[0].card.game_id.unwrap();
    game.declare_table_attackers(&[TableAttack {
        attacker,
        defender: CombatDefender::Player(Three),
    }])
    .unwrap();
    let blocks = [Three, Four].map(|seat| TableBlock {
        attacker,
        blocker: combatant(&game, seat, 0),
    });
    game.declare_table_blockers(&blocks).unwrap();
    let mut assigners = Vec::new();
    game.advance_table_combat_damage_with(|seat, prompt| {
        assigners.push(seat);
        assert_eq!(prompt.attacker, attacker_card);
        assert_eq!(prompt.blockers, cards);
        assert_eq!(prompt.damage, 6);
        Some(
            [
                (Some(View::Card(cards[0])), 2),
                (Some(View::Card(cards[1])), 4),
            ]
            .into(),
        )
    })
    .unwrap();
    game.advance().unwrap();
    assert_eq!(game.phase, Phase::CombatEnd);
    assert_eq!(assigners, [Two]);
    assert_eq!(game.player(Three).graveyard[0].name, "Grizzly Bears");
    assert_eq!(game.player(Four).graveyard[0].name, "Grizzly Bears");
}

#[test]
fn aTeamKeepsPriorityAfterEitherMemberActs() {
    let mut game = two_headed_giant();
    let mut response = None;
    for seat in [One, Two, Three, Four] {
        game.add_card_to_zone(seat, PlayerZone::Battlefield, installed_card("Island"));
        let note = game.add_card_to_zone(seat, PlayerZone::Hand, installed_card("Mental Note"));
        if seat == Four {
            response = Some(note);
        }
    }
    let response = response.unwrap();
    let mut priority = Vec::new();
    for _ in 0..30 {
        if game
            .player(Four)
            .graveyard
            .iter()
            .any(|card| card.game_id == Some(response))
        {
            break;
        }
        let seat = game.priority_player().unwrap();
        priority.push(seat);
        if matches!(seat, Two | Four)
            && let Some(index) = game
                .player(seat)
                .hand
                .iter()
                .position(|card| card.name == "Mental Note")
        {
            game.play_priority_action(
                seat,
                PriorityPlay::Cast(CastFrom::Hand(index), Target::None),
            )
            .unwrap();
        } else {
            game.pass_priority(seat).unwrap();
        }
    }
    assert_eq!(
        priority,
        [One, Two, One, Two, Three, Four, Three, Four, One, Two]
    );
    assert_eq!(game.stack_size(), 1, "b2's response did not resolve alone");
    assert!(
        game.player(Four)
            .graveyard
            .iter()
            .any(|card| card.game_id == Some(response))
    );
    assert!(game.player(Two).battlefield[0].tapped);
    assert!(game.player(Four).battlefield[0].tapped);
}

#[test]
fn aTeamOrdersItsTriggersTogether() {
    let mut game = two_headed_giant();
    let [lead, partner] = [One, Two].map(|seat| {
        game.add_card_to_zone(
            seat,
            PlayerZone::Battlefield,
            installed_card("Phyrexian Arena"),
        )
    });
    let mut ordered_together = false;
    for _ in 0..100 {
        if game.turn == 3 && game.phase == Phase::Main1 {
            break;
        }
        if let Some(order) = game.pending_trigger_order() {
            assert!(!ordered_together);
            assert_eq!(order.chooser, One);
            assert_eq!(
                order
                    .entries
                    .iter()
                    .map(|item| (item.controller, item.source))
                    .collect::<Vec<_>>(),
                [(One, Some(lead)), (Two, Some(partner))]
            );
            assert_eq!(game.priority_player(), None);
            assert!(game.order_priority_triggers(Two, &[1, 0]).is_err());
            assert!(game.order_priority_triggers(One, &[1, 1]).is_err());
            assert_eq!(game.pending_trigger_order().as_ref(), Some(&order));
            let mut history = game.checkpoint_history();
            let checkpoint = history.capture(&game).unwrap();
            game.order_priority_triggers(One, &[0, 1]).unwrap();
            assert!(history.restore(&mut game, &checkpoint));
            assert_eq!(game.pending_trigger_order(), Some(order));
            game.order_priority_triggers(One, &[1, 0]).unwrap();
            assert_eq!(
                game.abilities_on_stack()
                    .map(|ability| ability.controller)
                    .collect::<Vec<_>>(),
                [Two, One]
            );
            ordered_together = true;
        } else {
            game.pass_priority(game.priority_player().unwrap()).unwrap();
        }
    }
    assert!(
        ordered_together,
        "the team lead never ordered both upkeep triggers"
    );
    assert_eq!((game.turn, game.phase), (3, Phase::Main1));
    assert_eq!(game.player(One).life, 28, "both arenas should resolve");
}

fn snapshot(game: &Game, viewer: Seat, sequence: i64) -> GameSnapshot {
    let players = ["a1", "a2", "b1", "b2"].map(JavaString::from);
    let title = JavaString::from("Test");
    let info = SnapshotInfo {
        id: 1,
        title: &title,
        players: &players,
        viewer,
    };
    let view = snapshot_for_viewer(game, &info, sequence).unwrap();
    GuiEvent::with_game_snapshot(1, &view)
        .unwrap()
        .game_snapshot()
        .unwrap()
}

fn player_view(value: &Value) -> &TrackableFields {
    let Value::TrackedView(view) = value else {
        panic!("expected a player view")
    };
    let TrackedView::Player(fields) = view.as_ref() else {
        panic!("expected player fields")
    };
    fields
}

fn hand_card(view: &GameSnapshot, seat: Seat) -> &TrackableFields {
    let players = view.players().unwrap();
    let owner = player_view(players[seat as usize].as_deref().unwrap());
    let Some(Value::TrackableCollection(Some(cards))) = owner.property("Hand") else {
        panic!("expected a hand collection")
    };
    let Value::List(cards) = cards.as_ref() else {
        panic!("expected cards in hand")
    };
    let [Some(card)] = cards.as_slice() else {
        panic!("expected only Runeclaw Bear")
    };
    let Value::TrackedView(view) = card.as_ref() else {
        panic!("expected a hand card's view")
    };
    let TrackedView::Card { fields: card, .. } = view.as_ref() else {
        panic!("expected card fields")
    };
    card
}

fn current_turn(view: &GameSnapshot) -> i32 {
    let active = view.view().unwrap().property("PlayerTurn").unwrap();
    match active {
        Value::Reference(player) => player_view(player.target().as_deref().unwrap()).id,
        player => player_view(player).id,
    }
}

#[test]
fn ordinaryTeamGamesKeepSeparateTurnsAndLife() {
    let bear = installed_card("Runeclaw Bear");
    let mut player = Player::default();
    player.library = vec![bear.clone(); 10];
    let mut game =
        Game::before_table_play(vec![player; 4], One, &[Some(0), Some(0), Some(1), Some(1)])
            .unwrap();
    game.phase = Phase::Main1;
    let card = game.add_card_to_zone(One, PlayerZone::Hand, bear);

    game.set_life_total(One, game.player(One).life - 4);
    assert_eq!(game.player(Two).life, 20);
    assert_ne!(game.active, Two);
    let ally = snapshot(&game, Two, 0);
    assert_eq!(ally.players().unwrap().len(), 4);
    assert_eq!(current_turn(&ally), One as i32);
    let hidden = hand_card(&ally, One);
    assert_eq!(hidden.id as u64, card.get());
    assert_eq!(hidden.property("Name"), Some(&Value::Text("".into())));
    let owner = snapshot(&game, One, 0);
    assert_eq!(
        hand_card(&owner, One).property("Name"),
        Some(&Value::Text("Runeclaw Bear".into()))
    );

    for phase in [
        Phase::Combat,
        Phase::CombatEnd,
        Phase::Main2,
        Phase::End,
        Phase::Upkeep,
    ] {
        game.advance().unwrap();
        assert_eq!(game.phase, phase);
    }
    assert_eq!(game.outcome, Outcome::InProgress);
    assert_eq!(game.active, Two);
    assert_eq!(current_turn(&snapshot(&game, Two, 1)), Two as i32);
}

#[test]
fn teammatesShareLifeAndPoison() {
    let mut game = two_headed_giant();
    game.set_life_total(One, game.player(One).life - 4);
    game.set_life_total(Two, game.player(Two).life + 1);
    game.put_poison_counters(One, 3);

    assert_eq!(game.player(One).life, 27);
    assert_eq!(game.player(Two).life, 27);
    assert_eq!(game.player(Two).poison, 3);
    assert_eq!(game.player(Three).life, 30);
    assert_eq!(game.player(Three).poison, 0);
}

#[test]
fn aTeamLosesAtFifteenPoison() {
    let mut game = two_headed_giant();
    game.put_poison_counters(One, 10);
    assert_eq!(game.player_result(One), Some(PlayerResult::Playing));
    assert_eq!(game.player(Two).poison, 10);

    game.put_poison_counters(Two, 5);
    assert_eq!(game.player_result(One), Some(PlayerResult::Lost));
    assert_eq!(game.player_result(Two), Some(PlayerResult::Lost));
}

#[test]
fn aPlayerWhoLosesTakesTheTeamOut() {
    let mut players = team_players();
    let teammate = &mut players[Two as usize];
    teammate.exile.append(&mut teammate.library);
    let mut game = start_giant_game(players);
    game.draw_cards(Two, 1);
    game.check_state_effects();

    assert_eq!(game.player_result(One), Some(PlayerResult::Lost));
    assert_eq!(game.player_result(Two), Some(PlayerResult::Lost));
    assert_eq!(game.outcome, Outcome::Win(Three));
    assert_eq!(game.player_result(Three), Some(PlayerResult::Won));
    assert_eq!(game.player_result(Four), Some(PlayerResult::Won));
}

#[test]
fn aConcessionTakesTheTeamOut() {
    let mut game = two_headed_giant();
    game.add_card_to_zone(
        Two,
        PlayerZone::Battlefield,
        installed_card("Platinum Angel"),
    );
    game.concede(One);

    assert_eq!(game.player_result(Two), Some(PlayerResult::Lost));
}

#[test]
fn aTeammatesCantLoseEffectProtectsTheTeam() {
    let mut game = two_headed_giant();
    game.add_card_to_zone(
        One,
        PlayerZone::Battlefield,
        installed_card("Platinum Angel"),
    );
    game.set_life_total(Two, game.player(Two).life - 30);

    assert_eq!(game.player(One).life, 0);
    assert_eq!(game.player_result(One), Some(PlayerResult::Playing));
    assert_eq!(game.player_result(Two), Some(PlayerResult::Playing));
}

#[test]
fn aTeammatesCantLoseLifeEffectStopsPayingLife() {
    let mut game = two_headed_giant();
    game.add_card_to_zone(
        One,
        PlayerZone::Battlefield,
        installed_card("Platinum Emperion"),
    );
    assert!(!game.player(Two).can_pay_life(2));
    assert!(game.player(Three).can_pay_life(2));
}

#[test]
fn teammatesSeeEachOthersHands() {
    let mut game = two_headed_giant();
    game.add_card_to_zone(One, PlayerZone::Hand, installed_card("Runeclaw Bear"));
    let teammate = snapshot(&game, Two, 0);
    let opponent = snapshot(&game, Three, 0);
    assert_eq!(
        hand_card(&teammate, One).property("Name"),
        Some(&Value::Text("Runeclaw Bear".into()))
    );
    assert_eq!(
        hand_card(&opponent, One).property("Name"),
        Some(&Value::Text("".into()))
    );
}

#[test]
fn theTeamTakesTheTurnTogether() {
    let mut players = team_players();
    players[Four as usize].put_in_play(installed_card("Forest"));
    players[Four as usize].battlefield[0].tapped = true;
    let mut game = start_giant_game(players);
    let starting_hand = game.player(Four).hand.len();

    for phase in [
        Phase::Combat,
        Phase::CombatEnd,
        Phase::Main2,
        Phase::End,
        Phase::Upkeep,
    ] {
        game.advance().unwrap();
        assert_eq!(game.phase, phase);
    }
    assert_eq!(game.active, Three);
    assert!(game.is_player_turn(Four));
    assert!(!game.is_player_turn(One));
    for phase in [Phase::Draw, Phase::Main1] {
        game.advance().unwrap();
        assert_eq!(game.phase, phase);
    }
    assert!(!game.player(Four).battlefield[0].tapped);
    assert_eq!(game.player(Four).hand.len(), starting_hand + 1);

    for phase in [
        Phase::Combat,
        Phase::CombatEnd,
        Phase::Main2,
        Phase::End,
        Phase::Upkeep,
    ] {
        game.advance().unwrap();
        assert_eq!(game.phase, phase);
    }
    assert_eq!(game.active, One);
}

fn next_teams_main_phase(game: &mut Game<'_>) {
    let outgoing = game.active;
    for _ in 0..16 {
        if game.active != outgoing && game.phase == Phase::Main1 {
            return;
        }
        game.advance().unwrap();
        game.resolve_stack().unwrap();
    }
    panic!("the next team did not reach its main phase");
}

#[test]
fn eachPlayersStepTriggersOncePerTeamUnlessItNamesThatPlayer() {
    let mut game = two_headed_giant();
    game.add_card_to_zone(
        Three,
        PlayerZone::Battlefield,
        installed_card("Verdant Kraken"),
    );
    game.add_card_to_zone(
        Three,
        PlayerZone::Battlefield,
        installed_card("Howling Mine"),
    );
    let hand = game.player(Four).hand.len();

    next_teams_main_phase(&mut game);

    let tokens = game
        .seats()
        .iter()
        .flat_map(|&seat| &game.player(seat).battlefield)
        .filter(|body| body.card.name == "Forest Tentacle Token")
        .count();
    assert_eq!(tokens, 1);
    assert_eq!(game.player(Four).hand.len(), hand + 2);
}

#[test]
fn anIfThatPlayerConditionChecksOnlyThatPlayer() {
    let mut game = two_headed_giant();
    game.add_card_to_zone(One, PlayerZone::Battlefield, installed_card("Misers' Cage"));
    for _ in 0..5 {
        game.add_card_to_zone(Three, PlayerZone::Hand, installed_card("Runeclaw Bear"));
    }

    next_teams_main_phase(&mut game);

    assert_eq!(game.player(Three).life, 28);
    assert_eq!(game.player(Four).life, 28);
}

#[test]
fn aTurnSkippedByEitherPlayerIsSkippedByTheTeam() {
    let mut game = two_headed_giant();
    game.add_card_to_zone(Four, PlayerZone::Battlefield, installed_card("Chronatog"));
    let chronatog = game.player(Four).battlefield[0].id;
    game.activate_self_pump(Four, chronatog).unwrap();
    game.resolve_stack().unwrap();
    assert_eq!(
        game.player(Four).battlefield[0].power_toughness(),
        Some((4, 5))
    );

    let turn = game.turn;
    for _ in 0..8 {
        if game.turn > turn {
            break;
        }
        game.advance().unwrap();
        game.resolve_stack().unwrap();
    }
    assert!(game.turn > turn);
    assert_eq!(game.active, One);
    assert!(game.player(Four).command_zone.is_empty());
}

#[test]
fn oneSkipEffectSkipsATeamsStepOnce() {
    let mut players = team_players();
    for seat in [Three, Four] {
        let player = &mut players[seat as usize];
        player.put_in_play(installed_card("Forest"));
        player.battlefield[0].tapped = true;
    }
    let mut game = start_giant_game(players);
    game.add_card_to_zone(
        One,
        PlayerZone::Battlefield,
        installed_card("Brine Elemental"),
    );
    let brine = PermanentRef {
        controller: One,
        id: game.player(One).battlefield[0].id,
    };
    assert!(game.turn_permanent_face_down(brine));
    assert!(game.turn_permanent_face_up(brine));
    game.resolve_stack().unwrap();

    let command =
        |game: &Game| game.player(Three).command_zone.len() + game.player(Four).command_zone.len();
    assert_eq!(command(&game), 1);
    next_teams_main_phase(&mut game);
    assert!(game.player(Three).battlefield[0].tapped);
    assert!(game.player(Four).battlefield[0].tapped);
    assert_eq!(command(&game), 0);

    next_teams_main_phase(&mut game);
    next_teams_main_phase(&mut game);
    assert!(!game.player(Three).battlefield[0].tapped);
    assert!(!game.player(Four).battlefield[0].tapped);
}
