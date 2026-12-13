use forge_native::{
    catalog::Catalog,
    duel::parse_card,
    game::{
        Card, CastFrom, Destination, Game, Outcome, Phase, Player, Seat, Target,
        card_identity::PlayerZone, depths::PermanentRef,
    },
};
use std::sync::OnceLock;

use Seat::{One, Two};
const AGENT: &str = "Opposition Agent";
const MARALEN: &str = "Maralen of the Mornsong";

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

fn draw_fixture(agent: bool, life: i32) -> Game<'static> {
    let mut actor = Player::default();
    for name in ["Plains", "Plains", MARALEN] {
        actor.put_in_play(card(name));
    }
    if agent {
        actor.put_in_play(card(AGENT));
    }
    let mut victim = Player::default();
    victim.put_in_play(card("Grizzly Bears"));
    victim.library = ["Forest", "Doom Blade", "Island"].map(card).to_vec();
    victim.life = life;
    let mut game = Game::with_starting_player([actor, victim], Two);
    game.turn = 2;
    game.phase = Phase::Upkeep;
    game
}

#[test]
fn draw_step_search_trace() {
    for label in ["maralen", "agent", "agent-left", "loss"] {
        let mut game = draw_fixture(label != "maralen", if label == "loss" { 3 } else { 20 });
        game.advance().unwrap();
        let depth = 1;
        let before = game.player(Two).hand.len();
        let stack = game.stack_size();
        println!("TRACE opposition|{label}|draw|{before}|{stack}");
        assert_eq!((before, stack), (0, 1));
        if label == "agent-left" {
            let agent = permanent(&game, One, AGENT);
            game.move_from_battlefield(One, agent.id, Destination::Graveyard)
                .unwrap();
        }
        let controlled = game.library_search_controller(Two) == One;
        println!("TRACE opposition|{label}|controller|{controlled}");
        assert_eq!(controlled, matches!(label, "agent" | "loss"));
        assert!(game.resolve_library_tutor(&[], None).is_err());
        game.resolve_library_tutor(&[depth], Some(0)).unwrap();
        let p = game.player(Two);
        let in_hand = p.hand.iter().any(|c| c.name == "Doom Blade");
        let in_exile = p
            .exile
            .iter()
            .any(|c| c.name == "Doom Blade" && !c.face_down);
        println!(
            "TRACE opposition|{label}|search|{}|{in_hand}|{in_exile}|{}",
            p.life,
            p.library.len()
        );
        assert_eq!(p.life, if label == "loss" { 0 } else { 17 });
        assert_eq!(p.library.len(), 2);
        assert_eq!(in_exile, controlled);
        assert_ne!(in_hand, in_exile);
        if label == "loss" {
            assert_eq!(game.outcome, Outcome::Win(One));
        }
        if label == "agent" {
            let agent = permanent(&game, One, AGENT);
            game.move_from_battlefield(One, agent.id, Destination::Graveyard)
                .unwrap();
            let bearer = permanent(&game, Two, "Grizzly Bears");
            let from = game.granted_exile_sources(One).next().unwrap();
            assert!(game.granted_exile_sources(Two).next().is_none());
            game.cast_with_priority(One, from, bearer.target(), 0)
                .unwrap();
            game.resolve_stack().unwrap();
            let creature_died = game
                .player(Two)
                .graveyard
                .iter()
                .any(|c| c.name == "Grizzly Bears");
            let returned_to_owner = game
                .player(Two)
                .graveyard
                .iter()
                .any(|c| c.name == "Doom Blade");
            println!("TRACE opposition|{label}|cast|{creature_died}|{returned_to_owner}");
            assert!(creature_died && returned_to_owner);
            assert!(game.granted_exile_sources(One).next().is_none());
            assert!(
                game.player(One)
                    .battlefield
                    .iter()
                    .filter(|b| b.card.is_land())
                    .all(|b| b.tapped)
            );
        }
    }
}

#[test]
fn a_flashed_agent_exiles_the_fetch_choice_and_lets_its_controller_play_it_next_turn() {
    let mut actor = Player::default();
    for name in ["Swamp", "Plains", "Plains"] {
        actor.put_in_play(card(name));
    }
    actor.library.push(card("Forest"));
    actor.hand.push(card(AGENT));
    let mut victim = Player::default();
    victim.put_in_play(card("Evolving Wilds"));
    victim.library = ["Island", "Mountain", "Plains"].map(card).to_vec();
    let mut game = Game::with_starting_player([actor, victim], Two);
    game.phase = Phase::Main1;
    let wilds = permanent(&game, Two, "Evolving Wilds");
    game.activate_basic_land_search(Two, wilds.id).unwrap();
    game.cast_with_priority(One, CastFrom::Hand(0), Target::None, 0)
        .unwrap();
    game.resolve_top().unwrap();
    game.resolve_fetch_land_choices([Some(1), None]).unwrap();
    let found = game
        .player(Two)
        .exile
        .iter()
        .find(|c| c.name == "Mountain")
        .unwrap()
        .game_id;
    assert!(game.player(Two).battlefield.is_empty());
    let lease = game.granted_exile_lands(One).next().unwrap().0;
    assert!(game.play_land_from_exile(lease).is_err());
    let agent = permanent(&game, One, AGENT);
    game.move_from_battlefield(One, agent.id, Destination::Graveyard)
        .unwrap();
    game.phase = Phase::End;
    game.advance().unwrap();
    game.advance().unwrap();
    game.phase = Phase::Main1;
    game.play_land_from_exile(lease).unwrap();
    let land = game
        .player(One)
        .battlefield
        .iter()
        .find(|b| b.card.game_id == found)
        .unwrap();
    assert_eq!(land.card.owner, Some(Two));
    let id = land.id;
    game.move_from_battlefield(One, id, Destination::Exile)
        .unwrap();
    assert!(game.player(Two).exile.iter().any(|c| c.game_id == found));
    assert!(game.granted_exile_lands(One).next().is_none());
}

#[test]
fn multiple_search_results_are_exiled_but_ordinary_draws_still_go_to_hand() {
    let mut actor = Player::default();
    actor.put_in_play(card(AGENT));
    let mut victim = Player::default();
    victim.hand.push(card("Scapeshift"));
    victim.library = ["Forest", "Swamp", "Island"].map(card).to_vec();
    for _ in 0..4 {
        victim.put_in_play(card("Forest"));
    }
    let mut game = Game::with_starting_player([actor, victim], Two);
    game.phase = Phase::Main1;
    game.cast_main(0, Target::None).unwrap();
    let lands: Vec<_> = game
        .player(Two)
        .battlefield
        .iter()
        .take(2)
        .map(|b| b.id)
        .collect();
    game.resolve_land_exchange(&lands, &[0, 2]).unwrap();
    assert_eq!(game.granted_exile_lands(One).count(), 2);
    assert_eq!(game.player(Two).battlefield.len(), 2);
    game.draw_cards(Two, 1);
    assert_eq!(game.player(Two).hand[0].name, "Swamp");
    assert_eq!(game.player(Two).exile.len(), 2);
}

#[test]
fn unrestricted_tutors_and_searches_for_the_top_of_the_library_use_the_same_replacement() {
    for spell in ["Demonic Tutor", "Mystical Tutor", "Entomb"] {
        let mut actor = Player::default();
        actor.put_in_play(card(AGENT));
        let mut victim = Player::default();
        victim.hand.push(card(spell));
        victim.library = ["Forest", "Doom Blade"].map(card).to_vec();
        let mut game = Game::with_starting_player([actor, victim], Two);
        game.phase = Phase::Main1;
        game.cast_without_paying(Two, 0, Target::None).unwrap();
        if spell == "Entomb" {
            game.resolve_graveyard_search(Some(0)).unwrap();
        } else {
            game.resolve_library_tutor(&[0], (spell == "Demonic Tutor").then_some(0))
                .unwrap();
        }
        assert!(game.player(Two).hand.is_empty());
        assert_eq!(game.player(Two).library[0].name, "Forest");
        assert_eq!(game.player(Two).exile[0].name, "Doom Blade");
        assert_eq!(game.granted_exile_sources(One).count(), 1);
    }
}

#[test]
#[ignore = "benchmark driven by tools/reference.sh"]
fn opposition_benchmark() {
    let forest = card("Forest");
    for batch in 0..9 {
        let mut game = draw_fixture(true, 1_000);
        for _ in 0..103 {
            game.add_card_to_zone(Two, PlayerZone::Library, forest.clone());
        }
        let start = std::time::Instant::now();
        for _ in 0..100 {
            game.phase = Phase::Upkeep;
            game.advance().unwrap();
            game.resolve_top().unwrap();
        }
        let elapsed = start.elapsed().as_nanos();
        assert_eq!(game.player(Two).life, 700);
        assert_eq!(game.player(Two).exile.len(), 100);
        assert_eq!(game.player(Two).library.len(), 6);
        assert!(game.player(Two).hand.is_empty());
        assert_eq!(game.stack_size(), 0);
        if batch >= 2 {
            println!("BENCH {elapsed}");
        }
    }
}
