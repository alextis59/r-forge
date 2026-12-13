use forge_native::{
    ai_timeout::Sessions,
    catalog::Catalog,
    duel::{AiPolicy, PriorityPlay, choose_priority_play, parse_card, play_ai_phase},
    game::{
        Card, CastFrom, Destination, Game, Outcome, Phase, Player, Seat,
        Seat::{One, Three, Two},
        Target,
        board_ability::{Play, Targets},
        depths::PermanentRef,
    },
};
use std::sync::OnceLock;

const BROADSIDE: &str = "Broadside Bombardiers";
const MAI: &str = "Mai, Scornful Striker";
const SHREDDER: &str = "Super Shredder";

fn card(name: &str) -> Card<'static> {
    static CATALOG: OnceLock<Catalog> = OnceLock::new();
    let catalog = CATALOG.get_or_init(|| Catalog::installed().unwrap());
    parse_card(catalog.get(name).unwrap()).unwrap_or_else(|error| panic!("{name}: {error}"))
}

fn player(board: &[&str], hand: &[&str]) -> Player<'static> {
    let mut player = Player::default();
    player.library = vec![card("Island"); 8];
    player.hand = hand.iter().map(|name| card(name)).collect();
    for name in board {
        player.put_in_play(card(name));
    }
    player
}

fn body(game: &Game, seat: Seat, name: &str) -> PermanentRef {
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

#[test]
fn bombardiers_boast_excludes_itself_and_uses_the_sacrificed_cards_mana_value() {
    for (mode, fodder, life) in [
        ("artifact", "Mind Stone", 16),
        ("creature", "Hill Giant", 14),
    ] {
        let mut game = Game::new([
            player(&[BROADSIDE, fodder, "Island"], &[]),
            player(&["Grizzly Bears"], &[]),
        ]);
        let source = body(&game, One, BROADSIDE);
        let paid = body(&game, One, fodder);
        let land = body(&game, One, "Island");
        let other = body(&game, Two, "Grizzly Bears");
        let play = Play {
            source,
            ability: 0,
            targets: Targets::Player(Two),
        };
        game.phase = Phase::Main1;
        assert!(
            game.activate_board_ability_sacrificing(play, &[paid.id])
                .is_err()
        );
        game.phase = Phase::Combat;
        game.declare_attackers(&[0], |_| true).unwrap();
        for illegal in [source, land, other] {
            assert!(
                game.activate_board_ability_sacrificing(play, &[illegal.id])
                    .is_err()
            );
        }
        game.activate_board_ability_sacrificing(play, &[paid.id])
            .unwrap();
        assert_eq!(game.player(One).graveyard[0].name, fodder);
        assert_eq!(game.player(Two).life, 20);
        game.move_from_battlefield(One, source.id, Destination::Hand)
            .unwrap();
        game.resolve_stack().unwrap();
        assert_eq!(game.player(Two).life, life);
        println!(
            "TRACE vintage-interactions|boast-{mode}|{life}|{}",
            game.player(One).graveyard.len()
        );
    }
}

#[test]
fn bombardiers_can_damage_a_creature_and_birgi_allows_a_second_boast() {
    let mut game = Game::new([
        player(
            &[
                BROADSIDE,
                "Mind Stone",
                "Hill Giant",
                "Birgi, God of Storytelling",
            ],
            &[],
        ),
        player(&["Grizzly Bears"], &[]),
    ]);
    game.phase = Phase::Combat;
    game.declare_attackers(&[0], |_| true).unwrap();
    let mut play = Play {
        source: body(&game, One, BROADSIDE),
        ability: 0,
        targets: Targets::One(body(&game, Two, "Grizzly Bears")),
    };
    let artifact = body(&game, One, "Mind Stone");
    let creature = body(&game, One, "Hill Giant");
    let birgi = body(&game, One, "Birgi, God of Storytelling");
    game.activate_board_ability_sacrificing(play, &[artifact.id])
        .unwrap();
    game.resolve_top().unwrap();
    assert!(game.player(Two).battlefield.is_empty());
    let mut ordinary = game.clone();
    ordinary
        .move_from_battlefield(One, birgi.id, Destination::Hand)
        .unwrap();
    play.targets = Targets::Player(Two);
    assert!(
        ordinary
            .activate_board_ability_sacrificing(play, &[creature.id])
            .is_err()
    );
    game.activate_board_ability_sacrificing(play, &[creature.id])
        .unwrap();
    game.resolve_top().unwrap();
    assert!(
        game.activate_board_ability_sacrificing(play, &[birgi.id])
            .is_err()
    );
    let life = game.player(Two).life;
    assert_eq!(life, 14);
    println!(
        "TRACE vintage-interactions|boast-birgi|{life}|{}",
        game.player(Two).graveyard.len()
    );
}

#[test]
fn bombardiers_heuristic_uses_an_artifact_to_finish_an_opponent() {
    let mut defender = player(&[], &[]);
    defender.life = 4;
    let mut game = Game::new([player(&[BROADSIDE, "Mind Stone"], &[]), defender]);
    game.phase = Phase::Combat;
    let mut automatic = game.clone();
    play_ai_phase(
        &mut automatic,
        &Sessions::default(),
        &[AiPolicy::default(); 2],
        42,
    )
    .unwrap();
    assert_eq!(automatic.outcome, Outcome::Win(One));
    game.declare_attackers(&[0], |_| true).unwrap();
    let play = choose_priority_play(&mut game, One, AiPolicy::default()).unwrap();
    assert!(matches!(&play, PriorityPlay::BoardAbility(a) if a.targets == Targets::Player(Two)));
    game.play_priority_action(One, play).unwrap();
    game.resolve_top().unwrap();
    assert_eq!(game.outcome, Outcome::Win(One));
}

#[test]
fn mai_charges_the_actual_noncreature_caster_in_a_three_player_game() {
    let mut game = Game::before_table_play(
        vec![
            player(&[MAI], &["Opt"]),
            player(&[], &["Opt"]),
            player(&[], &["Grizzly Bears", "Opt"]),
        ],
        One,
        &[None; 3],
    )
    .unwrap();
    game.phase = Phase::Main1;
    game.cast_without_paying(Three, 0, Target::None).unwrap();
    assert_eq!(game.stack_size(), 1);
    game.resolve_stack().unwrap();
    for seat in [One, Two, Three] {
        game.cast_without_paying(seat, 0, Target::None).unwrap();
        assert_eq!(game.stack_size(), 2);
        game.resolve_stack().unwrap();
    }
    assert!(
        [One, Two, Three]
            .iter()
            .all(|&seat| game.player(seat).life == 18)
    );
}

#[test]
fn mai_triggers_on_the_cast_even_when_the_noncreature_spell_is_countered() {
    let mut game = Game::new([
        player(&[MAI], &["Opt"]),
        player(&["Island", "Island"], &["Counterspell"]),
    ]);
    game.phase = Phase::Main1;
    game.cast_without_paying(One, 0, Target::None).unwrap();
    let spell = game.top_spell_id().unwrap();
    game.cast_with_priority(Two, CastFrom::Hand(0), Target::Spell(spell), 0)
        .unwrap();
    let mai = body(&game, One, MAI);
    game.move_from_battlefield(One, mai.id, Destination::Hand)
        .unwrap();
    game.resolve_stack().unwrap();
    let (own, other) = (game.player(One).life, game.player(Two).life);
    assert_eq!((own, other), (18, 18));
    println!("TRACE vintage-interactions|mai-countered|{own}|{other}");
}

#[test]
fn mai_triggers_once_for_grapeshot_and_ignores_its_storm_copy() {
    let mut game = Game::new([
        player(&[MAI], &["Grizzly Bears", "Grapeshot"]),
        player(&[], &[]),
    ]);
    game.phase = Phase::Main1;
    game.cast_without_paying(One, 0, Target::None).unwrap();
    game.resolve_stack().unwrap();
    game.cast_without_paying(One, 0, Target::Player(Two))
        .unwrap();
    game.resolve_stack().unwrap();
    assert_eq!((game.player(One).life, game.player(Two).life), (18, 18));
    println!("TRACE vintage-interactions|mai-storm|18|18");
}

#[test]
fn shredder_counts_other_permanents_including_lands_and_artifacts() {
    let mut game = Game::new([
        player(&[SHREDDER, "Island"], &["Shatterstorm"]),
        player(&["Mind Stone", "Sol Ring", "Grizzly Bears"], &[]),
    ]);
    game.phase = Phase::Main1;
    let shredder = body(&game, One, SHREDDER);
    let island = body(&game, One, "Island");
    let bear = body(&game, Two, "Grizzly Bears");
    game.move_from_battlefield(One, island.id, Destination::Hand)
        .unwrap();
    game.move_from_battlefield(Two, bear.id, Destination::Exile)
        .unwrap();
    assert_eq!(game.stack_size(), 2);
    game.resolve_stack().unwrap();
    game.cast_without_paying(One, 0, Target::None).unwrap();
    game.resolve_top().unwrap();
    assert_eq!(game.stack_size(), 2);
    game.resolve_stack().unwrap();
    let counters = game.player(One).battlefield[0].plus_one_counters;
    assert_eq!(counters, 4);
    println!(
        "TRACE vintage-interactions|shredder-departures|{counters}|{}",
        game.player(Two).graveyard.len()
    );
    game.move_from_battlefield(One, shredder.id, Destination::Graveyard)
        .unwrap();
    assert_eq!(game.stack_size(), 0);
}

#[test]
fn shredder_sees_other_creatures_leave_in_the_same_batch_as_itself() {
    let mut game = Game::new([
        player(&[SHREDDER, "Hill Giant"], &["Wrath of God"]),
        player(&["Grizzly Bears"], &[]),
    ]);
    game.phase = Phase::Main1;
    game.cast_without_paying(One, 0, Target::None).unwrap();
    game.resolve_top().unwrap();
    assert_eq!(game.stack_size(), 2);
    println!(
        "TRACE vintage-interactions|shredder-simultaneous|{}",
        game.stack_size()
    );
    game.resolve_stack().unwrap();
    assert!(game.player(One).battlefield.is_empty());
}

#[test]
fn teysa_doubles_only_the_shredder_trigger_caused_by_a_creature_dying() {
    let mut game = Game::new([
        player(&[SHREDDER, "Teysa Karlov"], &[]),
        player(&["Grizzly Bears", "Sol Ring", "Hill Giant"], &[]),
    ]);
    game.phase = Phase::Main1;
    for (name, destination, triggers) in [
        ("Grizzly Bears", Destination::Graveyard, 2),
        ("Sol Ring", Destination::Graveyard, 1),
        ("Hill Giant", Destination::Exile, 1),
    ] {
        let departing = body(&game, Two, name);
        game.move_from_battlefield(Two, departing.id, destination)
            .unwrap();
        assert_eq!(game.stack_size(), triggers);
        game.resolve_stack().unwrap();
    }
    assert_eq!(game.player(One).battlefield[0].plus_one_counters, 4);
}

#[test]
fn an_old_departure_trigger_cannot_place_counters_on_a_returned_shredder() {
    let mut game = Game::new([player(&[SHREDDER], &[]), player(&["Grizzly Bears"], &[])]);
    game.phase = Phase::Main1;
    let bear = body(&game, Two, "Grizzly Bears");
    let shredder = body(&game, One, SHREDDER);
    game.move_from_battlefield(Two, bear.id, Destination::Hand)
        .unwrap();
    game.move_from_battlefield(One, shredder.id, Destination::Hand)
        .unwrap();
    game.put_from_hand_onto_battlefield(One, 0).unwrap();
    assert_eq!(game.stack_size(), 1);
    game.resolve_stack().unwrap();
    assert_eq!(game.player(One).battlefield[0].plus_one_counters, 0);
}
