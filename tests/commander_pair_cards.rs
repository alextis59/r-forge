use forge_native::{
    catalog::Catalog,
    duel::{AiPolicy, PriorityPlay, choose_priority_play, parse_card},
    game::{
        AbilityKind, Card, CastFrom, CounterRecipient, Destination, Game, InPlay, Outcome, Phase,
        Player, Seat,
        Seat::{One, Two},
        StatCounter, Target,
        board_ability::{Play, Targets},
        card_identity::PlayerZone,
        cauldron::GraveyardCard,
        depths::PermanentRef,
        imprint::Cast,
    },
    mana::Color,
};
use std::sync::OnceLock;

fn card(name: &str) -> Card<'static> {
    static CATALOG: OnceLock<Catalog> = OnceLock::new();
    let catalog = CATALOG.get_or_init(|| Catalog::installed().unwrap());
    parse_card(catalog.get(name).unwrap()).unwrap_or_else(|error| panic!("{name}: {error}"))
}

fn player(permanents: &[&str]) -> Player<'static> {
    let mut player = Player::default();
    for name in permanents {
        player.put_in_play(card(name));
    }
    player
}

#[test]
fn assembly_casts_the_lock_piece_after_the_ordinary_spell_limit_has_been_reached() {
    let policy = AiPolicy {
        spell_search: Some(Default::default()),
        ..Default::default()
    };
    for limiter in [
        "Rule of Law",
        "Eidolon of Rhetoric",
        "Arcane Laboratory",
        "Deafening Silence",
    ] {
        for engine in ["Knowledge Pool", "Possibility Storm"] {
            let mut actor = Player::default();
            for land in ["Plains", "Island", "Swamp", "Mountain", "Forest"] {
                for _ in 0..5 {
                    actor.put_in_play(card(land));
                }
            }
            actor.hand = vec![card(engine), card(limiter)];
            actor.library = vec![card("Plains"); 20];
            let mut g = Game::with_starting_player([Player::default(), actor], Two);
            g.phase = Phase::Main1;

            let first = choose_priority_play(&mut g, Two, policy).unwrap();
            assert_eq!(first, PriorityPlay::Cast(CastFrom::Hand(1), Target::None));
            g.play_priority_action(Two, first).unwrap();
            g.resolve_stack().unwrap();

            let ordinary = g.cast_from(CastFrom::Hand(0), Target::None);
            assert_eq!(
                ordinary,
                Err("cannot cast this spell"),
                "{limiter} + {engine}"
            );
            let second = choose_priority_play(&mut g, Two, policy).unwrap();
            assert!(matches!(second, PriorityPlay::AssemblyCast(_)));
            g.play_priority_action(Two, second).unwrap();
            g.resolve_stack().unwrap();
            let played = g
                .player(Two)
                .battlefield
                .iter()
                .any(|b| b.card.name == engine);
            assert!(played);
            assert!(g.player(Two).hand.is_empty());
            println!(
                "TRACE commander-pairs|spell-limit-assembly|{limiter}|{engine}|ordinary|{}|assembled|{played}",
                ordinary.is_ok()
            );
        }
    }
}

fn permanent(game: &Game, seat: Seat, index: usize) -> PermanentRef {
    PermanentRef {
        controller: seat,
        id: game.player(seat).battlefield[index].id,
    }
}

fn body<'g, 'a>(game: &'g Game<'a>, permanent: PermanentRef) -> &'g InPlay<'a> {
    game.player(permanent.controller)
        .battlefield
        .iter()
        .find(|body| body.id == permanent.id)
        .unwrap()
}

fn ability(source: PermanentRef, ability: usize, targets: Targets) -> Play {
    Play {
        source,
        ability,
        targets,
    }
}

fn tokens(game: &Game, seat: Seat, subtype: &str) -> Vec<PermanentRef> {
    game.player(seat)
        .battlefield
        .iter()
        .filter(|body| body.card.is_token && body.card.has_type(subtype))
        .map(|body| PermanentRef {
            controller: seat,
            id: body.id,
        })
        .collect()
}

fn next_own_upkeep(game: &mut Game) {
    let active = game.active;
    for _ in 0..2 {
        game.phase = Phase::End;
        game.advance().unwrap();
        assert_eq!(game.phase, Phase::Upkeep);
    }
    assert_eq!(game.active, active);
}

#[test]
fn sands_of_time_skips_untap_and_toggles_the_upkeep_players_permanents() {
    let mut affected = player(&["Island", "Ornithopter", "Grizzly Bears", "Glorious Anthem"]);
    affected.battlefield[0].tapped = true;
    affected.battlefield[1].tapped = true;
    let mut game = Game::before_first_upkeep([affected, player(&["Sands of Time", "Forest"])], Two);
    game.phase = Phase::End;
    game.advance().unwrap();
    assert_eq!((game.active, game.phase), (One, Phase::Upkeep));
    assert_eq!(game.stack_size(), 1);
    let taps = |game: &Game, seat| {
        game.player(seat)
            .battlefield
            .iter()
            .map(|b| b.tapped)
            .collect::<Vec<_>>()
    };
    assert_eq!(taps(&game, One), [true, true, false, false]);
    let sands = permanent(&game, Two, 0);
    game.move_from_battlefield(Two, sands.id, Destination::Graveyard)
        .unwrap();
    game.resolve_top().unwrap();
    assert_eq!(taps(&game, One), [false, false, true, false]);
    assert_eq!(taps(&game, Two), [false]);
    println!(
        "TRACE commander-pairs|sands-toggle|skipped|true|land|false|artifact-creature|false|bear|true|enchantment|false"
    );
}

#[test]
fn tawnos_copies_a_sands_trigger_without_changing_the_player_whose_upkeep_it_is() {
    let mut actor = player(&[
        "Tawnos, Urza's Apprentice",
        "Sands of Time",
        "Island",
        "Mountain",
    ]);
    actor.battlefield[0].summoning_sick = true;
    let mut affected = player(&["Forest", "Grizzly Bears"]);
    affected.hand.push(card("Stifle"));
    affected.battlefield[0].tapped = true;
    let mut game = Game::before_first_upkeep([actor, affected], One);
    game.phase = Phase::End;
    game.advance().unwrap();
    assert_eq!(game.active, Two);
    let trigger = game.abilities_on_stack().next().unwrap();
    let tawnos = permanent(&game, One, 0);
    assert_eq!(
        (trigger.controller, trigger.kind),
        (One, AbilityKind::Triggered)
    );
    assert!(
        game.activate_board_ability(ability(tawnos, 0, Targets::Ability(u64::MAX)))
            .is_err()
    );
    game.activate_board_ability(ability(tawnos, 0, Targets::Ability(trigger.id)))
        .unwrap();
    assert!(body(&game, tawnos).tapped);

    let mut countered = game.clone();
    countered
        .cast_without_paying(Two, 0, Target::Ability(trigger.id))
        .unwrap();
    countered.resolve_stack().unwrap();
    assert!(countered.player(Two).battlefield[0].tapped);
    assert!(!countered.player(Two).battlefield[1].tapped);

    game.resolve_top().unwrap();
    let copy = game.abilities_on_stack().next_back().unwrap();
    assert_eq!((copy.controller, copy.kind), (One, AbilityKind::Triggered));
    assert_ne!(copy.id, trigger.id);
    game.resolve_top().unwrap();
    assert!(!game.player(Two).battlefield[0].tapped);
    assert!(game.player(Two).battlefield[1].tapped);
    game.resolve_top().unwrap();
    assert!(game.player(Two).battlefield[0].tapped);
    assert!(!game.player(Two).battlefield[1].tapped);
    println!(
        "TRACE commander-pairs|tawnos-sands|triggered|true|affected-land|true|affected-bear|false|tawnos-tapped|true"
    );
}

#[test]
fn tawnos_retargets_copied_artifact_damage_after_the_source_dies() {
    let mut actor = player(&[
        "Tawnos, Urza's Apprentice",
        "Walking Ballista",
        "Prodigal Pyromancer",
        "Island",
        "Mountain",
    ]);
    actor.battlefield[1].plus_one_counters = 1;
    let mut opponent = player(&["Walking Ballista"]);
    opponent.battlefield[0].plus_one_counters = 1;
    let mut game = Game::new([actor, opponent]);
    let tawnos = permanent(&game, One, 0);
    let artifact = permanent(&game, One, 1);
    let nonartifact = permanent(&game, One, 2);
    let opposing_artifact = permanent(&game, Two, 0);
    game.activate_counter_damage(Two, opposing_artifact.id, Target::Player(One))
        .unwrap();
    let opposing_id = game.abilities_on_stack().next_back().unwrap().id;
    assert!(
        game.activate_board_ability(ability(tawnos, 0, Targets::Ability(opposing_id)))
            .is_err()
    );
    game.activate_damage(One, nonartifact.id, Target::Player(Two))
        .unwrap();
    let nonartifact_id = game.abilities_on_stack().next_back().unwrap().id;
    assert!(
        game.activate_board_ability(ability(tawnos, 0, Targets::Ability(nonartifact_id)))
            .is_err()
    );
    game.resolve_stack().unwrap();
    game.activate_counter_damage(One, artifact.id, Target::Player(Two))
        .unwrap();
    assert_eq!(game.player(One).graveyard[0].name, "Walking Ballista");
    let original = game.abilities_on_stack().next_back().unwrap().id;
    game.activate_board_ability(ability(tawnos, 0, Targets::Ability(original)))
        .unwrap();
    game.resolve_artifact_ability_copy(Some(Targets::Player(One)))
        .unwrap();
    assert_eq!(
        game.abilities_on_stack().next_back().unwrap().kind,
        AbilityKind::Activated
    );
    game.resolve_stack().unwrap();
    assert_eq!((game.player(One).life, game.player(Two).life), (18, 18));
    println!(
        "TRACE commander-pairs|tawnos-ballista|source-died|true|copy-kind|activated|one|18|two|18"
    );
}

#[test]
fn jon_irenicus_donation_goads_a_creature_and_draws_when_it_attacks() {
    use forge_native::game::{CombatDefender, TableAttack};

    let mut actor = player(&["Jon Irenicus, Shattered One", "Grizzly Bears"]);
    actor.library.push(card("Forest"));
    let mut recipient = player(&["Ashnod's Altar"]);
    recipient.library.push(card("Island"));
    let mut game =
        Game::before_table_play(vec![actor, recipient, Player::default()], One, &[None; 3])
            .unwrap();
    let jon = permanent(&game, One, 0);
    let bear = permanent(&game, One, 1);
    let altar = permanent(&game, Two, 0);
    game.phase = Phase::Main2;
    game.advance().unwrap();
    assert_eq!(game.donation_targets(), Some((Two, Some(bear))));
    assert!(game.choose_donation_targets(One, Some(bear)).is_err());

    let mut declined = game.clone();
    declined.choose_donation_targets(Two, None).unwrap();
    declined.resolve_top().unwrap();
    assert_eq!(body(&declined, bear).power_toughness(), Some((2, 2)));
    assert!(!body(&declined, bear).must_attack());
    println!("TRACE commander-pairs|jon-optional-donation|retained|true|counters|0");

    game.choose_donation_targets(Two, Some(bear)).unwrap();
    let mut without_source = game.clone();
    without_source
        .move_from_battlefield(One, jon.id, Destination::Graveyard)
        .unwrap();
    without_source.resolve_top().unwrap();
    assert_eq!(
        without_source.player(Two).battlefield[1].plus_one_counters,
        2
    );
    game.resolve_top().unwrap();
    let donated = permanent(&game, Two, 1);
    let body_before_combat = body(&game, donated);
    assert_eq!(body_before_combat.plus_one_counters, 2);
    assert!(body_before_combat.tapped && body_before_combat.is_goaded_by(One));
    assert!(!body_before_combat.can_be_sacrificed());
    assert!(
        game.activate_mana(Two, altar.id, Color::Colorless, Some(donated.id))
            .is_err()
    );
    assert_eq!(game.player(Two).mana_pool.len(), 0);
    println!(
        "TRACE commander-pairs|jon-donation|counters|2|tapped|true|goaded|true|sacrifice|false"
    );

    game.advance().unwrap();
    assert_eq!(game.active, Two);
    assert!(!body(&game, donated).tapped);
    game.phase = Phase::Main1;
    game.advance().unwrap();
    assert!(
        game.declare_table_attackers(&[TableAttack {
            attacker: donated,
            defender: CombatDefender::Player(One),
        }])
        .is_err()
    );
    game.declare_table_attackers(&[TableAttack {
        attacker: donated,
        defender: CombatDefender::Player(Seat::Three),
    }])
    .unwrap();
    assert_eq!(game.stack_size(), 1);
    game.resolve_top().unwrap();
    assert_eq!(game.player(One).hand[0].name, "Forest");
    println!("TRACE commander-pairs|jon-donated-attack|forced|true|owner-draw|1");
}

#[test]
fn jon_irenicus_sacrifice_protection_prevents_edicts_and_can_be_removed() {
    let mut actor = player(&["Jon Irenicus, Shattered One", "Grizzly Bears"]);
    actor.hand.push(card("Diabolic Edict"));
    let mut recipient = player(&["Ashnod's Altar"]);
    recipient.hand.push(card("Dress Down"));
    let mut game = Game::new([actor, recipient]);
    game.phase = Phase::Main2;
    game.advance().unwrap();
    game.resolve_top().unwrap();
    let altar = permanent(&game, Two, 0);
    let donated = permanent(&game, Two, 1);
    game.cast_without_paying(One, 0, Target::Player(Two))
        .unwrap();
    assert!(game.resolve_creature_sacrifice(donated.id).is_err());
    game.resolve_top().unwrap();
    assert!(!body(&game, donated).can_be_sacrificed());
    game.cast_without_paying(Two, 0, Target::None).unwrap();
    game.resolve_top().unwrap();
    assert!(body(&game, donated).can_be_sacrificed());
    assert!(body(&game, donated).is_goaded_by(One));
    println!("TRACE commander-pairs|jon-sacrifice-layer|before|false|after|true|goaded|true");
    game.activate_mana(Two, altar.id, Color::Colorless, Some(donated.id))
        .unwrap();
    assert_eq!(game.player(Two).mana_pool.len(), 2);
    assert!(
        game.player(One)
            .graveyard
            .iter()
            .any(|card| card.name == "Grizzly Bears")
    );
}

#[test]
fn donating_marjhan_to_a_player_with_no_island_repeats_a_mandatory_trigger() {
    let mut game = Game::new([
        player(&["Jon Irenicus, Shattered One", "Marjhan", "Island"]),
        Player::default(),
    ]);
    game.phase = Phase::Main2;
    game.advance().unwrap();
    game.resolve_top().unwrap();
    let mut resolutions = 0;
    while game.outcome == Outcome::InProgress && game.stack_size() > 0 && resolutions < 65 {
        game.resolve_top().unwrap();
        resolutions += 1;
    }
    assert_eq!(game.outcome, Outcome::Draw);
    assert_eq!(resolutions, 50);
    assert_eq!(game.player(Two).battlefield[0].card.name, "Marjhan");
    println!("TRACE commander-pairs|jon-state-loop|draw|true|resolutions|{resolutions}|gift|true");
}

#[test]
fn marjhan_retriggers_a_countered_state_trigger_while_its_controller_has_no_island() {
    let mut opponent = player(&["Island"]);
    opponent.hand.push(card("Stifle"));
    let mut game = Game::new([player(&["Marjhan"]), opponent]);
    game.phase = Phase::Main1;
    game.check_state_effects();
    game.check_state_effects();
    assert_eq!(game.stack_size(), 1);
    let trigger = game.abilities_on_stack().next().unwrap();
    assert_eq!(
        (trigger.controller, trigger.kind),
        (One, AbilityKind::Triggered)
    );
    game.cast_with_priority(Two, CastFrom::Hand(0), Target::Ability(trigger.id), 0)
        .unwrap();
    game.resolve_top().unwrap();
    assert_eq!(game.stack_size(), 1);
    assert_ne!(game.abilities_on_stack().next().unwrap().id, trigger.id);
    game.resolve_top().unwrap();
    assert_eq!(game.player(One).graveyard[0].name, "Marjhan");
    println!("TRACE commander-pairs|marjhan-state|initial|1|retriggers|1|sacrificed|true");
}

#[test]
fn marjhan_still_sacrifices_when_an_island_enters_after_the_state_trigger() {
    let mut actor = player(&["Marjhan", "Flooded Strand"]);
    actor.library.push(card("Island"));
    let mut game = Game::new([actor, Player::default()]);
    game.phase = Phase::Main1;
    game.check_state_effects();
    let fetch = permanent(&game, One, 1);
    game.activate_basic_land_search(One, fetch.id).unwrap();
    game.resolve_basic_land_search(Some(0)).unwrap();
    assert_eq!(game.stack_size(), 1);
    game.resolve_top().unwrap();
    assert_eq!(game.player(One).battlefield[0].card.name, "Island");
    assert!(
        game.player(One)
            .graveyard
            .iter()
            .any(|c| c.name == "Marjhan")
    );
    println!("TRACE commander-pairs|marjhan-fetched-island|island|true|sacrificed|true");
}

#[test]
fn state_sacrifice_only_counts_qualifying_permanents_its_controller_controls() {
    for (host, required) in [
        ("Covetous Dragon", "Sol Ring"),
        ("Emperor Crocodile", "Grizzly Bears"),
    ] {
        let mut game = Game::new([player(&[host, required]), player(&[required])]);
        game.check_state_effects();
        assert_eq!(game.stack_size(), 0);
        let support = permanent(&game, One, 1);
        game.move_from_battlefield(One, support.id, Destination::Graveyard)
            .unwrap();
        assert_eq!(game.stack_size(), 1);
        game.resolve_top().unwrap();
        assert!(
            game.player(One)
                .graveyard
                .iter()
                .any(|card| card.name == host)
        );
        assert_eq!(game.player(Two).battlefield.len(), 1);
        println!("TRACE commander-pairs|state-sacrifice-presence|{host}|pending|1|sacrificed|true");
    }
}

#[test]
fn marjhan_requires_an_island_to_attack_and_its_own_upkeep_to_pay_for_untapping() {
    let mut actor = player(&["Marjhan", "Grizzly Bears", "Island", "Island"]);
    actor.battlefield[0].tapped = true;
    actor.library.push(card("Island"));
    let mut game = Game::new([actor.clone(), Player::default()]);
    let source = permanent(&game, One, 0);
    let fodder = permanent(&game, One, 1);
    let untap = ability(source, 0, Targets::All);
    game.phase = Phase::Main1;
    assert!(
        game.activate_board_ability_sacrificing(untap, &[fodder.id])
            .is_err()
    );
    game.phase = Phase::End;
    game.advance().unwrap();
    assert_eq!(game.active, Two);
    assert!(
        game.activate_board_ability_sacrificing(untap, &[fodder.id])
            .is_err()
    );
    game.phase = Phase::End;
    game.advance().unwrap();
    assert!(body(&game, source).tapped);
    let mut simulated = game.clone();
    forge_native::duel::play_ai_phase(
        &mut simulated,
        &forge_native::ai_timeout::Sessions::default(),
        &[forge_native::duel::AiPolicy::default(); 2],
        42,
    )
    .unwrap();
    assert!(!body(&simulated, source).tapped);
    assert_eq!(simulated.player(One).graveyard[0].name, "Grizzly Bears");
    game.activate_board_ability_sacrificing(untap, &[fodder.id])
        .unwrap();
    assert!(body(&game, source).tapped);
    assert_eq!(game.player(One).graveyard[0].name, "Grizzly Bears");
    game.resolve_top().unwrap();
    assert!(!body(&game, source).tapped);
    println!("TRACE commander-pairs|marjhan-untap|ordinary|false|sacrifice|true|ability|true");

    game.phase = Phase::Main1;
    game.advance().unwrap();
    assert!(game.clone().declare_attackers(&[0], |_| true).is_err());
    assert!(!forge_native::duel::choose_attackers(&game, One).contains(&0));
    actor.battlefield[0].tapped = false;
    let mut with_island = Game::new([actor, player(&["Volcanic Island"])]);
    with_island.phase = Phase::Main1;
    with_island.advance().unwrap();
    with_island.declare_attackers(&[0], |_| true).unwrap();
    println!("TRACE commander-pairs|marjhan-attack|no-island|false|nonbasic-island|true");
}

#[test]
fn marjhan_checks_the_chosen_defenders_lands_in_multiplayer() {
    use forge_native::game::{CombatDefender, TableAttack};

    let mut actor = player(&["Marjhan", "Island"]);
    actor.battlefield[0].summoning_sick = false;
    let mut game = Game::before_table_play(
        vec![actor, player(&["Forest"]), player(&["Volcanic Island"])],
        One,
        &[None; 3],
    )
    .unwrap();
    game.phase = Phase::Main1;
    game.advance().unwrap();
    let attacker = permanent(&game, One, 0);
    assert!(
        game.declare_table_attackers(&[TableAttack {
            attacker,
            defender: CombatDefender::Player(Two),
        }])
        .is_err()
    );
    game.declare_table_attackers(&[TableAttack {
        attacker,
        defender: CombatDefender::Player(Seat::Three),
    }])
    .unwrap();
}

#[test]
fn marjhan_damages_an_attacking_nonflier_and_loses_power_only_on_resolution() {
    let mut game = Game::with_starting_player(
        [
            player(&["Marjhan", "Island", "Island"]),
            player(&["Grizzly Bears", "Pearled Unicorn", "Wind Drake"]),
        ],
        Two,
    );
    let source = permanent(&game, One, 0);
    let bear = permanent(&game, Two, 0);
    let unicorn = permanent(&game, Two, 1);
    let flier = permanent(&game, Two, 2);
    game.phase = Phase::Main1;
    assert!(
        game.activate_board_ability(ability(source, 1, Targets::One(bear)))
            .is_err()
    );
    game.advance().unwrap();
    game.declare_attackers(&[0, 2], |_| true).unwrap();
    for ineligible in [unicorn, flier] {
        assert!(
            game.activate_board_ability(ability(source, 1, Targets::One(ineligible)))
                .is_err()
        );
    }
    game.activate_board_ability(ability(source, 1, Targets::One(bear)))
        .unwrap();
    assert_eq!(body(&game, source).power_toughness(), Some((8, 8)));
    let mut disappeared = game.clone();
    disappeared
        .move_from_battlefield(Two, bear.id, Destination::Hand)
        .unwrap();
    disappeared.resolve_top().unwrap();
    assert_eq!(body(&disappeared, source).power_toughness(), Some((8, 8)));
    game.resolve_top().unwrap();
    assert_eq!(body(&game, source).power_toughness(), Some((7, 8)));
    assert_eq!(body(&game, bear).marked_damage(), 1);
    println!("TRACE commander-pairs|marjhan-damage|damage|1|power|7|lost-target-power|8");
}

#[test]
fn howlsquad_speed_and_umbral_mantle_follow_combat_and_payment_timing() {
    let mut actor = player(&[
        "Howlsquad Heavy",
        "Umbral Mantle",
        "Goblin Piker",
        "Grizzly Bears",
    ]);
    actor.hand.push(card("Lightning Bolt"));
    let mut game = Game::new([actor, Player::default()]);
    let heavy = permanent(&game, One, 0);
    let mantle = permanent(&game, One, 1);
    assert_eq!((game.player(One).speed(), game.stack_size()), (1, 0));
    assert!(game.activate_mana(One, heavy.id, Color::Red, None).is_err());
    let mut before_max = game.clone();
    before_max.phase = Phase::Main1;
    assert!(before_max.cast_main(0, Target::Player(Two)).is_err());
    println!("TRACE commander-pairs|howlsquad-start|speed|1|stack|0|mana|false");

    game.phase = Phase::End;
    game.advance().unwrap();
    assert_eq!(game.active, Two);
    game.set_life_total(Two, 19);
    assert_eq!(game.stack_size(), 0);
    game.phase = Phase::End;
    game.advance().unwrap();
    assert_eq!(game.active, One);
    game.set_life_total(One, 19);
    assert_eq!(game.stack_size(), 0);
    game.set_life_total(Two, 18);
    game.set_life_total(Two, 17);
    assert_eq!((game.player(One).speed(), game.stack_size()), (1, 1));
    game.resolve_top().unwrap();
    game.set_life_total(Two, 16);
    assert_eq!((game.player(One).speed(), game.stack_size()), (2, 0));
    println!("TRACE commander-pairs|howlsquad-speed|pending|1|resolved|2|repeat|0");

    for (life, speed) in [(15, 3), (14, 4)] {
        next_own_upkeep(&mut game);
        game.set_life_total(Two, life);
        game.resolve_top().unwrap();
        assert_eq!(game.player(One).speed(), speed);
    }
    next_own_upkeep(&mut game);
    game.set_life_total(Two, 13);
    assert_eq!(game.stack_size(), 0);
    game.phase = Phase::Main1;
    let mut automatic_payment = game.clone();
    automatic_payment.cast_main(0, Target::Player(Two)).unwrap();
    assert!(body(&automatic_payment, heavy).tapped);
    assert_eq!(automatic_payment.player(One).mana_pool.len(), 1);
    println!("TRACE commander-pairs|howlsquad-max|speed|4|new-turn-trigger|0");

    assert!(body(&game, heavy).card.board_abilities.is_empty());
    game.equip(mantle.id, heavy.id).unwrap();
    game.resolve_top().unwrap();
    assert!(
        game.activate_board_ability(ability(heavy, 0, Targets::All))
            .is_err()
    );
    game.advance().unwrap();
    game.resolve_top().unwrap();
    let goblins = tokens(&game, One, "Goblin");
    assert_eq!(goblins.len(), 1);
    let token = goblins[0];
    assert_eq!(body(&game, token).power_toughness(), Some((1, 1)));
    assert!(body(&game, token).has_haste() && body(&game, token).must_attack());
    assert!(game.clone().declare_attackers(&[], |_| true).is_err());
    println!("TRACE commander-pairs|howlsquad-token|count|1|haste|true|must-attack|true");

    game.activate_mana(One, heavy.id, Color::Red, None).unwrap();
    assert_eq!(game.player(One).mana_pool.len(), 3);
    assert!(body(&game, heavy).tapped);
    game.activate_board_ability(ability(heavy, 0, Targets::All))
        .unwrap();
    assert!(!body(&game, heavy).tapped);
    assert_eq!(body(&game, heavy).power_toughness(), Some((2, 3)));
    assert_eq!(game.player(One).mana_pool.len(), 0);
    println!("TRACE commander-pairs|umbral-payment|produced|3|remaining|0|tapped|false|power|2");

    game.move_from_battlefield(One, mantle.id, Destination::Graveyard)
        .unwrap();
    game.resolve_top().unwrap();
    assert_eq!(body(&game, heavy).power_toughness(), Some((4, 5)));
    assert!(body(&game, heavy).card.board_abilities.is_empty());
    println!("TRACE commander-pairs|umbral-pump|power|4|toughness|5|grant|false");

    let token_index = game
        .player(One)
        .battlefield
        .iter()
        .position(|b| b.id == token.id)
        .unwrap();
    game.declare_attackers(&[token_index], |_| true).unwrap();
    game.advance().unwrap();
    game.advance().unwrap();
    assert_eq!(game.phase, Phase::Main2);
    assert!(!body(&game, token).must_attack());
    println!("TRACE commander-pairs|howlsquad-end-combat|must-attack|false");
}

#[test]
fn countering_the_speed_trigger_uses_the_turns_activation_after_its_source_leaves() {
    let mut opponent = player(&["Island"]);
    opponent.hand.push(card("Stifle"));
    let mut game = Game::new([player(&["Howlsquad Heavy"]), opponent]);
    game.phase = Phase::Main1;
    let heavy = permanent(&game, One, 0);
    game.move_from_battlefield(One, heavy.id, Destination::Graveyard)
        .unwrap();
    game.set_life_total(Two, 19);
    let trigger = game.abilities_on_stack().next().unwrap();
    assert_eq!(
        (trigger.controller, trigger.kind),
        (One, AbilityKind::Triggered)
    );
    game.cast_with_priority(Two, CastFrom::Hand(0), Target::Ability(trigger.id), 0)
        .unwrap();
    game.resolve_top().unwrap();
    assert_eq!((game.player(One).speed(), game.stack_size()), (1, 0));
    game.set_life_total(Two, 18);
    assert_eq!(game.stack_size(), 0);
    next_own_upkeep(&mut game);
    game.set_life_total(Two, 17);
    game.resolve_top().unwrap();
    assert_eq!(game.player(One).speed(), 2);
    println!("TRACE commander-pairs|counter-speed|speed|1|repeat|0|next|2");
}

#[test]
fn max_speed_can_unlock_fixed_mana_alongside_an_existing_ability() {
    let mut game = Game::new([
        player(&["Muraganda Raceway", "Endrider Catalyzer"]),
        Player::default(),
    ]);
    let raceway = permanent(&game, One, 0);
    let catalyzer = permanent(&game, One, 1);
    assert!(
        game.activate_mana_filter(One, raceway.id, 0, &[Color::Colorless; 2])
            .is_err()
    );
    assert!(
        game.activate_mana(One, catalyzer.id, Color::Red, None)
            .is_err()
    );
    game.activate_mana(One, raceway.id, Color::Colorless, None)
        .unwrap();
    assert_eq!(game.player(One).mana_pool.len(), 1);

    for speed in 2..=4 {
        next_own_upkeep(&mut game);
        game.set_life_total(Two, 20 - speed);
        game.resolve_top().unwrap();
    }
    game.activate_mana_filter(One, raceway.id, 0, &[Color::Colorless; 2])
        .unwrap();
    game.activate_mana(One, catalyzer.id, Color::Red, None)
        .unwrap();
    assert_eq!(
        game.player(One).mana_pool,
        [Color::Colorless, Color::Colorless, Color::Red, Color::Red].map(|c| 1 << c as u8)
    );
    println!("TRACE commander-pairs|max-speed-fixed-mana|before|1|colorless|2|red|2");
}

#[test]
fn greater_good_uses_sacrifice_power_and_chariot_triggers_once_for_the_discard() {
    let mut actor = player(&[
        "Greater Good",
        "Cryptcaller Chariot",
        "Glorious Anthem",
        "Grizzly Bears",
    ]);
    actor.battlefield[3].plus_one_counters = 2;
    actor.hand.extend([card("Forest"), card("Island")]);
    actor.library.extend(
        [
            "Forest", "Mountain", "Plains", "Island", "Swamp", "Wastes", "Mountain",
        ]
        .map(card),
    );
    let mut game = Game::new([actor, player(&["Cryptcaller Chariot"])]);
    game.phase = Phase::Main1;
    assert_eq!(
        game.player(One).battlefield[3].signed_power_toughness(),
        Some((5, 5))
    );
    let bears = permanent(&game, One, 3);
    let source = ability(permanent(&game, One, 0), 0, Targets::All);
    assert!(
        game.activate_board_ability_sacrificing(source, &[source.source.id])
            .is_err()
    );
    game.activate_board_ability_sacrificing(source, &[bears.id])
        .unwrap();
    assert_eq!(game.player(One).graveyard.len(), 1);
    assert_eq!(game.player(One).graveyard[0].name, "Grizzly Bears");
    assert_eq!(game.player(One).library.len(), 7);
    assert_eq!(game.stack_size(), 1);
    println!("TRACE commander-pairs|greater-good-cost|sacrificed|true|drawn|0|stack|1");

    game.destroy_permanent(permanent(&game, One, 2), false)
        .unwrap();
    assert!(
        game.resolve_top_choosing_discards(|_, _| vec![0, 0, 1])
            .is_err()
    );
    assert_eq!(game.player(One).library.len(), 7);
    assert_eq!(game.player(One).hand.len(), 2);
    assert_eq!(game.stack_size(), 1);
    game.resolve_top_choosing_discards(|hand, count| {
        assert_eq!(count, 3);
        assert_eq!(hand.len(), 7);
        assert_eq!(hand[2].name, "Mountain");
        assert_eq!(hand[3].name, "Wastes");
        vec![0, 2, 3]
    })
    .unwrap();
    assert_eq!(game.player(One).library.len(), 2);
    assert_eq!(game.player(One).hand.len(), 4);
    assert_eq!(game.stack_size(), 1);
    assert!(tokens(&game, One, "Zombie").is_empty());
    println!(
        "TRACE commander-pairs|greater-good-discard|drawn|5|discarded|3|remaining|4|triggers|1"
    );

    let mut departed = game.clone();
    departed
        .destroy_permanent(permanent(&departed, One, 1), false)
        .unwrap();
    departed.resolve_stack().unwrap();
    assert_eq!(tokens(&departed, One, "Zombie").len(), 3);

    game.resolve_stack().unwrap();
    let zombies = tokens(&game, One, "Zombie");
    assert_eq!(zombies.len(), 3);
    assert!(zombies.iter().all(|z| {
        let body = game
            .player(One)
            .battlefield
            .iter()
            .find(|b| b.id == z.id)
            .unwrap();
        body.tapped && body.power_toughness() == Some((2, 2))
    }));
    assert!(tokens(&game, Two, "Zombie").is_empty());
    println!("TRACE commander-pairs|chariot-zombies|count|3|tapped|3|opposing|0");
}

#[test]
fn negative_sacrifice_power_draws_zero_and_madness_counts_in_the_discard_batch() {
    let mut actor = player(&["Greater Good", "Cryptcaller Chariot", "Ornithopter"]);
    actor.battlefield[2].minus_one_counters = 1;
    actor.hand.extend([card("Fiery Temper"), card("Mountain")]);
    actor.library.push(card("Forest"));
    let mut game = Game::new([actor, Player::default()]);
    game.phase = Phase::Main1;
    let source = ability(permanent(&game, One, 0), 0, Targets::All);
    game.activate_board_ability_sacrificing(source, &[permanent(&game, One, 2).id])
        .unwrap();
    game.resolve_top_choosing_discards(|hand, count| {
        assert_eq!((hand.len(), count), (2, 2));
        vec![0, 1]
    })
    .unwrap();
    assert_eq!(game.player(One).library.len(), 1);
    assert!(game.player(One).hand.is_empty());
    assert_eq!(game.player(One).exile[0].name, "Fiery Temper");
    assert_eq!(game.stack_size(), 2);
    game.resolve_stack().unwrap();
    assert_eq!(tokens(&game, One, "Zombie").len(), 2);
}

#[test]
fn separate_discard_costs_each_trigger_the_chariot() {
    let mut actor = player(&["Cryptcaller Chariot", "Wild Mongrel"]);
    actor.hand.extend([card("Forest"), card("Mountain")]);
    let mut game = Game::new([actor, Player::default()]);
    let mongrel = permanent(&game, One, 1);
    for _ in 0..2 {
        game.activate_discard_pump(One, mongrel.id, 0, Color::Green)
            .unwrap();
    }
    assert_eq!(game.stack_size(), 4);
    game.resolve_stack().unwrap();
    assert_eq!(tokens(&game, One, "Zombie").len(), 2);
}

#[test]
fn random_discards_trigger_only_the_discarding_players_chariot() {
    let mut actor = player(&["Cryptcaller Chariot"]);
    actor.hand.push(card("Hymn to Tourach"));
    let mut victim = player(&["Cryptcaller Chariot"]);
    victim
        .hand
        .extend([card("Forest"), card("Mountain"), card("Swamp")]);
    let mut game = Game::new([actor, victim]);
    game.phase = Phase::Main1;
    game.cast_without_paying(One, 0, Two).unwrap();
    game.resolve_top().unwrap();
    assert_eq!(game.player(Two).hand.len(), 1);
    assert_eq!(game.stack_size(), 1);
    game.resolve_stack().unwrap();
    assert_eq!(tokens(&game, Two, "Zombie").len(), 2);
    assert!(tokens(&game, One, "Zombie").is_empty());
    println!(
        "TRACE commander-pairs|chariot-random|hand|1|triggers|1|victim-tokens|2|caster-tokens|0"
    );
}

#[test]
fn fortune_teller_levels_unlock_playing_the_top_card_and_make_top_free() {
    let talent = "Fortune Teller's Talent";
    let top = "Sensei's Divining Top";
    let mut actor = player(&[
        talent, top, "Island", "Island", "Island", "Island", "Island", "Island", "Island",
    ]);
    actor
        .library
        .extend([card("Forest"), card("Mountain"), card("Island")]);
    actor.hand.extend([card("Ornithopter"), card(top)]);
    let mut enemy = Player::default();
    enemy.hand.push(card("Stifle"));
    let mut game = Game::new([actor, enemy]);
    game.phase = Phase::Main1;
    let class = permanent(&game, One, 0);
    let level_two = ability(class, 0, Targets::All);
    let level_three = ability(class, 1, Targets::All);
    let levels = |game: &Game| game.player(One).battlefield[0].class_level().unwrap();
    let tapped_lands = |game: &Game| {
        game.player(One)
            .battlefield
            .iter()
            .filter(|b| b.card.is_land() && b.tapped)
            .count()
    };
    assert_eq!(levels(&game), 1);
    assert_eq!(game.known_library_top(One, One).unwrap().name, "Island");
    assert!(game.known_library_top(One, Two).is_none());
    assert!(game.play_land_from_top().is_err());
    assert!(game.activate_board_ability(level_three).is_err());
    let mut wrong_turn = game.clone();
    wrong_turn.active = Two;
    assert!(wrong_turn.activate_board_ability(level_two).is_err());

    game.activate_board_ability(level_two).unwrap();
    assert_eq!(levels(&game), 1);
    assert_eq!(tapped_lands(&game), 4);
    let mut countered = game.clone();
    let target = countered.stack_targets().next_back().unwrap().1;
    countered.cast_without_paying(Two, 0, target).unwrap();
    countered.resolve_stack().unwrap();
    assert_eq!(levels(&countered), 1);
    assert_eq!(tapped_lands(&countered), 4);

    game.resolve_top().unwrap();
    assert_eq!(levels(&game), 2);
    assert!(game.play_land_from_top().is_err());
    println!("TRACE commander-pairs|talent-two|level|2|lands-tapped|4|may-play|false");
    game.cast_main(0, Target::None).unwrap();
    game.resolve_stack().unwrap();
    game.play_land_from_top().unwrap();
    assert_eq!(game.player(One).library.len(), 2);
    assert!(game.play_land_from_top().is_err());
    println!("TRACE commander-pairs|talent-land|library|2|lands-left|0");

    game.activate_top_draw(permanent(&game, One, 1)).unwrap();
    game.resolve_stack().unwrap();
    game.cast_from(CastFrom::LibraryTop, Target::None).unwrap();
    game.resolve_stack().unwrap();
    assert_eq!(tapped_lands(&game), 5);
    game.activate_board_ability(level_three).unwrap();
    assert_eq!(levels(&game), 2);
    game.resolve_top().unwrap();
    assert_eq!(levels(&game), 3);
    assert_eq!(tapped_lands(&game), 8);
    assert!(game.cast_main(0, Target::None).is_err());
    game.add_card_to_zone(One, PlayerZone::Battlefield, card("Island"));
    game.cast_main(0, Target::None).unwrap();
    game.resolve_stack().unwrap();
    assert_eq!(tapped_lands(&game), 9);
    println!("TRACE commander-pairs|talent-three|level|3|hand-mana|1|lands-tapped|9");

    let board = &game.player(One).battlefield;
    let source = permanent(
        &game,
        One,
        board.iter().position(|b| b.card.name == top).unwrap(),
    );
    game.activate_top_draw(source).unwrap();
    game.resolve_top().unwrap();
    assert_eq!(game.player(One).hand.last().unwrap().name, "Forest");
    game.cast_from(CastFrom::LibraryTop, Target::None).unwrap();
    game.resolve_stack().unwrap();
    assert_eq!(tapped_lands(&game), 9);
    assert!(game.player(One).library.is_empty());
    println!("TRACE commander-pairs|talent-top|drawn|Forest|lands-tapped|9|library|0");
}

#[test]
fn fortune_teller_reduction_preserves_colored_costs_and_top_permission_resets() {
    let talent = "Fortune Teller's Talent";
    let mut actor = player(&[
        talent, "Island", "Island", "Island", "Island", "Island", "Island", "Island", "Island",
    ]);
    actor
        .library
        .extend([card("Forest"), card("Mountain"), card("Divination")]);
    actor.hand.extend([card("Ornithopter"), card("Divination")]);
    let mut enemy = Player::default();
    enemy.library.push(card("Forest"));
    let mut game = Game::new([actor, enemy]);
    game.phase = Phase::Main1;
    let source = permanent(&game, One, 0);
    for level in 0..2 {
        game.activate_board_ability(ability(source, level, Targets::All))
            .unwrap();
        game.resolve_stack().unwrap();
    }
    assert!(game.cast_from(CastFrom::LibraryTop, Target::None).is_err());
    game.cast_main(0, Target::None).unwrap();
    game.resolve_stack().unwrap();
    assert!(game.cast_main(0, Target::None).is_err());
    game.cast_from(CastFrom::LibraryTop, Target::None).unwrap();
    game.resolve_stack().unwrap();
    assert!(
        game.player(One)
            .battlefield
            .iter()
            .filter(|b| b.card.is_land())
            .all(|b| b.tapped)
    );

    game.add_card_to_zone(One, PlayerZone::Library, card("Lightning Bolt"));
    next_own_upkeep(&mut game);
    assert_eq!(game.player(One).battlefield[0].class_level(), Some(3));
    let mut before_any_cast = game.clone();
    before_any_cast.add_card_to_zone(One, PlayerZone::Battlefield, card("Mountain"));
    assert!(
        before_any_cast
            .cast_from(CastFrom::LibraryTop, Target::Player(Two))
            .is_err()
    );
    game.phase = Phase::Main1;
    let seed = game.add_card_to_zone(One, PlayerZone::Hand, card("Ornithopter"));
    let seed_index = game
        .player(One)
        .hand
        .iter()
        .position(|c| c.game_id == Some(seed))
        .unwrap();
    game.cast_main(seed_index, Target::None).unwrap();
    game.resolve_stack().unwrap();
    assert!(
        game.cast_from(CastFrom::LibraryTop, Target::Player(Two))
            .is_err()
    );
    game.add_card_to_zone(One, PlayerZone::Battlefield, card("Mountain"));
    game.cast_from(CastFrom::LibraryTop, Target::Player(Two))
        .unwrap();
    game.resolve_stack().unwrap();
    assert_eq!(game.player(Two).life, 17);
}

#[test]
fn spawnsire_creates_mana_tokens_and_casts_chosen_eldrazi_on_the_opponents_turn() {
    use forge_native::game::{library_play, sideboard_play};

    let mut actor = player(&[
        "Spawnsire of Ulamog",
        "Training Grounds",
        "Island",
        "Island",
    ]);
    actor.sideboard = [
        "Ulamog, the Ceaseless Hunger",
        "Eldrazi Devastator",
        "Plains",
        "Grizzly Bears",
    ]
    .map(card)
    .into();
    let mut opponent = player(&["Forest", "Forest"]);
    opponent.sideboard.push(card("Eldrazi Devastator"));
    let opposing_sideboard = opponent.sideboard.len();
    let mut game = Game::with_starting_player([actor, opponent], Two);
    game.phase = Phase::Main1;
    let source = permanent(&game, One, 0);
    let play = ability(source, 0, Targets::All);
    assert!(game.activate_board_ability(play).is_err());
    game.activate_tokens(One, source.id).unwrap();
    assert!(tokens(&game, One, "Spawn").is_empty());
    game.resolve_top().unwrap();
    assert_eq!(tokens(&game, One, "Spawn").len(), 2);
    assert!(!game.player(One).battlefield[0].tapped);
    assert_eq!(
        game.player(One)
            .battlefield
            .iter()
            .filter(|b| b.tapped)
            .count(),
        2
    );
    println!("TRACE commander-pairs|spawnsire-tokens|spawn|2|lands-tapped|2|source-tapped|false");

    for _ in 0..16 {
        game.add_card_to_zone(One, PlayerZone::Battlefield, card("Island"));
    }
    game.activate_board_ability(play).unwrap();
    assert_eq!(
        game.player(One)
            .battlefield
            .iter()
            .filter(|b| b.tapped)
            .count(),
        18
    );
    assert!(tokens(&game, One, "Spawn").is_empty());
    assert_eq!(game.player(One).sideboard.len(), 4);
    assert!(game.sideboard_cast_options(Two).is_none());
    println!("TRACE commander-pairs|spawnsire-payment|spawn|0|lands-tapped|18|outside|4");

    let options = game.sideboard_cast_options(One).unwrap();
    assert_eq!(
        options.iter().map(|(_, c)| c.name).collect::<Vec<_>>(),
        ["Ulamog, the Ceaseless Hunger", "Eldrazi Devastator"]
    );
    let casts = [options[0].0, options[1].0].map(|card| sideboard_play::Cast {
        card,
        spell: library_play::Cast::default(),
    });
    let mut declined = game.clone();
    declined.resolve_sideboard_casts(One, &[]).unwrap();
    assert_eq!(declined.player(One).sideboard.len(), 4);
    assert_eq!(declined.stack_size(), 0);

    let mut automatic = game.clone();
    automatic.resolve_top().unwrap();
    assert_eq!(automatic.player(One).sideboard.len(), 2);
    assert_eq!(automatic.stack_size(), 3);

    let foreign = sideboard_play::Cast {
        card: game.player(Two).sideboard[0].game_id.unwrap(),
        ..casts[1]
    };
    for invalid in [[casts[0], casts[0]], [casts[0], foreign]] {
        assert!(game.resolve_sideboard_casts(One, &invalid).is_err());
        assert_eq!(game.player(One).sideboard.len(), 4);
        assert_eq!(game.stack_size(), 1);
    }
    let mut restricted = game.clone();
    restricted.add_card_to_zone(Two, PlayerZone::Battlefield, card("Drannith Magistrate"));
    assert!(restricted.resolve_sideboard_casts(One, &casts).is_err());
    restricted.resolve_top().unwrap();
    assert_eq!(restricted.player(One).sideboard.len(), 4);

    game.resolve_sideboard_casts(One, &casts).unwrap();
    assert_eq!(game.stack_size(), 3);
    assert_eq!(
        game.stack_cards().map(|c| c.name).collect::<Vec<_>>(),
        ["Ulamog, the Ceaseless Hunger", "Eldrazi Devastator"]
    );
    assert_eq!(game.player(One).sideboard.len(), 2);
    assert_eq!(game.player(Two).sideboard.len(), opposing_sideboard);
    game.choose_cast_exile_targets(&[permanent(&game, Two, 0), permanent(&game, Two, 1)])
        .unwrap();
    game.resolve_top().unwrap();
    assert_eq!(game.stack_size(), 2);
    assert_eq!(game.player(Two).exile.len(), 2);
    println!("TRACE commander-pairs|spawnsire-cast|spells|2|outside|2|foreign|1|exiled|2");
    game.resolve_stack().unwrap();
    for cast in casts {
        assert!(
            game.player(One)
                .battlefield
                .iter()
                .any(|b| b.card.game_id == Some(cast.card))
        );
    }
}

fn celebrant_tokens<'a, 'b>(game: &'b Game<'a>) -> Vec<&'b forge_native::game::InPlay<'a>> {
    game.player(One)
        .battlefield
        .iter()
        .filter(|b| b.card.is_token && b.card.name == "Combat Celebrant")
        .collect()
}

#[test]
fn rionya_counts_own_spells_at_resolution_and_celebrant_reopens_combat() {
    let mut actor = player(&["Rionya, Fire Dancer", "Combat Celebrant", "Mountain"]);
    actor.battlefield[1].plus_one_counters = 1;
    actor.battlefield[1].tapped = true;
    actor.battlefield[2].tapped = true;
    actor.hand.extend([
        card("Dragon Fodder"),
        card("Grizzly Bears"),
        card("Lightning Bolt"),
    ]);
    let mut defender = player(&["Grizzly Bears"]);
    defender.battlefield[0].tapped = true;
    defender.hand.push(card("Giant Growth"));
    let mut game = Game::new([actor, defender]);
    game.phase = Phase::Main1;
    for _ in 0..2 {
        game.cast_without_paying(One, 0, Target::None).unwrap();
        game.resolve_stack().unwrap();
    }
    game.advance().unwrap();
    let dancer = permanent(&game, One, 0);
    let original = permanent(&game, One, 1);
    let opposing = permanent(&game, Two, 0);
    assert!(game.choose_phase_trigger_targets(&[dancer]).is_err());
    assert!(game.choose_phase_trigger_targets(&[opposing]).is_err());
    game.choose_phase_trigger_targets(&[original]).unwrap();
    game.cast_without_paying(One, 0, Two).unwrap();
    game.cast_without_paying(
        Two,
        0,
        Target::Creature {
            controller: Two,
            id: opposing.id,
        },
    )
    .unwrap();
    game.resolve_stack().unwrap();
    let copies = celebrant_tokens(&game);
    assert_eq!(copies.len(), 3);
    assert!(
        copies
            .iter()
            .all(|b| b.has_haste() && b.plus_one_counters == 0)
    );
    println!("TRACE commander-pairs|rionya-count|copies|3|haste|true|counters|0");

    let index = game
        .player(One)
        .battlefield
        .iter()
        .position(|b| b.id == copies[0].id)
        .unwrap();
    game.declare_attackers(&[index], |_| true).unwrap();
    assert!(game.player(One).battlefield[1].tapped);
    assert_eq!(game.stack_size(), 1);
    game.resolve_top().unwrap();
    assert!(!game.player(One).battlefield[1].tapped);
    assert!(game.player(One).battlefield[2].tapped);
    assert!(game.player(One).battlefield[index].tapped);
    assert!(game.player(Two).battlefield[0].tapped);
    game.finish_declared_blocks(&[forge_native::game::Attack {
        attacker: index,
        blockers: vec![],
    }])
    .unwrap();
    game.advance().unwrap();
    assert_eq!(game.phase, Phase::Combat);
    println!(
        "TRACE commander-pairs|celebrant-extra|source-tapped|true|other-tapped|false|land-tapped|true|enemy-tapped|true|extra|true"
    );

    game.choose_phase_trigger_targets(&[original]).unwrap();
    game.resolve_stack().unwrap();
    assert_eq!(celebrant_tokens(&game).len(), 6);
    println!("TRACE commander-pairs|rionya-extra|copies|6");
    game.combat(&[]).unwrap();
    game.advance().unwrap();
    assert_eq!(game.phase, Phase::Main2);
    game.advance().unwrap();
    assert_eq!(game.phase, Phase::End);
    assert_eq!(celebrant_tokens(&game).len(), 6);
    game.resolve_stack().unwrap();
    assert!(celebrant_tokens(&game).is_empty());
    assert_eq!(
        game.player(One).battlefield[1].card.name,
        "Combat Celebrant"
    );
    println!("TRACE commander-pairs|rionya-end|tokens|0|original|true");
}

#[test]
fn exert_is_optional_and_only_available_once_per_permanent_each_turn() {
    let mut game = Game::new([
        player(&["Combat Celebrant", "Combat Celebrant"]),
        Player::default(),
    ]);
    game.phase = Phase::Combat;
    let first = permanent(&game, One, 0);
    let second = permanent(&game, One, 1);
    let fight = |game: &mut Game, index, next_phase| {
        game.finish_declared_blocks(&[forge_native::game::Attack {
            attacker: index,
            blockers: vec![],
        }])
        .unwrap();
        assert_eq!(game.phase, Phase::CombatEnd);
        game.advance().unwrap();
        assert_eq!(game.phase, next_phase);
    };
    game.begin_attacks(&[0], |id| id == first.id).unwrap();
    fight(&mut game, 0, Phase::Combat);
    game.begin_attacks(&[1], |id| id == second.id).unwrap();
    fight(&mut game, 1, Phase::Combat);
    assert!(!game.player(One).battlefield[0].tapped);
    game.declare_attackers(&[0], |_| panic!("already exerted this turn"))
        .unwrap();
    assert_eq!(game.stack_size(), 0);
    fight(&mut game, 0, Phase::Main2);

    next_own_upkeep(&mut game);
    assert!(game.player(One).battlefield.iter().all(|b| b.tapped));
    next_own_upkeep(&mut game);
    assert!(game.player(One).battlefield.iter().all(|b| !b.tapped));
    game.phase = Phase::Main1;
    game.advance().unwrap();
    game.declare_attackers(&[0], |_| false).unwrap();
    assert_eq!(game.stack_size(), 0);
    fight(&mut game, 0, Phase::Main2);
    next_own_upkeep(&mut game);
    assert!(!game.player(One).battlefield[0].tapped);
}

#[test]
fn table_attackers_choose_whether_to_exert() {
    use forge_native::game::{CombatDefender, TableAttack};

    let mut actor = player(&["Combat Celebrant", "Grizzly Bears"]);
    actor.battlefield[0].summoning_sick = false;
    actor.battlefield[1].tapped = true;
    let mut base = Game::before_table_play(
        vec![actor, Player::default(), Player::default()],
        One,
        &[None; 3],
    )
    .unwrap();
    base.phase = Phase::Main1;
    base.advance().unwrap();
    let attacker = permanent(&base, One, 0);
    let attacks = [TableAttack {
        attacker,
        defender: CombatDefender::Player(Seat::Three),
    }];
    for pay in [false, true] {
        let mut game = base.clone();
        game.declare_table_attackers_with(&attacks, |choice| {
            assert_eq!(choice, attacker);
            pay
        })
        .unwrap();
        assert_eq!(game.stack_size(), usize::from(pay));
        game.resolve_stack().unwrap();
        assert_eq!(game.player(One).battlefield[1].tapped, !pay);
    }
}

#[test]
fn tradewind_rider_taps_two_distinct_helpers() {
    let mut actor = player(&["Tradewind Rider", "Grizzly Bears", "Island"]);
    actor.hand.push(card("Pearled Unicorn"));
    let mut game = Game::new([actor, player(&["Grizzly Bears"])]);
    game.phase = Phase::Main1;
    game.put_from_hand_onto_battlefield(One, 0).unwrap();
    let rider = permanent(&game, One, 0);
    let ready = permanent(&game, One, 1);
    let sick = permanent(&game, One, 3);
    let target = permanent(&game, Two, 0);
    let play = ability(rider, 0, Targets::One(target));
    assert!(game.player(One).battlefield[3].summoning_sick);
    for invalid in [
        vec![ready.id],
        vec![ready.id, ready.id],
        vec![rider.id, sick.id],
        vec![ready.id, target.id],
    ] {
        assert!(game.activate_board_ability_tapping(play, &invalid).is_err());
        assert!(game.player(One).battlefield.iter().all(|body| !body.tapped));
        assert_eq!(game.stack_size(), 0);
    }
    game.activate_board_ability_tapping(play, &[ready.id, sick.id])
        .unwrap();
    assert_eq!(game.player(Two).battlefield.len(), 1);
    let board = &game.player(One).battlefield;
    assert!(board[0].tapped && board[1].tapped && board[3].tapped);
    assert!(!board[2].tapped);
    game.resolve_top().unwrap();
    assert_eq!(game.player(Two).hand[0].name, "Grizzly Bears");
    println!("TRACE commander-pairs|tradewind|rider|true|ready|true|sick|true|bounced|true");
}

#[test]
fn hazel_grants_linked_mana_to_food_until_it_leaves() {
    let mut actor = player(&["Swamp", "Swamp", "Swamp", "Swamp", "Sol Ring"]);
    actor.hand.push(card("Hazel's Brewmaster"));
    let mut opponent = Player::default();
    opponent.graveyard.push(card("Llanowar Elves"));
    let mut game = Game::new([actor, opponent]);
    game.phase = Phase::Main1;
    game.cast_main(0, Target::None).unwrap();
    game.resolve_top().unwrap();
    let donor = GraveyardCard {
        owner: Two,
        id: game.player(Two).graveyard[0].graveyard_id.unwrap(),
    };
    game.choose_entry_graveyard_targets(&[donor]).unwrap();
    game.resolve_top().unwrap();
    assert_eq!(game.player(Two).exile[0].name, "Llanowar Elves");
    let food = tokens(&game, One, "Food");
    assert_eq!(food.len(), 1);
    assert!(
        game.activate_mana(One, permanent(&game, One, 4).id, Color::Green, None)
            .is_err()
    );
    game.activate_mana(One, food[0].id, Color::Green, None)
        .unwrap();
    assert_eq!(game.player(One).mana_pool.len(), 1);
    println!("TRACE commander-pairs|hazel-entry|food|1|exiled|true|green|1");

    next_own_upkeep(&mut game);
    game.phase = Phase::Main1;
    game.advance().unwrap();
    game.declare_attackers(&[5], |_| true).unwrap();
    game.resolve_top().unwrap();
    let food = tokens(&game, One, "Food");
    assert_eq!(food.len(), 2);
    game.move_from_battlefield(One, permanent(&game, One, 5).id, Destination::Hand)
        .unwrap();
    assert!(
        game.activate_mana(One, food[1].id, Color::Green, None)
            .is_err()
    );
    println!("TRACE commander-pairs|hazel-attack|food|2|grant-after-leaving|false");
}

#[test]
fn stash_and_revel_grant_and_win_at_the_treasure_threshold() {
    let mut actor = player(&["Bootleggers' Stash", "Revel in Riches", "Grizzly Bears"]);
    for _ in 0..9 {
        actor.put_in_play(card("Forest"));
    }
    let mut game = Game::new([
        actor,
        player(&["Grizzly Bears", "Pearled Unicorn", "Forest"]),
    ]);
    game.phase = Phase::Main1;
    assert!(
        game.activate_board_ability(ability(permanent(&game, Two, 2), 0, Targets::All))
            .is_err()
    );
    for i in 3..11 {
        game.activate_board_ability(ability(permanent(&game, One, i), 0, Targets::All))
            .unwrap();
        game.resolve_top().unwrap();
    }
    assert_eq!(tokens(&game, One, "Treasure").len(), 8);
    game.move_from_battlefield(One, permanent(&game, One, 0).id, Destination::Hand)
        .unwrap();
    let unused = permanent(&game, One, 10);
    assert!(
        game.activate_board_ability(ability(unused, 0, Targets::All))
            .is_err()
    );
    game.activate_mana(One, unused.id, Color::Green, None)
        .unwrap();
    println!(
        "TRACE commander-pairs|stash|treasure|8|opposing-grant|false|grant-after-leaving|false|green|1"
    );

    game.destroy_permanent(permanent(&game, One, 1), false)
        .unwrap();
    assert_eq!(game.stack_size(), 0);
    game.destroy_permanent(permanent(&game, Two, 0), false)
        .unwrap();
    game.resolve_top().unwrap();
    assert_eq!(tokens(&game, One, "Treasure").len(), 9);
    let mut below = game.clone();
    next_own_upkeep(&mut below);
    assert_eq!(below.stack_size(), 0);

    game.destroy_permanent(permanent(&game, Two, 0), false)
        .unwrap();
    game.resolve_top().unwrap();
    let treasures = tokens(&game, One, "Treasure");
    assert_eq!(treasures.len(), 10);
    next_own_upkeep(&mut game);
    assert_eq!(game.stack_size(), 1);
    let mut interrupted = game.clone();
    interrupted
        .move_from_battlefield(One, treasures[0].id, Destination::Graveyard)
        .unwrap();
    interrupted.resolve_top().unwrap();
    assert_eq!(interrupted.outcome, Outcome::InProgress);
    game.resolve_top().unwrap();
    assert_eq!(game.outcome, Outcome::Win(One));
    println!(
        "TRACE commander-pairs|revel|own-death|0|opposing-deaths|2|nine-trigger|false|interrupted-win|false|win|true"
    );
}

#[test]
fn revel_sees_opposing_creatures_die_alongside_it() {
    let mut actor = player(&["Revel in Riches", "Grizzly Bears"]);
    for _ in 0..6 {
        actor.put_in_play(card("Plains"));
    }
    actor.hand.push(card("Planar Cleansing"));
    let mut game = Game::new([actor, player(&["Grizzly Bears", "Pearled Unicorn"])]);
    game.phase = Phase::Main1;
    game.cast_main(0, Target::None).unwrap();
    game.resolve_top().unwrap();
    let queued = game.stack_size();
    assert_eq!(queued, 2);
    assert!(
        game.player(One)
            .graveyard
            .iter()
            .any(|c| c.name == "Revel in Riches")
    );
    game.resolve_stack().unwrap();
    let treasure = tokens(&game, One, "Treasure").len();
    assert_eq!(treasure, 2);
    println!("TRACE commander-pairs|revel-sweep|triggers|{queued}|treasure|{treasure}");
}

#[test]
fn altered_ego_starts_an_optional_scalelord_chain_with_paid_x() {
    let mut actor = player(&[
        "Enduring Scalelord",
        "Hardened Scales",
        "Forest",
        "Island",
        "Wastes",
        "Wastes",
        "Wastes",
        "Wastes",
        "Wastes",
    ]);
    actor.battlefield[0].plus_one_counters = 2;
    actor.hand.push(card("Altered Ego"));
    let mut game = Game::new([actor, Player::default()]);
    game.phase = Phase::Main1;
    game.cast_from_x(CastFrom::Hand(0), Target::None, 3)
        .unwrap();
    let mut declined = game.clone();
    declined.resolve_clone(None).unwrap();
    assert_eq!(declined.player(One).graveyard[0].name, "Altered Ego");
    assert_eq!(declined.stack_size(), 0);

    game.resolve_clone(Some(permanent(&game, One, 0))).unwrap();
    let copy = game.player(One).battlefield.last().unwrap();
    assert_eq!(copy.physical_card().name, "Altered Ego");
    assert_eq!(copy.card.name, "Enduring Scalelord");
    assert_eq!(copy.plus_one_counters, 4);
    assert_eq!(game.player(One).battlefield[0].plus_one_counters, 2);
    assert_eq!(game.stack_size(), 1);
    println!("TRACE commander-pairs|altered-ego|copied|true|original|2|copy-counters|4|triggers|1");

    let mut auto = game.clone();
    auto.resolve_stack().unwrap();
    assert_eq!(auto.stack_size(), 0);
    assert!(auto.player(One).battlefield[0].power_toughness().unwrap().0 >= 20);
    assert!(
        auto.player(One)
            .battlefield
            .last()
            .unwrap()
            .power_toughness()
            .unwrap()
            .0
            >= 20
    );

    game.resolve_optional_permanent_trigger(true).unwrap();
    assert_eq!(game.stack_size(), 1);
    game.resolve_optional_permanent_trigger(true).unwrap();
    assert_eq!(game.stack_size(), 1);
    game.resolve_optional_permanent_trigger(false).unwrap();
    let board = &game.player(One).battlefield;
    assert_eq!(board[0].plus_one_counters, 4);
    assert_eq!(board.last().unwrap().plus_one_counters, 6);
    assert_eq!(game.stack_size(), 0);
    println!("TRACE commander-pairs|scalelord-chain|original|4|copy|6|pending|0");
}

#[test]
fn scalelord_triggers_once_per_recipient_of_a_counter_batch() {
    let mut actor = player(&[
        "Bristly Bill, Spine Sower",
        "Workhorse",
        "Enduring Scalelord",
        "Forest",
        "Forest",
        "Forest",
        "Forest",
        "Forest",
    ]);
    actor.battlefield[0].plus_one_counters = 1;
    let mut game = Game::new([actor, Player::default()]);
    game.phase = Phase::Main1;
    let source = permanent(&game, One, 0);
    game.activate_board_ability(ability(source, 0, Targets::All))
        .unwrap();
    game.resolve_top().unwrap();
    assert_eq!(game.stack_size(), 2);
    assert_eq!(game.player(One).battlefield[0].plus_one_counters, 2);
    assert_eq!(game.player(One).battlefield[1].plus_one_counters, 8);
    game.resolve_optional_permanent_trigger(false).unwrap();
    game.resolve_optional_permanent_trigger(true).unwrap();
    assert_eq!(game.player(One).battlefield[2].plus_one_counters, 1);
    assert_eq!(game.stack_size(), 0);
    println!("TRACE commander-pairs|scalelord-batch|triggers|2|accepted|1|counters|1");
}

#[test]
fn casey_and_red_terror_repeat_until_the_opponent_loses() {
    let mut opponent = Player::default();
    opponent.life = 6;
    let mut game = Game::new([
        player(&[
            "Casey Jones, Back Alley Brute",
            "The Red Terror",
            "Grizzly Bears",
            "Hardened Scales",
        ]),
        opponent,
    ]);
    game.phase = Phase::Main1;
    game.advance().unwrap();
    game.declare_attackers(&[0, 2], |_| true).unwrap();
    assert!(
        game.choose_triggered_counter_target(permanent(&game, One, 1))
            .is_err()
    );
    game.choose_triggered_counter_target(permanent(&game, One, 2))
        .unwrap();
    game.resolve_top().unwrap();
    assert_eq!(game.player(One).battlefield[2].plus_one_counters, 2);
    assert_eq!(game.stack_size(), 1);
    assert!(
        game.choose_triggered_damage_target(Target::Player(One))
            .is_err()
    );

    let mut without_casey = game.clone();
    without_casey
        .move_from_battlefield(One, permanent(&game, One, 0).id, Destination::Hand)
        .unwrap();
    without_casey.resolve_stack().unwrap();
    assert_eq!(without_casey.player(Two).life, 4);
    assert_eq!(
        without_casey.player(One).battlefield[0].plus_one_counters,
        2
    );

    let mut frozen_life = game.clone();
    frozen_life.add_card_to_zone(Two, PlayerZone::Battlefield, card("Platinum Emperion"));
    for _ in 0..110 {
        if frozen_life.outcome != Outcome::InProgress || frozen_life.stack_size() == 0 {
            break;
        }
        frozen_life.resolve_top().unwrap();
    }
    assert_eq!(frozen_life.player(Two).life, 6);
    assert_eq!(frozen_life.outcome, Outcome::Draw);
    println!("TRACE commander-pairs|casey-terror-frozen-life|life|6|draw|true");

    game.resolve_top().unwrap();
    assert_eq!(game.player(Two).life, 4);
    game.resolve_top().unwrap();
    assert_eq!(game.player(One).battlefield[1].plus_one_counters, 2);
    assert_eq!(game.stack_size(), 1);
    println!("TRACE commander-pairs|casey-terror|attacker|2|life|4|terror|2|next|1");
    game.resolve_stack().unwrap();
    assert_eq!(game.outcome, Outcome::Win(One));
    assert_eq!(game.player(Two).life, 0);
    assert_eq!(game.player(One).battlefield[1].plus_one_counters, 4);
    println!("TRACE commander-pairs|casey-terror-lethal|life|0|terror|4|win|true");
}

#[test]
fn red_terror_counts_one_source_once_across_multiple_recipients() {
    let mut actor = player(&["The Red Terror", "Mountain", "Mountain"]);
    actor.hand.push(card("Pyroclasm"));
    let mut game = Game::new([actor, player(&["Grizzly Bears", "Pearled Unicorn"])]);
    game.phase = Phase::Main1;
    game.cast_main(0, Target::None).unwrap();
    game.resolve_top().unwrap();
    assert_eq!(game.stack_size(), 1);
    assert_eq!(game.player(Two).graveyard.len(), 2);
    game.resolve_stack().unwrap();
    assert_eq!(game.player(One).battlefield[0].plus_one_counters, 1);
    println!("TRACE commander-pairs|terror-sweep|deaths|2|triggers|1|counters|1");
}

#[test]
fn casey_observes_who_placed_a_counter() {
    let mut opponent = player(&["Forest"]);
    opponent.hand.push(card("Battlegrowth"));
    let mut game = Game::with_starting_player(
        [
            player(&["Casey Jones, Back Alley Brute", "Grizzly Bears"]),
            opponent,
        ],
        Two,
    );
    game.phase = Phase::Main1;
    game.cast_main(
        0,
        Target::Creature {
            controller: One,
            id: permanent(&game, One, 1).id,
        },
    )
    .unwrap();
    game.resolve_top().unwrap();
    assert_eq!(game.player(One).battlefield[1].plus_one_counters, 1);
    assert_eq!(game.stack_size(), 0);
    println!("TRACE commander-pairs|casey-opposing-counter|counters|1|triggers|0");
}

#[test]
fn torgaar_pays_a_variable_cost_and_can_choose_one_player_or_none() {
    let mut actor = player(&[
        "Swamp",
        "Swamp",
        "Swamp",
        "Swamp",
        "Grizzly Bears",
        "Grizzly Bears",
    ]);
    actor.hand.push(card("Torgaar, Famine Incarnate"));
    let mut opponent = Player::default();
    opponent.starting_life = 41;
    opponent.life = 33;
    let mut game = Game::new([actor, opponent]);
    game.phase = Phase::Main1;
    let choice = [permanent(&game, One, 4).id, permanent(&game, One, 5).id];
    for rejected in [vec![], vec![choice[0]], vec![choice[0], choice[0]]] {
        assert!(
            game.cast_with_discount_sacrifices(One, CastFrom::Hand(0), Target::None, &rejected)
                .is_err()
        );
        assert_eq!(game.player(One).battlefield.len(), 6);
        assert!(game.player(One).battlefield.iter().all(|body| !body.tapped));
        assert!(game.player(One).graveyard.is_empty());
    }
    game.cast_with_discount_sacrifices(One, CastFrom::Hand(0), Target::None, &choice)
        .unwrap();
    assert_eq!(game.stack_cards().next().unwrap().x_paid, 2);
    assert_eq!(game.player(One).graveyard.len(), 2);
    assert!(game.player(One).battlefield.iter().all(|body| body.tapped));
    println!("TRACE commander-pairs|torgaar-cost|spent|4|sacrificed|2|x|2");
    game.resolve_top().unwrap();

    let mut declined = game.clone();
    declined.choose_entry_card_target(Target::None).unwrap();
    declined.resolve_stack().unwrap();
    assert_eq!(declined.player(Two).life, 33);

    game.choose_entry_card_target(Target::Player(Two)).unwrap();
    game.resolve_top().unwrap();
    assert_eq!(game.player(Two).life, 20);
    println!("TRACE commander-pairs|torgaar-life|starting|41|before|33|after|20|declined|33");
}

#[test]
fn torgaar_accounts_for_creatures_used_in_mana_payment() {
    let mut actor = player(&[
        "Phyrexian Tower",
        "Wastes",
        "Wastes",
        "Grizzly Bears",
        "Grizzly Bears",
        "Grizzly Bears",
    ]);
    actor.hand.push(card("Torgaar, Famine Incarnate"));
    let mut game = Game::new([actor, Player::default()]);
    game.phase = Phase::Main1;
    let all = [3, 4, 5].map(|i| permanent(&game, One, i).id);
    assert!(
        game.cast_with_discount_sacrifices(One, CastFrom::Hand(0), Target::None, &all)
            .is_err()
    );
    assert!(game.player(One).graveyard.is_empty());
    game.try_ai_cast(CastFrom::Hand(0), |_| Target::None)
        .unwrap();
    assert_eq!(game.stack_cards().next().unwrap().x_paid, 2);
    assert_eq!(game.player(One).graveyard.len(), 3);
    assert_eq!(game.player(One).battlefield.len(), 3);
    assert!(game.player(One).battlefield.iter().all(|body| body.tapped));

    let mut actor = player(&["Swamp", "Swamp", "Llanowar Elves", "Llanowar Elves"]);
    actor.hand.push(card("Torgaar, Famine Incarnate"));
    let mut game = Game::new([actor, Player::default()]);
    game.phase = Phase::Main1;
    let elves = [2, 3].map(|i| permanent(&game, One, i).id);
    game.cast_with_discount_sacrifices(One, CastFrom::Hand(0), Target::None, &elves)
        .unwrap();
    assert_eq!(game.player(One).graveyard.len(), 2);

    let mut actor = player(&[
        "Swamp",
        "Swamp",
        "Grizzly Bears",
        "Grizzly Bears",
        "Grizzly Bears",
        "Grizzly Bears",
    ]);
    actor.hand.push(card("Torgaar, Famine Incarnate"));
    let mut game = Game::new([actor, Player::default()]);
    game.phase = Phase::Main1;
    let creatures = [2, 3, 4, 5].map(|i| permanent(&game, One, i).id);
    game.cast_with_discount_sacrifices(One, CastFrom::Hand(0), Target::None, &creatures)
        .unwrap();
    assert_eq!(game.stack_cards().next().unwrap().x_paid, 4);
    assert_eq!(game.player(One).graveyard.len(), 4);
}

#[test]
fn torgaar_can_reduce_the_generic_commander_tax() {
    let mut actor = player(&["Swamp", "Swamp"]);
    for _ in 0..7 {
        actor.put_in_play(card("Grizzly Bears"));
    }
    let mut game = Game::commander_game(
        [actor, Player::default()],
        [
            vec![card("Torgaar, Famine Incarnate")],
            vec![card("Yargle, Glutton of Urborg")],
        ],
    )
    .unwrap();
    game.phase = Phase::Main1;
    let victims = [2, 3, 4, 5, 6, 7, 8].map(|i| permanent(&game, One, i).id);
    let cast = CastFrom::Command(0);
    game.cast_with_discount_sacrifices(One, cast, Target::None, &victims[..3])
        .unwrap();
    game.resolve_stack().unwrap();
    let torgaar = game.player(One).battlefield.last().unwrap().id;
    game.move_from_battlefield(One, torgaar, Destination::Graveyard)
        .unwrap();
    next_own_upkeep(&mut game);
    game.phase = Phase::Main1;
    assert!(
        game.cast_with_discount_sacrifices(One, cast, Target::None, &victims[3..6])
            .is_err()
    );
    assert_eq!(game.player(One).commanders[0].command_casts, 1);
    assert_eq!(game.player(One).battlefield.len(), 6);
    game.cast_with_discount_sacrifices(One, cast, Target::None, &victims[3..])
        .unwrap();
    assert_eq!(game.player(One).commanders[0].command_casts, 2);
    assert_eq!(game.player(One).battlefield.len(), 2);
    assert_eq!(game.stack_cards().next().unwrap().x_paid, 4);
}

#[test]
fn torgaar_at_full_life_meets_bloodletters_life_loss_replacement() {
    let mut actor = player(&["Bloodletter of Aclazotz"]);
    for _ in 0..8 {
        actor.put_in_play(card("Swamp"));
    }
    actor.hand.push(card("Torgaar, Famine Incarnate"));
    let mut opponent = Player::default();
    opponent.starting_life = 41;
    opponent.life = 41;
    let mut game = Game::new([actor, opponent]);
    game.phase = Phase::Main1;
    game.cast_main(0, Target::None).unwrap();
    assert_eq!(game.stack_cards().next().unwrap().x_paid, 0);
    assert_eq!(
        game.player(One).battlefield[0].card.name,
        "Bloodletter of Aclazotz"
    );
    game.resolve_stack().unwrap();
    assert_eq!(game.player(Two).life, -1);
    assert_eq!(game.outcome, Outcome::Win(One));
    println!("TRACE commander-pairs|torgaar-bloodletter|starting|41|life|-1|win|true");
}

#[test]
fn ghired_copies_this_turns_tokens_and_legionnaire_untaps_for_the_copies() {
    let mut actor = player(&[
        "Ghired, Mirror of the Wilds",
        "Sunstrike Legionnaire",
        "Plains",
        "Plains",
        "Forest",
        "Forest",
    ]);
    actor
        .hand
        .extend([card("Raise the Alarm"), card("Battlegrowth")]);
    let mut opponent = player(&["Grizzly Bears", "Serra Angel", "Plains", "Plains"]);
    opponent.hand.push(card("Raise the Alarm"));
    let mut game = Game::new([actor, opponent]);
    game.phase = Phase::Main1;
    let legionnaire = permanent(&game, One, 1);
    let tap = |target| ability(legionnaire, 0, Targets::One(target));
    let copy = |target| ability(legionnaire, 1, Targets::One(target));
    let bear = permanent(&game, Two, 0);
    let angel = permanent(&game, Two, 1);
    assert!(game.activate_board_ability(tap(angel)).is_err());
    game.activate_board_ability(tap(bear)).unwrap();
    game.resolve_top().unwrap();
    assert!(game.player(One).battlefield[1].tapped);
    assert!(game.player(Two).battlefield[0].tapped);
    println!("TRACE commander-pairs|sunstrike-tap|bear|true|angel-target|false");

    game.cast_with_priority(Two, CastFrom::Hand(0), Target::None, 0)
        .unwrap();
    game.resolve_top().unwrap();
    assert_eq!(game.stack_size(), 2);
    game.resolve_stack().unwrap();
    assert!(!game.player(One).battlefield[1].tapped);
    let enemy_soldiers = tokens(&game, Two, "Soldier");
    assert_eq!(enemy_soldiers.len(), 2);
    assert!(
        game.activate_board_ability(copy(enemy_soldiers[0]))
            .is_err()
    );
    println!(
        "TRACE commander-pairs|sunstrike-entry|opposing-tokens|2|triggers|2|tapped|false|enemy-copy-target|false"
    );

    game.cast_main(0, Target::None).unwrap();
    game.resolve_stack().unwrap();
    let soldier = tokens(&game, One, "Soldier")[0];
    game.cast_main(
        0,
        Target::Creature {
            controller: One,
            id: soldier.id,
        },
    )
    .unwrap();
    game.resolve_stack().unwrap();
    assert_eq!(
        game.player(One)
            .battlefield
            .iter()
            .find(|body| body.id == soldier.id)
            .unwrap()
            .plus_one_counters,
        1
    );
    game.activate_board_ability(copy(soldier)).unwrap();

    let mut lost_target = game.clone();
    lost_target.destroy_permanent(soldier, false).unwrap();
    lost_target.resolve_stack().unwrap();
    assert_eq!(tokens(&lost_target, One, "Soldier").len(), 1);

    let mut lost_grant = game.clone();
    lost_grant
        .move_from_battlefield(One, permanent(&game, One, 0).id, Destination::Hand)
        .unwrap();
    lost_grant.resolve_stack().unwrap();
    assert_eq!(tokens(&lost_grant, One, "Soldier").len(), 3);
    assert!(lost_grant.activate_board_ability(copy(soldier)).is_err());

    game.resolve_top().unwrap();
    assert_eq!(game.stack_size(), 1);
    assert!(game.player(One).battlefield[1].tapped);
    let token_copy = game.player(One).battlefield.last().unwrap();
    assert_eq!(token_copy.plus_one_counters, 0);
    assert!(!token_copy.has_haste());
    game.resolve_top().unwrap();
    assert_eq!(tokens(&game, One, "Soldier").len(), 3);
    assert!(!game.player(One).battlefield[1].tapped);
    println!(
        "TRACE commander-pairs|ghired-copy|soldiers|3|counters|0|haste|false|legionnaire-tapped|false"
    );

    game.activate_board_ability(tap(bear)).unwrap();
    game.resolve_top().unwrap();
    next_own_upkeep(&mut game);
    assert_eq!(tokens(&game, One, "Soldier").len(), 3);
    assert!(game.player(One).battlefield[1].tapped);
    let ghired_copy = ability(permanent(&game, One, 0), 0, Targets::One(soldier));
    assert!(game.activate_board_ability(ghired_copy).is_err());
    println!(
        "TRACE commander-pairs|ghired-next-turn|soldiers|3|old-copy-target|false|legionnaire-tapped|true"
    );
}

#[test]
fn ghired_copies_a_noncreature_token_without_untapping_the_legionnaire() {
    let mut actor = player(&["Ghired, Mirror of the Wilds", "Sunstrike Legionnaire"]);
    actor.hand.push(card("Hazel's Brewmaster"));
    let mut game = Game::new([actor, Player::default()]);
    game.phase = Phase::Main1;
    game.put_from_hand_onto_battlefield(One, 0).unwrap();
    game.resolve_stack().unwrap();
    let food = tokens(&game, One, "Food");
    assert_eq!(food.len(), 1);
    let legionnaire = permanent(&game, One, 1);
    game.activate_board_ability(ability(legionnaire, 1, Targets::One(food[0])))
        .unwrap();
    game.resolve_top().unwrap();
    assert_eq!(tokens(&game, One, "Food").len(), 2);
    assert_eq!(game.stack_size(), 0);
    assert!(game.player(One).battlefield[1].tapped);
}

#[test]
fn converge_and_counter_mana_trace() {
    let mut actor = player(&["Plains", "Island", "Plains", "Wastes", "Workhorse"]);
    actor.hand.push(card("Crystalline Crawler"));
    let mut game = Game::new([actor, Player::default()]);
    game.phase = Phase::Main1;
    for (index, color) in [Color::White, Color::Blue, Color::White, Color::Colorless]
        .into_iter()
        .enumerate()
    {
        game.activate_mana(One, permanent(&game, One, index).id, color, None)
            .unwrap();
    }
    game.cast_main(0, Target::None).unwrap();
    game.resolve_top().unwrap();
    assert_eq!(game.player(One).battlefield[5].plus_one_counters, 2);
    println!("TRACE commander-pairs|converge|2");

    let crawler = permanent(&game, One, 5);
    game.activate_mana(One, crawler.id, Color::Green, None)
        .unwrap();
    assert!(!game.player(One).battlefield[5].tapped);
    assert_eq!(game.player(One).battlefield[5].plus_one_counters, 1);
    let horse = permanent(&game, One, 4);
    for _ in 0..4 {
        game.activate_mana(One, horse.id, Color::Colorless, None)
            .unwrap();
    }
    assert!(
        game.player(One)
            .graveyard
            .iter()
            .any(|card| card.name == "Workhorse")
    );
    assert_eq!(game.player(One).mana_pool.len(), 5);
    println!("TRACE commander-pairs|counter-mana|crawler-counters|1|horse-died|true|mana|5");
}

#[test]
fn bristly_bill_and_scepter_trace() {
    let mut actor = player(&[
        "Bristly Bill, Spine Sower",
        "Workhorse",
        "Magistrate's Scepter",
        "Forest",
        "Forest",
        "Plains",
        "Plains",
        "Plains",
    ]);
    actor.battlefield[0].plus_one_counters = 1;
    actor.battlefield[2].charge_counters = 3;
    let mut game = Game::new([actor, player(&["Workhorse"])]);
    game.phase = Phase::Main1;
    let bill = permanent(&game, One, 0);
    game.activate_board_ability(ability(bill, 0, Targets::All))
        .unwrap();
    game.resolve_top().unwrap();
    let actor = game.player(One);
    assert_eq!(actor.battlefield[0].plus_one_counters, 2);
    assert_eq!(actor.battlefield[1].plus_one_counters, 8);
    assert_eq!(game.player(Two).battlefield[0].plus_one_counters, 4);
    println!("TRACE commander-pairs|double|2|8|4");

    let scepter = permanent(&game, One, 2);
    game.activate_board_ability(ability(scepter, 1, Targets::All))
        .unwrap();
    assert_eq!(
        game.player(One).battlefield[2].counter_count(StatCounter::Charge),
        0
    );
    assert!(game.player(One).battlefield[2].tapped);
    assert_eq!(game.pending_extra_turns(One), 0);
    game.resolve_top().unwrap();
    assert_eq!(game.pending_extra_turns(One), 1);
    println!("TRACE commander-pairs|extra-turn|charge|0|queued|1");
}

#[test]
fn skydiver_can_proliferate_on_the_turn_it_enters() {
    let mut actor = player(&[
        "Magistrate's Scepter",
        "Forest",
        "Island",
        "Forest",
        "Island",
        "Forest",
        "Island",
        "Plains",
    ]);
    actor.battlefield[0].charge_counters = 1;
    actor.hand.push(card("Merfolk Skydiver"));
    let mut game = Game::new([actor, player(&["Workhorse"])]);
    game.phase = Phase::Main1;
    game.cast_main(0, Target::None).unwrap();
    game.resolve_top().unwrap();
    assert!(
        game.choose_triggered_counter_target(permanent(&game, Two, 0))
            .is_err()
    );
    let merfolk = permanent(&game, One, 8);
    game.choose_triggered_counter_target(merfolk).unwrap();
    game.resolve_top().unwrap();
    game.activate_proliferate(One, merfolk.id).unwrap();
    game.resolve_proliferate_selection(&[
        CounterRecipient::Permanent {
            controller: One,
            id: merfolk.id,
        },
        CounterRecipient::Permanent {
            controller: One,
            id: permanent(&game, One, 0).id,
        },
    ])
    .unwrap();
    let actor = game.player(One);
    assert!(!actor.battlefield[8].tapped);
    assert_eq!(actor.battlefield[8].plus_one_counters, 2);
    assert_eq!(actor.battlefield[0].charge_counters, 2);
    println!("TRACE commander-pairs|proliferate|merfolk|2|charge|2|tapped|false");
}

#[test]
fn emiel_returns_a_fresh_permanent_and_offers_the_unicorn_bonus() {
    let mut actor = player(&[
        "Emiel the Blessed",
        "Workhorse",
        "Plains",
        "Plains",
        "Plains",
        "Forest",
        "Forest",
    ]);
    actor.hand.push(card("Pearled Unicorn"));
    let mut game = Game::new([actor, Player::default()]);
    game.phase = Phase::Main1;
    let emiel = permanent(&game, One, 0);
    let horse = permanent(&game, One, 1);
    game.activate_mana(One, horse.id, Color::Colorless, None)
        .unwrap();
    assert!(
        game.activate_board_ability(ability(emiel, 0, Targets::One(emiel)))
            .is_err()
    );
    game.activate_board_ability(ability(emiel, 0, Targets::One(horse)))
        .unwrap();
    game.resolve_top().unwrap();
    let returned = game.player(One).battlefield.last().unwrap();
    assert_ne!(returned.id, horse.id);
    assert_eq!(returned.plus_one_counters, 4);
    game.resolve_top_paying_entry_counters(false).unwrap();
    game.put_from_hand_onto_battlefield(One, 0).unwrap();
    game.resolve_top_paying_entry_counters(true).unwrap();
    assert_eq!(
        game.player(One)
            .battlefield
            .last()
            .unwrap()
            .plus_one_counters,
        2
    );
    println!("TRACE commander-pairs|blink|horse|4|unicorn|2");
}

#[test]
fn possibility_storm_finds_the_matching_type_and_respects_drannith() {
    for blocked in [false, true] {
        let host = if blocked {
            player(&["Possibility Storm", "Drannith Magistrate"])
        } else {
            player(&["Possibility Storm"])
        };
        let mut actor = player(&["Mountain"]);
        actor.hand.push(card("Ornithopter"));
        actor.library = ["Forest", "Sol Ring", "Shock"].map(card).to_vec();
        let mut game = Game::with_starting_player([host, actor], Two);
        game.phase = Phase::Main1;
        game.set_random_seed(42);
        game.cast_main(0, Target::None).unwrap();
        game.resolve_top().unwrap();
        assert!(game.player(Two).exile.is_empty());
        assert_eq!(game.player(Two).library.last().unwrap().name, "Forest");
        assert_eq!(
            game.stack_cards_of(Two).next().map(|card| card.name),
            (!blocked).then_some("Sol Ring")
        );
        let library = &game.player(Two).library;
        assert_eq!(library.len(), if blocked { 4 } else { 3 });
        assert!(library.iter().any(|card| card.name == "Ornithopter"));
        println!(
            "TRACE commander-pairs|storm|blocked|{blocked}|spell|{}|library|{}",
            if blocked { "-" } else { "Sol Ring" },
            library.len()
        );
    }
}

#[test]
fn possibility_storm_remembers_types_after_the_original_spell_is_countered() {
    let mut host = player(&[
        "Possibility Storm",
        "Island",
        "Island",
        "Island",
        "Island",
        "Island",
        "Island",
    ]);
    host.hand.push(card("Decree of Silence"));
    host.library.push(card("Island"));
    let mut actor = Player::default();
    actor.hand.push(card("Ornithopter"));
    actor.library = ["Forest", "Sol Ring", "Shock"].map(card).to_vec();
    let mut game = Game::with_starting_player([host, actor], Two);
    game.phase = Phase::Main1;
    let ring = game.player(Two).library[1].game_id.unwrap();
    game.cast_main(0, Target::None).unwrap();
    let original = game.top_spell_id().unwrap();
    game.cycle_targeting_stack(One, 0, Target::Spell(original))
        .unwrap();
    game.resolve_cycling_counter(true, None).unwrap();
    game.resolve_top().unwrap();
    game.resolve_possibility_storm(Some(Cast::new(ring, Target::None)))
        .unwrap();
    assert!(
        game.stack_cards_of(Two)
            .any(|card| card.game_id == Some(ring))
    );
    assert!(
        game.player(Two)
            .graveyard
            .iter()
            .any(|card| card.name == "Ornithopter")
    );
    assert!(game.player(Two).exile.is_empty());
}
