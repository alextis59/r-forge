use forge_native::{
    ai_timeout::Sessions,
    catalog::Catalog,
    duel::{AiPolicy, parse_card, play_ai_phase},
    game::{
        Card, Game, InPlay, Outcome, Phase, Player, Seat,
        Seat::{One, Two},
        Target,
        board_ability::{Play, Targets},
        card_identity::PlayerZone,
        depths::PermanentRef,
    },
};
use std::sync::OnceLock;

const ASCENDANCY: &str = "Jeskai Ascendancy";
const HELIX: &str = "Retraction Helix";
const KNACK: &str = "Banishing Knack";
const RELIC: &str = "Darksteel Relic";
const BEAR: &str = "Grizzly Bears";
const GIANT: &str = "Hill Giant";

fn card(name: &str) -> Card<'static> {
    static CATALOG: OnceLock<Catalog> = OnceLock::new();
    let catalog = CATALOG.get_or_init(|| Catalog::installed().unwrap());
    parse_card(catalog.get(name).unwrap()).unwrap_or_else(|error| panic!("{name}: {error}"))
}

fn game(hand: &[&str], ascendant: bool) -> Game<'static> {
    let mut p = Player::default();
    p.library = vec![card("Forest"); 15];
    p.hand = hand.iter().map(|name| card(name)).collect();
    for name in [BEAR, GIANT, "Island", "Island"] {
        p.put_in_play(card(name));
    }
    if ascendant {
        p.put_in_play(card(ASCENDANCY));
    }
    let mut q = Player::default();
    q.library = vec![card("Forest"); 10];
    for name in [BEAR, "Island"] {
        q.put_in_play(card(name));
    }
    let mut game = Game::new([p, q]);
    game.phase = Phase::Main1;
    game
}

fn body<'g>(game: &'g Game<'static>, seat: Seat, name: &str) -> &'g InPlay<'static> {
    game.player(seat)
        .battlefield
        .iter()
        .find(|b| b.card.name == name)
        .unwrap()
}

fn reference(game: &Game<'static>, seat: Seat, name: &str) -> PermanentRef {
    PermanentRef {
        controller: seat,
        id: body(game, seat, name).id,
    }
}

fn cast(game: &mut Game<'static>, name: &str, target: Target) {
    let index = game
        .player(One)
        .hand
        .iter()
        .position(|c| c.name == name)
        .unwrap();
    game.cast_main(index, target).unwrap();
}

fn resolve(game: &mut Game, loot: bool) {
    loop {
        if let Some(prompt) = game.pending_trigger_order() {
            let order: Vec<_> = (0..prompt.entries.len()).collect();
            game.order_priority_triggers(prompt.chooser, &order)
                .unwrap();
        } else if game.stack_size() == 0 {
            return;
        } else if game.resolve_cast_loot(loot).is_err() {
            game.resolve_top().unwrap();
        }
    }
}

fn grant(game: &mut Game<'static>, spell: &str) {
    let own = reference(game, One, BEAR);
    cast(game, spell, own.target());
    resolve(game, false);
}

fn bounce(game: &mut Game<'static>, receiver: PermanentRef) -> Result<(), &'static str> {
    game.activate_board_ability(Play {
        source: reference(game, One, BEAR),
        ability: 0,
        targets: Targets::One(receiver),
    })
}

fn trace(game: &Game<'static>, label: &str) {
    let actor = game.player(One);
    let bear = body(game, One, BEAR);
    let (power, toughness) = bear.power_toughness().unwrap();
    let giant = body(game, One, GIANT).power_toughness().unwrap().0;
    println!(
        "TRACE ascendancy|{label}|{power}|{toughness}|{giant}|{}|{}|{}|{}|{}|{}|{}|{}",
        bear.tapped,
        bear.card.board_abilities.len(),
        game.stack_size(),
        actor.hand.iter().any(|c| c.name == RELIC),
        actor.battlefield.iter().any(|b| b.card.name == RELIC),
        actor.library.len(),
        actor.graveyard.len(),
        body(game, Two, BEAR).power_toughness().unwrap().0
    );
}

#[test]
fn ascendancy_trace() {
    let mut game = game(&[HELIX, RELIC], true);
    let target = reference(&game, One, BEAR);
    trace(&game, "initial");
    cast(&mut game, HELIX, target.target());
    trace(&game, "triggers");
    assert_eq!(game.stack_size(), 3);
    resolve(&mut game, false);
    trace(&game, "granted");
    cast(&mut game, RELIC, Target::None);
    resolve(&mut game, false);
    trace(&game, "relic");
    let relic = reference(&game, One, RELIC);
    bounce(&mut game, relic).unwrap();
    resolve(&mut game, false);
    trace(&game, "returned");
    assert!(body(&game, One, BEAR).tapped);
    cast(&mut game, RELIC, Target::None);
    resolve(&mut game, true);
    trace(&game, "replayed");
    assert!(!body(&game, One, BEAR).tapped);
    assert_eq!(body(&game, One, BEAR).power_toughness(), Some((5, 5)));
    game.phase = Phase::End;
    game.advance().unwrap();
    trace(&game, "cleanup");
    assert!(body(&game, One, BEAR).card.board_abilities.is_empty());
    assert_eq!(body(&game, One, BEAR).power_toughness(), Some((2, 2)));
}

#[test]
fn loot_prompts_after_drawing_and_an_invalid_choice_preserves_both_triggers() {
    let mut g = game(&[RELIC, "Mountain"], true);
    cast(&mut g, RELIC, Target::None);
    if let Some(prompt) = g.pending_trigger_order() {
        let order: Vec<_> = (0..prompt.entries.len()).collect();
        g.order_priority_triggers(prompt.chooser, &order).unwrap();
    }
    assert!(g.resolve_top_choosing_discards(|_, _| vec![99]).is_err());
    assert_eq!(g.stack_size(), 3);
    assert_eq!(g.player(One).library.len(), 15);
    g.resolve_top_choosing_discards(|hand, n| {
        assert_eq!(n, 1);
        assert_eq!(
            hand.iter().map(|c| c.name).collect::<Vec<_>>(),
            ["Mountain", "Forest"]
        );
        vec![0]
    })
    .unwrap();
    resolve(&mut g, false);
    assert_eq!(g.player(One).hand[0].name, "Forest");
    assert_eq!(g.player(One).graveyard[0].name, "Mountain");
    assert_eq!(body(&g, One, BEAR).power_toughness(), Some((3, 3)));
}

#[test]
fn a_cast_trigger_uses_current_creatures_and_opposing_spells_do_not_trigger_it() {
    let mut game = game(&[RELIC], true);
    cast(&mut game, RELIC, Target::None);
    game.add_card_to_zone(One, PlayerZone::Battlefield, card("Memnite"));
    resolve(&mut game, false);
    assert_eq!(body(&game, One, "Memnite").power_toughness(), Some((2, 2)));
    assert_eq!(body(&game, Two, BEAR).power_toughness(), Some((2, 2)));
    game.phase = Phase::End;
    game.advance().unwrap();
    game.phase = Phase::Main1;
    game.add_card_to_zone(Two, PlayerZone::Hand, card(RELIC));
    game.cast_main(0, Target::None).unwrap();
    assert_eq!(game.stack_size(), 1);
    resolve(&mut game, false);
}

#[test]
fn the_grant_belongs_to_the_target_and_a_pending_bounce_survives_its_departure() {
    let mut game = game(&[KNACK], false);
    grant(&mut game, KNACK);
    let enemy_land = reference(&game, Two, "Island");
    assert!(bounce(&mut game, enemy_land).is_err());
    assert!(!body(&game, One, BEAR).tapped);
    let enemy = reference(&game, Two, BEAR);
    bounce(&mut game, enemy).unwrap();
    let own = reference(&game, One, BEAR);
    game.move_from_battlefield(One, own.id, forge_native::game::Destination::Hand)
        .unwrap();
    resolve(&mut game, false);
    assert_eq!(game.player(Two).hand[0].name, BEAR);
    game.add_scenario_battlefield_card(One, card(BEAR));
    assert!(body(&game, One, BEAR).card.board_abilities.is_empty());
}

#[test]
fn ability_loss_uses_timestamps_and_expiry_removes_the_grant() {
    let mut game = game(&[HELIX], false);
    game.add_scenario_battlefield_card(Two, card("Humility"));
    grant(&mut game, HELIX);
    assert_eq!(body(&game, One, BEAR).card.board_abilities.len(), 1);
    game.phase = Phase::End;
    game.advance().unwrap();
    assert!(body(&game, One, BEAR).card.board_abilities.is_empty());

    let mut game = self::game(&[HELIX, "Humility"], false);
    for _ in 0..3 {
        game.add_scenario_battlefield_card(One, card("Plains"));
    }
    grant(&mut game, HELIX);
    cast(&mut game, "Humility", Target::None);
    resolve(&mut game, false);
    assert!(body(&game, One, BEAR).card.board_abilities.is_empty());
    let humility = reference(&game, One, "Humility");
    game.move_from_battlefield(One, humility.id, forge_native::game::Destination::Graveyard)
        .unwrap();
    assert_eq!(body(&game, One, BEAR).card.board_abilities.len(), 1);
}

#[test]
fn ai_uses_helix_and_a_reusable_artifact_to_win_through_a_blocker() {
    let mut game = game(&[HELIX], true);
    game.add_scenario_battlefield_card(One, card(RELIC));
    game.set_life_total(Two, 10);
    let policies = [AiPolicy::default(); 2];
    let sessions = Sessions::default();
    play_ai_phase(&mut game, &sessions, &policies, 42).unwrap();
    assert!(body(&game, One, BEAR).power_toughness().unwrap().0 >= 10);
    assert!(body(&game, One, RELIC).card.has_type("Artifact"));
    play_ai_phase(&mut game, &sessions, &policies, 42).unwrap();
    assert_eq!(game.outcome, Outcome::Win(One));
}

#[test]
#[ignore = "local warmed benchmark"]
fn ascendancy_benchmark() {
    for batch in 0..9 {
        let mut game = game(&[HELIX, RELIC], true);
        grant(&mut game, HELIX);
        cast(&mut game, RELIC, Target::None);
        resolve(&mut game, false);
        let start = std::time::Instant::now();
        for _ in 0..100 {
            let relic = reference(&game, One, RELIC);
            bounce(&mut game, relic).unwrap();
            resolve(&mut game, false);
            cast(&mut game, RELIC, Target::None);
            resolve(&mut game, false);
        }
        let elapsed = start.elapsed().as_nanos();
        assert_eq!(body(&game, One, BEAR).power_toughness(), Some((104, 104)));
        assert_eq!(body(&game, One, GIANT).power_toughness(), Some((105, 105)));
        assert!(!body(&game, One, BEAR).tapped);
        assert!(body(&game, One, RELIC).card.has_type("Artifact"));
        assert_eq!(game.player(One).library.len(), 15);
        assert_eq!(game.stack_size(), 0);
        if batch >= 2 {
            println!("BENCH {elapsed}");
        }
    }
}
