use forge_native::{
    catalog::Catalog,
    duel::parse_card,
    game::{
        Card, CastFrom, Destination, Game, Phase, Player, Seat, Target,
        card_identity::{CardId, PlayerZone},
        depths::PermanentRef,
        imprint::Cast,
        loyalty::{Play, Targets},
    },
};
use std::sync::OnceLock;

use Seat::{One, Two};
const POOL: &str = "Knowledge Pool";
const TEFERI: &str = "Teferi, Time Raveler";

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

fn free_cast(game: &mut Game, seat: Seat, name: &str) {
    game.add_card_to_zone(seat, PlayerZone::Hand, card(name));
    game.cast_without_paying(seat, game.player(seat).hand.len() - 1, Target::None)
        .unwrap();
    game.resolve_top().unwrap();
}

fn permanent(game: &Game, seat: Seat, name: &str) -> PermanentRef {
    PermanentRef {
        controller: seat,
        id: game
            .player(seat)
            .battlefield
            .iter()
            .find(|body| body.card.name == name)
            .unwrap()
            .id,
    }
}

fn exiled(game: &Game, seat: Seat, name: &str) -> Option<CardId> {
    game.player(seat)
        .exile
        .iter()
        .find(|c| c.name == name)?
        .game_id
}

fn order_triggers(game: &mut Game) {
    if let Some(order) = game.pending_trigger_order() {
        let indices: Vec<_> = (0..order.entries.len()).collect();
        game.order_priority_triggers(order.chooser, &indices)
            .unwrap();
    }
}

fn pool_game(teferi: bool) -> Game<'static> {
    let mut actor = Player::default();
    actor.library = ["Hill Giant", "Island", "Plains"].map(card).to_vec();
    if teferi {
        actor.hand.push(card(TEFERI));
        for name in ["Island", "Island", "Plains"] {
            actor.put_in_play(card(name));
        }
    }
    actor.hand.push(card(POOL));
    for _ in 0..6 {
        actor.put_in_play(card("Forest"));
    }
    let mut opponent = Player::default();
    opponent.library = ["Forest", "Mountain", "Island"].map(card).to_vec();
    opponent.hand = vec![card("Shock")];
    opponent.put_in_play(card("Mountain"));
    let mut game = Game::new([actor, opponent]);
    game.phase = Phase::Main1;
    if teferi {
        game.cast_main(0, Target::None).unwrap();
        game.resolve_top().unwrap();
    }
    game.cast_main(0, Target::None).unwrap();
    game.resolve_top().unwrap();
    game.resolve_top().unwrap();
    game.active = Two;
    game
}

#[test]
fn knowledge_pool_trace() {
    for label in ["open", "declined", "blocked", "left", "countered"] {
        let mut game = pool_game(label == "blocked");
        let hill = exiled(&game, One, "Hill Giant").unwrap();
        let original = game.player(Two).hand[0].game_id.unwrap();
        let a = game.player(One).exile.len();
        let b = game.player(Two).exile.len();
        assert_eq!((a, b), (3, 3));
        println!("TRACE pool|{label}|entry|{a}|{b}");
        game.cast_with_priority(Two, CastFrom::Hand(0), Target::Player(One), 0)
            .unwrap();
        let shock = game.top_spell_id().unwrap();
        assert_eq!(game.stack_size(), 2);
        if label == "left" {
            let pool = permanent(&game, One, POOL);
            game.move_from_battlefield(One, pool.id, Destination::Graveyard)
                .unwrap();
        }
        if label == "countered" {
            game.add_card_to_zone(One, PlayerZone::Hand, card("Decree of Silence"));
            for _ in 0..6 {
                game.add_card_to_zone(One, PlayerZone::Battlefield, card("Island"));
            }
            game.cycle_targeting_stack(One, 0, Target::Spell(shock))
                .unwrap();
            game.resolve_cycling_counter(true, None).unwrap();
            // Replace the exhausted library before resolving the cycling draw.
            game.add_card_to_zone(One, PlayerZone::Library, card("Island"));
            game.resolve_top().unwrap();
        }
        let offer = Some(Cast::new(hill, Target::None));
        match label {
            "open" | "left" => game.resolve_knowledge_pool(offer).unwrap(),
            "blocked" | "countered" => {
                let before = game.stack_size();
                assert!(game.resolve_knowledge_pool(offer).is_err());
                assert_eq!(game.stack_size(), before);
                game.resolve_top().unwrap();
            }
            _ => game.resolve_knowledge_pool(None).unwrap(),
        }
        let on_stack = game.stack_cards_of(Two).any(|c| c.game_id == Some(hill));
        let shock_exiled = exiled(&game, Two, "Shock") == Some(original);
        let hill_exiled = exiled(&game, One, "Hill Giant") == Some(hill);
        println!("TRACE pool|{label}|offer|{on_stack}|{shock_exiled}|{hill_exiled}");
        assert_eq!(on_stack, matches!(label, "open" | "left"));
        assert_eq!(shock_exiled, label != "countered");
        assert_ne!(hill_exiled, on_stack);
        game.resolve_stack().unwrap();
        let landed = game
            .player(Two)
            .battlefield
            .iter()
            .any(|b| b.card.game_id == Some(hill) && b.card.owner == Some(One));
        let life = game.player(One).life;
        println!("TRACE pool|{label}|result|{landed}|{life}");
        assert_eq!(landed, on_stack);
        assert_eq!(life, 20);
    }
}

#[test]
fn each_pool_can_offer_its_own_originals_and_a_prior_hand_spell() {
    let mut game = pool_game(false);
    let hill = exiled(&game, One, "Hill Giant").unwrap();
    let shock = game.player(Two).hand[0].game_id.unwrap();
    game.cast_with_priority(Two, CastFrom::Hand(0), Target::Player(One), 0)
        .unwrap();
    assert!(
        game.resolve_knowledge_pool(Some(Cast::new(shock, Target::Player(One))))
            .is_err()
    );
    game.resolve_knowledge_pool(None).unwrap();
    game.active = One;
    // Put the second Pool directly into the scenario. It has a distinct battlefield visit.
    game.add_scenario_battlefield_card(One, card(POOL));
    game.add_card_to_zone(One, PlayerZone::Hand, card("Grizzly Bears"));
    game.cast_without_paying(One, 0, Target::None).unwrap();
    // The top trigger belongs to the second Pool.
    order_triggers(&mut game);
    assert!(
        game.resolve_knowledge_pool(Some(Cast::new(hill, Target::None)))
            .is_err()
    );
    game.resolve_knowledge_pool(None).unwrap();
    assert!(
        game.resolve_knowledge_pool(Some(Cast::new(shock, Target::Player(Two))))
            .is_err()
    );
    game.resolve_top().unwrap();

    let mut single = pool_game(false);
    single
        .cast_with_priority(Two, CastFrom::Hand(0), Target::Player(One), 0)
        .unwrap();
    single.resolve_knowledge_pool(None).unwrap();
    let original = exiled(&single, Two, "Shock").unwrap();
    single.active = One;
    single.add_card_to_zone(One, PlayerZone::Hand, card("Grizzly Bears"));
    single.cast_without_paying(One, 0, Target::None).unwrap();
    single
        .resolve_knowledge_pool(Some(Cast::new(original, Target::Player(Two))))
        .unwrap();
    single.resolve_stack().unwrap();
    assert_eq!(single.player(Two).life, 18);
    assert!(exiled(&single, Two, "Shock").is_none());
    assert!(
        single
            .player(Two)
            .graveyard
            .iter()
            .any(|c| c.game_id == Some(original))
    );
}

#[test]
fn pool_can_exile_an_uncounterable_spell() {
    let mut game = pool_game(false);
    game.add_scenario_battlefield_card(One, card("Grizzly Bears"));
    let bears = permanent(&game, One, "Grizzly Bears");
    game.add_card_to_zone(Two, PlayerZone::Hand, card("Abrupt Decay"));
    game.add_card_to_zone(Two, PlayerZone::Battlefield, card("Forest"));
    game.add_card_to_zone(Two, PlayerZone::Battlefield, card("Swamp"));
    game.cast_with_priority(Two, CastFrom::Hand(1), bears.target(), 0)
        .unwrap();
    game.resolve_knowledge_pool(None).unwrap();
    assert!(exiled(&game, Two, "Abrupt Decay").is_some());
    assert!(
        game.player(One)
            .battlefield
            .iter()
            .any(|b| b.id == bears.id)
    );
}

fn loyalty(source: PermanentRef, ability: usize, targets: Targets) -> Play {
    Play {
        source: source.id,
        ability,
        targets,
        x: 0,
    }
}

#[test]
fn teferi_grants_sorcery_flash_through_the_opponents_turn_without_its_source() {
    let mut actor = Player::default();
    actor.hand = vec![card("Divination")];
    actor.library = vec![card("Forest"); 4];
    for _ in 0..3 {
        actor.put_in_play(card("Island"));
    }
    let mut game = Game::new([actor, Player::default()]);
    game.phase = Phase::Main1;
    free_cast(&mut game, One, TEFERI);
    let walker = permanent(&game, One, TEFERI);
    let mut before = game.clone();
    before.phase = Phase::End;
    assert!(
        before
            .cast_with_priority(One, CastFrom::Hand(0), Target::None, 0)
            .is_err()
    );
    game.activate_loyalty(One, loyalty(walker, 0, Targets::None))
        .unwrap();
    game.move_from_battlefield(One, walker.id, Destination::Graveyard)
        .unwrap();
    game.resolve_top().unwrap();
    game.phase = Phase::End;
    game.advance().unwrap();
    assert_eq!(game.active, Two);
    let allowed = game
        .clone()
        .cast_with_priority(One, CastFrom::Hand(0), Target::None, 0)
        .is_ok();
    println!("TRACE pool|teferi-plus|opposing-turn|{allowed}");
    assert!(allowed);
    game.phase = Phase::End;
    game.advance().unwrap();
    assert_eq!(game.active, One);
    let expired = game
        .cast_with_priority(One, CastFrom::Hand(0), Target::None, 0)
        .is_err();
    println!("TRACE pool|teferi-plus|next-turn-expired|{expired}");
    assert!(expired);
}

#[test]
fn teferi_draws_with_zero_targets_or_a_legal_target_at_resolution() {
    for label in ["none", "bounce", "illegal"] {
        let mut actor = Player::default();
        actor.library = vec![card("Plains")];
        let mut opponent = Player::default();
        opponent.put_in_play(card("Grizzly Bears"));
        let mut game = Game::new([actor, opponent]);
        game.phase = Phase::Main1;
        free_cast(&mut game, One, TEFERI);
        let walker = permanent(&game, One, TEFERI);
        let bears = permanent(&game, Two, "Grizzly Bears");
        let targets = if label == "none" {
            Targets::None
        } else {
            Targets::Permanent(bears)
        };
        game.activate_loyalty(One, loyalty(walker, 1, targets))
            .unwrap();
        if label == "illegal" {
            game.move_from_battlefield(Two, bears.id, Destination::Exile)
                .unwrap();
        }
        game.resolve_top().unwrap();
        let drawn = game.player(One).hand.len();
        let bounced = game.player(Two).hand.len();
        let loyalty = game.player(One).battlefield[0].loyalty_counters;
        println!("TRACE pool|teferi-minus|{label}|{drawn}|{bounced}|{loyalty}");
        assert_eq!(drawn, usize::from(label != "illegal"));
        assert_eq!(bounced, usize::from(label == "bounce"));
        assert_eq!(loyalty, 1);
    }
}

#[test]
#[ignore = "benchmark driven by tools/reference.sh"]
fn knowledge_pool_benchmark() {
    let memnite = card("Memnite");
    for batch in 0..9 {
        let mut game = pool_game(true);
        for _ in 0..100 {
            game.add_card_to_zone(Two, PlayerZone::Hand, memnite.clone());
        }
        let start = std::time::Instant::now();
        for remaining in (1..=100).rev() {
            game.cast_with_priority(Two, CastFrom::Hand(remaining), Target::None, 0)
                .unwrap();
            game.resolve_top().unwrap();
        }
        let elapsed = start.elapsed().as_nanos();
        assert_eq!(game.stack_size(), 0);
        assert_eq!(game.player(Two).hand.len(), 1);
        assert_eq!(
            game.player(Two)
                .exile
                .iter()
                .filter(|c| c.name == "Memnite")
                .count(),
            100
        );
        assert!(exiled(&game, One, "Hill Giant").is_some());
        if batch >= 2 {
            println!("BENCH {elapsed}");
        }
    }
}
