use forge_native::{
    ai_timeout::Sessions,
    catalog::Catalog,
    duel::{AiPolicy, parse_card, play_ai_phase},
    game::{
        Card, CastFrom, Destination, Game, Phase, Player,
        Seat::{One, Two},
        SpellMana, Target,
        board_ability::{Play, Targets},
        card_identity::PlayerZone,
        depths::PermanentRef,
    },
    mana::Color,
};
use std::sync::OnceLock;

const URZA: &str = "Urza, Lord High Artificer";
const FOUNDRY: &str = "Thopter Foundry";
const SWORD: &str = "Sword of the Meek";
const THOPTER: &str = "Thopter Token";
const CONSTRUCT: &str = "Construct Token";
const BLUE: u16 = 1 << Color::Blue as u8;

fn card(name: &str) -> Card<'static> {
    static CATALOG: OnceLock<Catalog> = OnceLock::new();
    let catalog = CATALOG.get_or_init(|| Catalog::installed().unwrap());
    parse_card(catalog.get(name).unwrap()).unwrap_or_else(|error| panic!("{name}: {error}"))
}

fn player(board: &[&str], hand: &[&str]) -> Player<'static> {
    let mut p = Player::default();
    for &name in board {
        p.put_in_play(card(name));
    }
    p.hand = hand.iter().map(|name| card(name)).collect();
    p
}

fn game(board: &[&str], hand: &[&str]) -> Game<'static> {
    let mut game = Game::new([player(board, hand), player(&["Sol Ring"], &[])]);
    game.phase = Phase::Main1;
    game
}

fn body<'g>(game: &'g Game<'static>, name: &str) -> &'g forge_native::game::InPlay<'static> {
    game.player(One)
        .battlefield
        .iter()
        .rev()
        .find(|b| b.card.name == name)
        .unwrap()
}

fn tap(game: &mut Game<'static>, artifact: u64) -> Result<(), &'static str> {
    game.activate_mana_tapping_permanent(One, body(game, URZA).id, Color::Blue, artifact)
}

fn action(game: &Game<'static>, name: &str) -> Play {
    Play {
        source: PermanentRef {
            controller: One,
            id: body(game, name).id,
        },
        ability: 0,
        targets: Targets::All,
    }
}

fn foundry(game: &mut Game<'static>, artifact: u64) -> Result<(), &'static str> {
    game.activate_board_ability_sacrificing(action(game, FOUNDRY), &[artifact])
}

fn resolve(game: &mut Game) {
    while game.stack_size() > 0 {
        if let Some(prompt) = game.pending_trigger_order() {
            let entries: Vec<_> = (0..prompt.entries.len()).collect();
            game.order_priority_triggers(prompt.chooser, &entries)
                .unwrap();
        } else {
            game.resolve_top().unwrap();
        }
    }
}

fn turn(game: &Game<'static>, label: &str) {
    let p = game.player(One);
    let sword = p.battlefield.iter().find(|b| b.card.name == SWORD);
    let thopters: Vec<_> = p
        .battlefield
        .iter()
        .filter(|b| b.card.name == THOPTER)
        .collect();
    let equipped = sword.is_some_and(|s| thopters.iter().any(|b| s.attached_to == Some(b.id)));
    let latest = thopters
        .last()
        .and_then(|b| b.power_toughness())
        .unwrap_or_default();
    println!(
        "TRACE urza-thopter|{label}|{}|{}|{}|{}|{}|{}|{}|{}|{}",
        p.life,
        p.mana_pool.len(),
        p.graveyard.iter().any(|c| c.name == SWORD),
        sword.is_some(),
        sword.is_some_and(|b| b.tapped),
        equipped,
        thopters.len(),
        latest.0,
        latest.1,
    );
}

#[test]
fn urza_thopter_trace() {
    let mut game = game(&[URZA, FOUNDRY, SWORD], &[]);
    turn(&game, "initial");
    let sword = body(&game, SWORD).id;
    tap(&mut game, sword).unwrap();
    turn(&game, "tap");
    foundry(&mut game, sword).unwrap();
    turn(&game, "sacrifice");
    game.resolve_top().unwrap();
    turn(&game, "token");
    assert!(body(&game, THOPTER).keywords().flying);
    game.resolve_graveyard_entry_return(true).unwrap();
    turn(&game, "return");
    assert_eq!(body(&game, THOPTER).power_toughness(), Some((2, 3)));

    let sword = body(&game, SWORD).id;
    tap(&mut game, sword).unwrap();
    foundry(&mut game, sword).unwrap();
    game.resolve_top().unwrap();
    game.resolve_graveyard_entry_return(false).unwrap();
    turn(&game, "decline");
    assert_eq!(game.player(One).life, 22);
    assert_eq!(game.stack_size(), 0);
}

#[test]
fn urza_taps_multiple_artifacts_to_pay_one_spell_and_does_not_need_to_tap_itself() {
    let mut p = player(
        &[URZA, FOUNDRY, SWORD, "Sol Ring", "Memnite"],
        &["Divination"],
    );
    p.battlefield[0].summoning_sick = true;
    p.battlefield[0].tapped = true;
    p.battlefield[4].summoning_sick = true;
    let mut game = Game::new([p, player(&["Mind Stone"], &[])]);
    game.phase = Phase::Main1;
    let opposing = game.player(Two).battlefield[0].id;
    // Reject a nonartifact under your control, and an artifact only the opponent controls.
    game.add_card_to_zone(One, PlayerZone::Battlefield, card("Grizzly Bears"));
    let invalid = body(&game, "Grizzly Bears").id;
    assert!(tap(&mut game, invalid).is_err());
    assert!(
        game.activate_mana_tapping_permanent(Two, body(&game, URZA).id, Color::Blue, opposing,)
            .is_err()
    );
    let memnite = body(&game, "Memnite").id;
    tap(&mut game, memnite).unwrap();
    assert!(tap(&mut game, memnite).is_err());
    assert_eq!(game.player(One).mana_pool, [BLUE]);
    let ring = body(&game, "Sol Ring").id;
    tap(&mut game, ring).unwrap();
    assert_eq!(game.player(One).mana_pool, [BLUE; 2]);
    let mut game = self::game(&[URZA, FOUNDRY, SWORD, "Memnite"], &["Divination"]);
    game.cast_main(0, Target::None).unwrap();
    assert!(game.player(One).mana_pool.is_empty());
    assert!(!body(&game, URZA).tapped);
    assert!(
        [FOUNDRY, SWORD, "Memnite"]
            .iter()
            .all(|n| body(&game, n).tapped)
    );
}

#[test]
fn urza_construct_counts_itself_and_other_controlled_artifacts() {
    let mut game = game(&["Island", "Island", "Island", "Island", SWORD], &[URZA]);
    game.cast_main(0, Target::None).unwrap();
    resolve(&mut game);
    assert_eq!(body(&game, CONSTRUCT).power_toughness(), Some((2, 2)));
    game.move_from_battlefield(One, body(&game, SWORD).id, Destination::Graveyard)
        .unwrap();
    assert_eq!(body(&game, CONSTRUCT).power_toughness(), Some((1, 1)));
    assert!(body(&game, CONSTRUCT).card.has_type("Artifact"));
}

#[test]
fn foundry_requires_a_nontoken_artifact_and_only_gains_life_on_resolution() {
    let mut game = game(&[URZA, FOUNDRY, SWORD, "Island"], &[]);
    let sword = body(&game, SWORD).id;
    foundry(&mut game, sword).unwrap();
    assert_eq!(game.player(One).life, 20);
    assert_eq!(game.player(One).graveyard[0].name, SWORD);
    game.resolve_top().unwrap();
    assert_eq!(game.player(One).life, 21);
    let thopter = body(&game, THOPTER).id;
    tap(&mut game, thopter).unwrap();
    assert!(foundry(&mut game, thopter).is_err());
    resolve(&mut game);
    assert_eq!(game.player(One).mana_pool, [BLUE]);
}

#[test]
fn sword_uses_entering_stats_and_returns_unattached_if_the_creature_leaves() {
    let mut game = game(&[URZA, FOUNDRY, SWORD], &[]);
    let sword = body(&game, SWORD).id;
    tap(&mut game, sword).unwrap();
    foundry(&mut game, sword).unwrap();
    game.resolve_top().unwrap();
    game.move_from_battlefield(One, body(&game, THOPTER).id, Destination::Exile)
        .unwrap();
    game.resolve_graveyard_entry_return(true).unwrap();
    assert_eq!(body(&game, SWORD).attached_to, None);

    let mut g = self::game(&[URZA, FOUNDRY, SWORD, "Glorious Anthem"], &[]);
    let sword = body(&g, SWORD).id;
    tap(&mut g, sword).unwrap();
    foundry(&mut g, sword).unwrap();
    g.resolve_top().unwrap();
    assert_eq!(body(&g, THOPTER).power_toughness(), Some((2, 2)));
    assert!(g.resolve_graveyard_entry_return(true).is_err());
    assert_eq!(g.player(One).graveyard[0].name, SWORD);
}

#[test]
fn sword_trigger_expires_when_its_graveyard_visit_changes() {
    let mut game = game(&[URZA, FOUNDRY, SWORD], &[]);
    let sword = body(&game, SWORD).id;
    tap(&mut game, sword).unwrap();
    foundry(&mut game, sword).unwrap();
    game.resolve_top().unwrap();
    game.exile_from_graveyard(One, 0).unwrap();
    game.add_card_to_zone(One, PlayerZone::Graveyard, card(SWORD));
    game.resolve_graveyard_entry_return(true).unwrap();
    assert_eq!(game.player(One).graveyard[0].name, SWORD);
    assert_eq!(game.player(One).exile[0].name, SWORD);
    assert_eq!(body(&game, THOPTER).power_toughness(), Some((1, 1)));
}

fn exile_top(top: &str) -> Game<'static> {
    let mut p = player(
        &[URZA, "Island", "Island", "Island", "Island", "Island"],
        &[],
    );
    p.library.push(card(top));
    let mut game = Game::new([p, Player::default()]);
    game.phase = Phase::Main1;
    game.activate_board_ability(action(&game, URZA)).unwrap();
    game.resolve_top().unwrap();
    assert_eq!(game.player(One).exile[0].name, top);
    game
}

fn trace_permission(game: &Game, label: &str) {
    println!(
        "TRACE urza-thopter|{label}|{}|{}|{}|{}",
        game.player(One).exile.len(),
        game.granted_exile_sources(One).count(),
        game.granted_exile_lands(One).count(),
        game.player(Two).life,
    );
}

#[test]
fn urza_free_play_checks_timing_and_the_ordinary_mana_cost_is_replaced() {
    let mut game = exile_top("Lightning Bolt");
    trace_permission(&game, "free-spell");
    let source = game.granted_exile_sources(One).next().unwrap();
    assert!(matches!(source, CastFrom::FreeExile { .. }));
    assert_eq!(
        game.spell_mana_options(One, One, source),
        [SpellMana::WithoutMana]
    );
    game.move_from_battlefield(One, body(&game, URZA).id, Destination::Graveyard)
        .unwrap();
    game.cast_from(source, Target::Player(Two)).unwrap();
    resolve(&mut game);
    assert_eq!(game.player(Two).life, 17);
    trace_permission(&game, "bolt-resolved");

    let mut land = exile_top("Plains");
    trace_permission(&land, "exiled-land");
    let play = land.granted_exile_lands(One).next().unwrap().0;
    land.play_land_from_exile(play).unwrap();
    assert!(body(&land, "Plains").card.is_land());
    trace_permission(&land, "land-played");

    let mut expired = exile_top("Divination");
    let source = expired.granted_exile_sources(One).next().unwrap();
    expired.phase = Phase::End;
    assert!(expired.cast_from(source, Target::None).is_err());
    expired.advance().unwrap();
    assert!(expired.granted_exile_sources(One).next().is_none());
    assert_eq!(expired.player(One).exile[0].name, "Divination");
    trace_permission(&expired, "expired");

    let mut taxed = exile_top("Lightning Bolt");
    let source = taxed.granted_exile_sources(One).next().unwrap();
    taxed.add_card_to_zone(
        Two,
        PlayerZone::Battlefield,
        card("Thalia, Guardian of Thraben"),
    );
    assert!(taxed.cast_from(source, Target::Player(Two)).is_err());
    taxed.add_card_to_zone(One, PlayerZone::Battlefield, card("Plains"));
    taxed.cast_from(source, Target::Player(Two)).unwrap();
    assert!(body(&taxed, "Plains").tapped);

    let mut variable_cost = exile_top("Walking Ballista");
    let source = variable_cost.granted_exile_sources(One).next().unwrap();
    assert!(variable_cost.cast_from_x(source, Target::None, 1).is_err());
    variable_cost.cast_from(source, Target::None).unwrap();
    resolve(&mut variable_cost);
    assert_eq!(
        variable_cost.player(One).graveyard[0].name,
        "Walking Ballista"
    );
}

#[test]
fn ai_recycles_sword_with_foundry_without_sacrificing_other_artifacts() {
    for (phase, active) in [(Phase::Main2, One), (Phase::End, Two)] {
        let p = player(&[URZA, FOUNDRY, SWORD, "Sol Ring", "Memnite"], &[]);
        let mut game = Game::with_starting_player([p, Player::default()], active);
        game.phase = phase;
        play_ai_phase(
            &mut game,
            &Sessions::default(),
            &[AiPolicy::default(); 2],
            42,
        )
        .unwrap();
        let p = game.player(One);
        let thopters = p
            .battlefield
            .iter()
            .filter(|b| b.card.name == THOPTER)
            .count();
        assert!(
            thopters > 1,
            "the AI should repeat the loop during {phase:?}"
        );
        assert_eq!(p.life, 20 + thopters as i32);
        assert!(p.graveyard.is_empty());
        assert!(body(&game, FOUNDRY).card.has_type("Artifact"));
        assert!(body(&game, SWORD).attached_to.is_some());
    }
}

#[test]
#[ignore = "local warmed benchmark"]
fn urza_thopter_benchmark() {
    for batch in 0..9 {
        let mut game = game(&[URZA, FOUNDRY, SWORD], &[]);
        let start = std::time::Instant::now();
        for _ in 0..100 {
            let sword = body(&game, SWORD).id;
            tap(&mut game, sword).unwrap();
            foundry(&mut game, sword).unwrap();
            game.resolve_top().unwrap();
            game.resolve_graveyard_entry_return(true).unwrap();
        }
        let elapsed = start.elapsed().as_nanos();
        let p = game.player(One);
        assert_eq!(p.life, 120);
        assert!(p.mana_pool.is_empty() && p.restricted_mana_pool.is_empty());
        assert_eq!(
            p.battlefield
                .iter()
                .filter(|b| b.card.name == THOPTER)
                .count(),
            100
        );
        assert_eq!(
            body(&game, SWORD).attached_to,
            Some(body(&game, THOPTER).id)
        );
        assert!(!body(&game, SWORD).tapped);
        assert_eq!(game.stack_size(), 0);
        if batch >= 2 {
            println!("BENCH {elapsed}");
        }
    }
}
