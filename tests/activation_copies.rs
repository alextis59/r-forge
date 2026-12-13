use forge_native::{
    ai_timeout::Sessions,
    catalog::Catalog,
    duel::{AiPolicy, parse_card, play_ai_phase},
    game::{
        AbilityKind, Card, CastFrom, Destination, Game, Outcome, Phase, Player, Seat, Target,
        board_ability::{Play, Targets},
        depths::PermanentRef,
    },
    mana::Color,
};
use std::sync::OnceLock;

use Seat::{One, Two};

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

fn player(board: &[&str], hand: &[&str]) -> Player<'static> {
    let mut player = Player::default();
    for name in board {
        player.put_in_play(card(name));
    }
    player.hand = hand.iter().map(|name| card(name)).collect();
    player.library = vec![card("Island"); 4];
    player
}

fn main_phase(own: Player<'static>, enemy: Player<'static>) -> Game<'static> {
    let mut game = Game::new([own, enemy]);
    game.phase = Phase::Main1;
    game.check_state_effects();
    game
}

fn body(game: &Game, seat: Seat, name: &str) -> PermanentRef {
    PermanentRef {
        controller: seat,
        id: game
            .player(seat)
            .battlefield
            .iter()
            .find(|b| b.card.name == name)
            .unwrap()
            .id,
    }
}

fn activate_untap(game: &mut Game, source: PermanentRef) {
    game.activate_board_ability(Play {
        source,
        ability: 0,
        targets: Targets::All,
    })
    .unwrap();
}

fn is_tapped(game: &Game, source: PermanentRef) -> bool {
    game.player(source.controller)
        .battlefield
        .iter()
        .find(|b| b.id == source.id)
        .unwrap()
        .tapped
}

fn trace_monolith(game: &Game, rock: PermanentRef, label: &str) {
    println!(
        "TRACE activation-copy|{label}|{}|{}|{}",
        is_tapped(game, rock),
        game.player(One).mana_pool.len(),
        game.stack_size()
    );
}

#[test]
fn copies_resolve_above_the_original_and_never_trigger_rings_again() {
    let mut game = main_phase(
        player(
            &[
                "Basalt Monolith",
                "Rings of Brighthearth",
                "Plains",
                "Plains",
            ],
            &[],
        ),
        player(&[], &[]),
    );
    let rock = body(&game, One, "Basalt Monolith");
    game.activate_mana(One, rock.id, Color::Colorless, None)
        .unwrap();
    assert_eq!(game.player(One).mana_pool.len(), 3);
    assert_eq!(game.stack_size(), 0);
    trace_monolith(&game, rock, "mana");
    activate_untap(&mut game, rock);
    let objects: Vec<_> = game.abilities_on_stack().collect();
    assert_eq!(
        objects.iter().map(|a| a.kind).collect::<Vec<_>>(),
        [AbilityKind::Activated, AbilityKind::Triggered]
    );
    trace_monolith(&game, rock, "trigger");
    game.resolve_activated_ability_copy(true, None).unwrap();
    let objects: Vec<_> = game.abilities_on_stack().collect();
    assert_eq!(objects.len(), 2);
    assert!(objects.iter().all(|a| a.kind == AbilityKind::Activated));
    assert_ne!(objects[0].id, objects[1].id);
    trace_monolith(&game, rock, "copy");
    game.resolve_top().unwrap();
    assert!(!is_tapped(&game, rock));
    trace_monolith(&game, rock, "copy-resolved");
    game.activate_mana(One, rock.id, Color::Colorless, None)
        .unwrap();
    game.resolve_top().unwrap();
    assert!(!is_tapped(&game, rock));
    assert_eq!(game.player(One).mana_pool.len(), 3);
    trace_monolith(&game, rock, "original-resolved");
}

#[test]
fn copies_survive_the_original_being_countered_and_rings_leaving() {
    let mut game = main_phase(
        player(
            &[
                "Basalt Monolith",
                "Rings of Brighthearth",
                "Plains",
                "Plains",
            ],
            &[],
        ),
        player(&["Island"], &["Stifle"]),
    );
    let rock = body(&game, One, "Basalt Monolith");
    let rings = body(&game, One, "Rings of Brighthearth");
    game.activate_mana(One, rock.id, Color::Colorless, None)
        .unwrap();
    activate_untap(&mut game, rock);
    let original = game.abilities_on_stack().next().unwrap().id;
    game.move_from_battlefield(One, rings.id, Destination::Graveyard)
        .unwrap();
    game.cast_with_priority(Two, CastFrom::Hand(0), Target::Ability(original), 0)
        .unwrap();
    game.resolve_top().unwrap();
    assert_eq!(game.stack_size(), 1);
    trace_monolith(&game, rock, "original-countered");
    game.resolve_activated_ability_copy(true, None).unwrap();
    game.resolve_top().unwrap();
    assert!(!is_tapped(&game, rock));
    trace_monolith(&game, rock, "countered-copy-resolved");
}

#[test]
fn the_copy_can_change_targets_without_paying_the_original_activation_again() {
    let mut game = main_phase(
        player(
            &[
                "Rings of Brighthearth",
                "Prodigal Sorcerer",
                "Plains",
                "Plains",
            ],
            &[],
        ),
        player(&["Llanowar Elves"], &[]),
    );
    let wizard = body(&game, One, "Prodigal Sorcerer");
    let elf = body(&game, Two, "Llanowar Elves");
    let rings = body(&game, One, "Rings of Brighthearth");
    game.activate_damage(One, wizard.id, Target::Player(Two))
        .unwrap();
    assert!(
        game.resolve_activated_ability_copy(true, Some(Targets::One(rings)))
            .is_err()
    );
    assert_eq!(game.stack_size(), 2);
    assert_eq!(
        game.player(One)
            .battlefield
            .iter()
            .filter(|b| b.card.is_land() && b.tapped)
            .count(),
        0
    );
    game.resolve_activated_ability_copy(true, Some(Targets::One(elf)))
        .unwrap();
    game.resolve_top().unwrap();
    assert_eq!(game.player(Two).life, 20);
    assert!(
        game.player(Two)
            .graveyard
            .iter()
            .any(|c| c.name == "Llanowar Elves")
    );
    game.resolve_top().unwrap();
    assert_eq!(game.player(Two).life, 19);
    assert!(is_tapped(&game, wizard));
    println!(
        "TRACE activation-copy|retargeted|{}|{}|{}",
        game.player(Two).life,
        game.player(Two).graveyard.len(),
        game.stack_size()
    );
}

#[test]
fn each_rings_triggers_once_and_payment_is_optional() {
    let mut game = main_phase(
        player(
            &[
                "Grim Monolith",
                "Rings of Brighthearth",
                "Rings of Brighthearth",
                "Plains",
                "Plains",
                "Plains",
            ],
            &[],
        ),
        player(&[], &[]),
    );
    let rock = body(&game, One, "Grim Monolith");
    game.activate_mana(One, rock.id, Color::Colorless, None)
        .unwrap();
    activate_untap(&mut game, rock);
    assert_eq!(game.stack_size(), 3);
    game.resolve_activated_ability_copy(false, None).unwrap();
    game.resolve_activated_ability_copy(true, None).unwrap();
    assert_eq!(game.stack_size(), 2);
    game.resolve_stack().unwrap();
    assert!(!is_tapped(&game, rock));
    trace_monolith(&game, rock, "two-rings-one-payment");
    game.activate_mana(One, rock.id, Color::Colorless, None)
        .unwrap();
    game.phase = Phase::End;
    game.advance().unwrap();
    game.phase = Phase::End;
    game.advance().unwrap();
    assert_eq!(game.active, One);
    assert!(is_tapped(&game, rock));
}

#[test]
fn the_ai_uses_the_mana_between_resolutions_to_win_with_walking_ballista() {
    let mut defender = player(&[], &[]);
    defender.life = 4;
    let mut game = main_phase(
        player(
            &[
                "Basalt Monolith",
                "Rings of Brighthearth",
                "Plains",
                "Plains",
            ],
            &["Walking Ballista"],
        ),
        defender,
    );
    play_ai_phase(
        &mut game,
        &Sessions::default(),
        &[AiPolicy::default(); 2],
        42,
    )
    .unwrap();
    assert_eq!(game.outcome, Outcome::Win(One));
}

#[test]
fn sacrificing_rings_as_part_of_a_cost_leaves_no_copy_trigger() {
    let mut game = main_phase(
        player(
            &[
                "Arcbound Ravager",
                "Rings of Brighthearth",
                "Plains",
                "Plains",
            ],
            &[],
        ),
        player(&[], &[]),
    );
    let ravager = body(&game, One, "Arcbound Ravager");
    let rings = body(&game, One, "Rings of Brighthearth");
    game.activate_sacrifice_counters(One, ravager.id, rings.id)
        .unwrap();
    assert_eq!(game.stack_size(), 1);
    assert_eq!(
        game.abilities_on_stack().next().unwrap().kind,
        AbilityKind::Activated
    );
    game.resolve_top().unwrap();
    assert_eq!(game.player(One).graveyard[0].name, "Rings of Brighthearth");
}

#[test]
fn a_copy_uses_its_own_target_without_sacrificing_a_second_land() {
    let mut game = main_phase(
        player(
            &[
                "Agent of Shauku",
                "Rings of Brighthearth",
                "Grizzly Bears",
                "Runeclaw Bear",
                "Swamp",
                "Swamp",
                "Swamp",
                "Swamp",
            ],
            &[],
        ),
        player(&[], &[]),
    );
    let agent = body(&game, One, "Agent of Shauku");
    let land = body(&game, One, "Swamp");
    let grizzly = body(&game, One, "Grizzly Bears");
    let runeclaw = body(&game, One, "Runeclaw Bear");
    game.activate_board_ability_sacrificing(
        Play {
            source: agent,
            ability: 0,
            targets: Targets::One(grizzly),
        },
        &[land.id],
    )
    .unwrap();
    game.resolve_activated_ability_copy(true, Some(Targets::One(runeclaw)))
        .unwrap();
    game.resolve_stack().unwrap();
    let p = game.player(One);
    assert_eq!(p.graveyard.len(), 1);
    for bear in [grizzly, runeclaw] {
        assert_eq!(
            p.battlefield
                .iter()
                .find(|b| b.id == bear.id)
                .unwrap()
                .power_toughness(),
            Some((4, 2))
        );
    }
}

#[test]
#[ignore = "timed reference comparison"]
fn activation_copy_benchmark() {
    for batch in 0..9 {
        let mut game = main_phase(
            player(
                &[
                    "Basalt Monolith",
                    "Rings of Brighthearth",
                    "Plains",
                    "Plains",
                ],
                &[],
            ),
            player(&[], &[]),
        );
        let rock = body(&game, One, "Basalt Monolith");
        let start = std::time::Instant::now();
        for _ in 0..100 {
            game.activate_mana(One, rock.id, Color::Colorless, None)
                .unwrap();
            activate_untap(&mut game, rock);
            game.resolve_top().unwrap();
            game.resolve_top().unwrap();
            game.activate_mana(One, rock.id, Color::Colorless, None)
                .unwrap();
            game.resolve_top().unwrap();
        }
        let elapsed = start.elapsed().as_nanos();
        let pool = &game.player(One).mana_pool;
        assert_eq!(pool.len(), 102);
        assert!(pool.iter().all(|&mana| mana == 1 << Color::Colorless as u8));
        assert!(!is_tapped(&game, rock));
        assert_eq!(game.stack_size(), 0);
        if batch >= 2 {
            println!("BENCH {elapsed}");
        }
    }
}
