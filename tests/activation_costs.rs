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

fn game(a: Player<'static>, b: Player<'static>) -> Game<'static> {
    let mut game = Game::new([a, b]);
    game.phase = Phase::Main1;
    game.check_state_effects();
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
            .unwrap()
            .id,
    }
}

fn clue_draw(game: &Game, seat: Seat) -> Play {
    let id = game
        .player(seat)
        .battlefield
        .iter()
        .find(|body| body.card.has_type("Clue"))
        .unwrap()
        .id;
    Play {
        source: PermanentRef {
            controller: seat,
            id,
        },
        targets: Targets::All,
        ability: 0,
    }
}

fn cast_aura(game: &mut Game, target: PermanentRef) {
    game.cast_main(0, target.target()).unwrap();
    game.resolve_stack().unwrap();
}

fn activate_self_untap(game: &mut Game, source: PermanentRef) {
    game.activate_board_ability(Play {
        source,
        targets: Targets::All,
        ability: 0,
    })
    .unwrap();
    assert_eq!(
        game.abilities_on_stack().next().unwrap().kind,
        AbilityKind::Activated
    );
    game.resolve_stack().unwrap();
}

#[test]
fn threshold_lands_check_graveyards_before_the_cost_is_paid() {
    use forge_native::game::card_identity::PlayerZone;

    for (name, basic) in [
        ("Barbarian Ring", "Mountain"),
        ("Cabal Pit", "Swamp"),
        ("Centaur Garden", "Forest"),
        ("Nomad Stadium", "Plains"),
    ] {
        let mut game = game(
            player(&[name, basic, "Grizzly Bears"], &[]),
            player(&["Hill Giant"], &[]),
        );
        let play = Play {
            source: reference(&game, One, name),
            ability: 0,
            targets: match name {
                "Barbarian Ring" => Targets::Player(Two),
                "Cabal Pit" => Targets::One(reference(&game, Two, "Hill Giant")),
                "Centaur Garden" => Targets::One(reference(&game, One, "Grizzly Bears")),
                _ => Targets::All,
            },
        };
        for _ in 0..6 {
            game.add_card_to_zone(One, PlayerZone::Graveyard, card("Island"));
        }
        let at_six = game.activate_board_ability(play).is_ok();
        assert!(!at_six);
        assert_eq!(game.player(One).graveyard.len(), 6);
        assert!(game.player(One).battlefield.iter().all(|body| !body.tapped));
        game.add_card_to_zone(One, PlayerZone::Graveyard, card("Island"));
        game.activate_board_ability(play).unwrap();
        let graveyard = game.player(One).graveyard.len();
        assert_eq!(graveyard, 8);
        assert_eq!([game.player(One).life, game.player(Two).life], [20, 20]);
        game.resolve_stack().unwrap();
        let own_life = game.player(One).life;
        let opponent_life = game.player(Two).life;
        let bear = game
            .player(One)
            .battlefield
            .iter()
            .find(|b| b.card.name == "Grizzly Bears")
            .unwrap()
            .power_toughness()
            .unwrap();
        let giant = game.player(Two).battlefield[0].power_toughness().unwrap();
        assert_eq!(
            (own_life, opponent_life, bear, giant),
            match name {
                "Barbarian Ring" => (20, 18, (2, 2), (3, 3)),
                "Cabal Pit" => (20, 20, (2, 2), (1, 1)),
                "Centaur Garden" => (20, 20, (5, 5), (3, 3)),
                _ => (24, 20, (2, 2), (3, 3)),
            }
        );
        println!(
            "TRACE activation-cost|land-threshold|{name}|{at_six}|{graveyard}|{own_life}|{opponent_life}|{}|{}|{}|{}",
            bear.0, bear.1, giant.0, giant.1
        );
    }
}

#[test]
fn desert_abilities_use_the_selected_desert_and_apply_their_printed_effect() {
    use forge_native::game::card_identity::PlayerZone;

    for (name, basic, sorcery) in [
        ("Hashep Oasis", "Forest", true),
        ("Ipnu Rivulet", "Island", false),
        ("Ramunap Ruins", "Mountain", false),
        ("Shefet Dunes", "Plains", true),
    ] {
        let mut game = game(
            player(&[name, basic, basic, basic, basic, "Grizzly Bears"], &[]),
            player(&["Hill Giant"], &[]),
        );
        let play = Play {
            source: reference(&game, One, name),
            ability: 0,
            targets: match name {
                "Hashep Oasis" => Targets::One(reference(&game, One, "Grizzly Bears")),
                "Ipnu Rivulet" => Targets::Player(Two),
                _ => Targets::All,
            },
        };
        if sorcery {
            game.phase = Phase::Upkeep;
            assert!(game.activate_board_ability(play).is_err());
            game.phase = Phase::Main1;
        }
        let invalid = reference(&game, One, basic);
        assert!(
            game.activate_board_ability_sacrificing(play, &[invalid.id])
                .is_err()
        );
        assert!(game.player(One).graveyard.is_empty());
        assert!(game.player(One).battlefield.iter().all(|b| !b.tapped));

        let mut alternate = game.clone();
        alternate.add_card_to_zone(One, PlayerZone::Battlefield, card("Desert"));
        let desert = reference(&alternate, One, "Desert");
        alternate
            .activate_board_ability_sacrificing(play, &[desert.id])
            .unwrap();
        assert_eq!(alternate.player(One).graveyard[0].name, "Desert");
        assert!(
            alternate
                .player(One)
                .battlefield
                .iter()
                .any(|b| b.id == play.source.id && b.tapped)
        );

        game.activate_board_ability(play).unwrap();
        let sacrificed = game.player(One).graveyard[0].name;
        assert_eq!(sacrificed, name);
        assert_eq!(game.player(Two).life, 20);
        assert!(game.player(Two).graveyard.is_empty());
        game.resolve_stack().unwrap();
        let own_life = game.player(One).life;
        let opponent_life = game.player(Two).life;
        let milled = game.player(Two).graveyard.len();
        let bear = game
            .player(One)
            .battlefield
            .iter()
            .find(|b| b.card.name == "Grizzly Bears")
            .unwrap()
            .power_toughness()
            .unwrap();
        let giant = game.player(Two).battlefield[0].power_toughness().unwrap();
        assert_eq!(own_life, 20);
        assert_eq!(giant, (3, 3));
        assert_eq!(
            (opponent_life, milled, bear),
            match name {
                "Hashep Oasis" => (20, 0, (5, 5)),
                "Ipnu Rivulet" => (20, 4, (2, 2)),
                "Ramunap Ruins" => (18, 0, (2, 2)),
                _ => (20, 0, (3, 3)),
            }
        );
        println!(
            "TRACE activation-cost|desert-cost|{name}|{sacrificed}|{own_life}|{opponent_life}|{milled}|{}|{}|{}|{}",
            bear.0, bear.1, giant.0, giant.1
        );
    }
}

#[test]
fn desert_can_damage_an_attacker_only_during_end_of_combat() {
    let mut game = game(
        player(&["Grizzly Bears", "Hill Giant"], &[]),
        player(&["Desert"], &[]),
    );
    let attacker = reference(&game, One, "Grizzly Bears");
    let nonattacker = reference(&game, One, "Hill Giant");
    let play = Play {
        source: reference(&game, Two, "Desert"),
        ability: 0,
        targets: Targets::One(attacker),
    };
    game.phase = Phase::Combat;
    game.declare_attackers(&[0], |_| true).unwrap();
    let before_end = game.activate_board_ability(play).is_ok();
    assert!(!before_end);
    game.phase = Phase::CombatEnd;
    let wrong_target = game
        .activate_board_ability(Play {
            targets: Targets::One(nonattacker),
            ..play
        })
        .is_ok();
    assert!(!wrong_target);
    game.activate_board_ability(play).unwrap();
    assert_eq!(game.player(One).battlefield[0].marked_damage(), 0);
    game.resolve_stack().unwrap();
    let damage = game.player(One).battlefield[0].marked_damage();
    assert_eq!(damage, 1);
    println!("TRACE activation-cost|desert-combat|{before_end}|{wrong_target}|{damage}");
}

#[test]
fn ramunap_ruins_hits_both_opponents_in_a_shared_life_game() {
    let players = [
        player(
            &[
                "Ramunap Ruins",
                "Mountain",
                "Mountain",
                "Mountain",
                "Mountain",
            ],
            &[],
        ),
        player(&[], &[]),
        player(&[], &[]),
        player(&[], &[]),
    ];
    let mut game = Game::before_two_headed_giant(players, One, [0, 0, 1, 1]).unwrap();
    game.phase = Phase::Main1;
    game.activate_board_ability(Play {
        source: reference(&game, One, "Ramunap Ruins"),
        ability: 0,
        targets: Targets::All,
    })
    .unwrap();
    game.resolve_stack().unwrap();
    assert_eq!(
        Seat::ALL.map(|seat| game.player(seat).life),
        [30, 30, 26, 26]
    );
}

#[test]
fn land_life_gain_uses_the_paid_permanent_and_its_last_known_toughness() {
    for (name, sacrifice, variable, countered) in [
        ("Diamond Valley", "Grizzly Bears", true, false),
        ("Miren, the Moaning Well", "Grizzly Bears", true, false),
        ("Miren, the Moaning Well", "Grizzly Bears", true, true),
        ("High Market", "Grizzly Bears", false, false),
        ("Phyrexia's Core", "Ornithopter", false, false),
    ] {
        let hand: &[&str] = if variable { &["Giant Growth"] } else { &[] };
        let mut game = game(
            player(
                &[name, "Forest", "Plains", "Plains", "Plains", sacrifice],
                hand,
            ),
            player(&["Island"], if countered { &["Stifle"] } else { &[] }),
        );
        let payment = reference(&game, One, sacrifice);
        if variable {
            game.cast_main(0, payment.target()).unwrap();
            game.resolve_stack().unwrap();
            assert_eq!(
                game.player(One)
                    .battlefield
                    .last()
                    .unwrap()
                    .power_toughness(),
                Some((5, 5))
            );
        }
        let source = reference(&game, One, name);
        let play = Play {
            source,
            ability: 0,
            targets: Targets::All,
        };
        let basic = reference(&game, One, "Plains");
        assert!(
            game.activate_board_ability_sacrificing(play, &[basic.id])
                .is_err()
        );
        assert!(!game.player(One).battlefield[0].tapped);
        game.activate_board_ability_sacrificing(play, &[payment.id])
            .unwrap();
        let paid = game.player(One).graveyard.last().unwrap().name;
        assert_eq!(paid, sacrifice);
        assert_eq!(game.player(One).life, 20);
        if countered {
            let ability = game.abilities_on_stack().last().unwrap().id;
            game.cast_with_priority(Two, CastFrom::Hand(0), Target::Ability(ability), 0)
                .unwrap();
        }
        game.resolve_stack().unwrap();
        let life = game.player(One).life;
        assert_eq!(
            life,
            if countered {
                20
            } else if variable {
                25
            } else {
                21
            }
        );
        println!("TRACE activation-cost|land-life-sacrifice|{name}|{countered}|{paid}|{life}");
    }
}

#[test]
fn sacrifice_life_uses_the_printed_characteristic_and_resolves_follow_up_draws() {
    use forge_native::game::card_identity::PlayerZone;

    for (name, victim, blocked, expected_life, expected_draw) in [
        ("Faith Healer", "Glorious Anthem", false, 23, 0),
        ("Bushmeat Poacher", "Grizzly Bears", false, 25, 1),
        ("Bushmeat Poacher", "Grizzly Bears", true, 20, 1),
    ] {
        let is_poacher = name == "Bushmeat Poacher";
        let mut own = player(
            &[name, victim, "Forest", "Plains"],
            if is_poacher { &["Giant Growth"] } else { &[] },
        );
        own.battlefield[0].summoning_sick = false;
        let mut game = game(own, player(&[], &[]));
        let source = reference(&game, One, name);
        let paid = reference(&game, One, victim);
        if is_poacher {
            game.cast_main(0, paid.target()).unwrap();
            game.resolve_stack().unwrap();
        }
        let play = Play {
            source,
            ability: 0,
            targets: Targets::All,
        };
        assert!(
            game.activate_board_ability_sacrificing(play, &[source.id])
                .is_err()
        );
        game.activate_board_ability_sacrificing(play, &[paid.id])
            .unwrap();
        if blocked {
            game.add_card_to_zone(Two, PlayerZone::Battlefield, card("Sulfuric Vortex"));
        }
        assert_eq!(game.player(One).graveyard.last().unwrap().name, victim);
        assert_eq!(game.player(One).life, 20);
        game.resolve_stack().unwrap();
        let life = game.player(One).life;
        let drawn = game.player(One).hand.len();
        assert_eq!((life, drawn), (expected_life, expected_draw));
        println!(
            "TRACE activation-cost|sacrifice-life-measure|{name}|{blocked}|{victim}|{life}|{drawn}"
        );
    }
}

#[test]
fn starlit_sanctum_sacrifices_a_cleric_for_toughness_or_targets_a_player_for_power() {
    for (life_loss, hexproof, own_life, opposing_life) in [
        (false, false, 23, 20),
        (true, false, 20, 18),
        (true, true, 20, 20),
    ] {
        let source_name = "Starlit Sanctum";
        let cleric = "Tireless Missionaries";
        let mut game = game(
            player(
                &[source_name, cleric, "Grizzly Bears", "Plains", "Swamp"],
                &[],
            ),
            player(
                &["Plains", "Plains", "Plains"],
                if hexproof {
                    &["Teferi's Protection"]
                } else {
                    &[]
                },
            ),
        );
        let source = reference(&game, One, source_name);
        let noncleric = reference(&game, One, "Grizzly Bears");
        let priest = reference(&game, One, cleric);
        let play = Play {
            source,
            ability: usize::from(life_loss),
            targets: if life_loss {
                Targets::Player(Two)
            } else {
                Targets::All
            },
        };
        assert!(
            game.activate_board_ability_sacrificing(play, &[noncleric.id])
                .is_err()
        );
        assert!(game.player(One).graveyard.is_empty());
        game.activate_board_ability_sacrificing(play, &[priest.id])
            .unwrap();
        if hexproof {
            game.cast_with_priority(Two, CastFrom::Hand(0), Target::None, 0)
                .unwrap();
        }
        game.resolve_stack().unwrap();
        let paid = game.player(One).graveyard.last().unwrap().name;
        let (own, opposing) = (game.player(One).life, game.player(Two).life);
        assert_eq!((paid, own, opposing), (cleric, own_life, opposing_life));
        println!(
            "TRACE activation-cost|starlit-sanctum|{life_loss}|{hexproof}|{paid}|{own}|{opposing}"
        );
    }
}

#[test]
fn a_self_sacrifice_uses_the_sources_power_from_its_departed_visit() {
    let source = parse_card(concat!(
        "Name:Sacrifice fixture\n",
        "ManaCost:1 G\n",
        "Types:Creature Bear\n",
        "PT:3/2\n",
        "A:AB$ GainLife | Cost$ Sac<1/CARDNAME> | LifeAmount$ X\n",
        "SVar:X:Sacrificed$CardPower\n",
    ))
    .unwrap();
    let mut own = player(&["Forest"], &["Giant Growth"]);
    own.put_in_play(source);
    let mut game = game(own, player(&[], &[]));
    let source = reference(&game, One, "Sacrifice fixture");
    game.cast_main(0, source.target()).unwrap();
    game.resolve_stack().unwrap();
    game.activate_board_ability(Play {
        source,
        ability: 0,
        targets: Targets::All,
    })
    .unwrap();
    assert_eq!(game.player(One).life, 20);
    assert_eq!(
        game.player(One).graveyard.last().unwrap().name,
        "Sacrifice fixture"
    );
    game.resolve_stack().unwrap();
    assert_eq!(game.player(One).life, 26);
}

#[test]
fn sacrifice_damage_uses_mana_value_and_leaves_the_choice_to_the_activator() {
    let name = "Bosh, Iron Golem";
    for (paid, life) in [("Thran Dynamo", 16), (name, 12)] {
        let mut game = game(
            player(
                &[
                    name,
                    "Thran Dynamo",
                    "Mountain",
                    "Mountain",
                    "Mountain",
                    "Mountain",
                ],
                &[],
            ),
            player(&[], &[]),
        );
        let source = reference(&game, One, name);
        let chosen = reference(&game, One, paid);
        let play = Play {
            source,
            ability: 0,
            targets: Targets::Player(Two),
        };
        game.activate_board_ability_sacrificing(play, &[chosen.id])
            .unwrap();
        assert_eq!(game.player(One).graveyard.last().unwrap().name, paid);
        game.resolve_stack().unwrap();
        assert_eq!(game.player(Two).life, life);
        println!("TRACE activation-cost|sacrifice-damage-mana-value|{paid}|{life}");
    }
}

#[test]
fn copying_sacrifice_damage_changes_the_target_and_keeps_the_paid_card() {
    let mut own = player(
        &["Bosh, Iron Golem", "Thran Dynamo", "Rings of Brighthearth"],
        &[],
    );
    for _ in 0..6 {
        own.put_in_play(card("Mountain"));
    }
    let mut game = game(own, player(&["Hill Giant"], &[]));
    let bosh = reference(&game, One, "Bosh, Iron Golem");
    let dynamo = reference(&game, One, "Thran Dynamo");
    let giant = reference(&game, Two, "Hill Giant");
    game.activate_board_ability_sacrificing(
        Play {
            source: bosh,
            ability: 0,
            targets: Targets::Player(Two),
        },
        &[dynamo.id],
    )
    .unwrap();
    game.resolve_activated_ability_copy(true, Some(Targets::One(giant)))
        .unwrap();
    game.resolve_top().unwrap();
    assert_eq!(game.player(Two).life, 20);
    assert_eq!(game.player(Two).graveyard[0].name, "Hill Giant");
    game.resolve_stack().unwrap();
    assert_eq!(game.player(Two).life, 16);
    assert_eq!(game.player(One).graveyard.len(), 1);
}

#[test]
fn persist_returns_a_new_visit_before_damage_uses_the_sacrificed_power() {
    let name = "Aerie Ouphes";
    let mut game = game(
        player(&[name, "Forest"], &["Giant Growth"]),
        player(&["Serra Angel", "Grizzly Bears"], &[]),
    );
    let source = reference(&game, One, name);
    let angel = reference(&game, Two, "Serra Angel");
    let ground = reference(&game, Two, "Grizzly Bears");
    game.cast_main(0, source.target()).unwrap();
    game.resolve_stack().unwrap();
    let play = Play {
        source,
        ability: 0,
        targets: Targets::One(angel),
    };
    assert!(
        game.activate_board_ability(Play {
            targets: Targets::One(ground),
            ..play
        })
        .is_err()
    );
    game.activate_board_ability(play).unwrap();
    game.resolve_top().unwrap();
    let returned = game
        .player(One)
        .battlefield
        .iter()
        .find(|b| b.card.name == name)
        .unwrap();
    assert_ne!(returned.id, source.id);
    let power = returned.power_toughness().unwrap().0;
    assert_eq!(power, 2);
    game.resolve_stack().unwrap();
    let destroyed = game
        .player(Two)
        .graveyard
        .iter()
        .any(|card| card.name == "Serra Angel");
    assert!(destroyed);
    println!("TRACE activation-cost|sacrifice-damage-persist|{power}|{destroyed}");
}

#[test]
fn land_damage_checks_hellbent_snow_and_sacrifice_costs() {
    use forge_native::game::card_identity::PlayerZone;

    for (name, paid_card, damage) in [
        ("Keldon Megaliths", None, 1),
        ("Keldon Necropolis", Some("Grizzly Bears"), 2),
        ("Rath's Edge", Some("Rath's Edge"), 1),
        ("Mouth of Ronom", Some("Mouth of Ronom"), 4),
    ] {
        let mut own = player(
            &[name],
            if paid_card.is_none() {
                &["Island"]
            } else {
                &[]
            },
        );
        // The battlefield fixture starts with its lands untapped.
        own.battlefield[0].tapped = false;
        if name == "Keldon Necropolis" {
            own.put_in_play(card("Grizzly Bears"));
        }
        let mut game = game(own, player(&["Hill Giant"], &[]));
        let source = reference(&game, One, name);
        let mountain_count = match name {
            "Rath's Edge" => 4,
            "Keldon Megaliths" => 2,
            _ => 5,
        };
        for _ in 0..mountain_count {
            game.add_card_to_zone(One, PlayerZone::Battlefield, card("Mountain"));
        }
        let target = reference(&game, Two, "Hill Giant");
        let play = Play {
            source,
            ability: 0,
            targets: Targets::One(target),
        };
        if paid_card.is_none() || name == "Mouth of Ronom" {
            assert!(game.activate_board_ability(play).is_err());
            assert!(!game.player(One).battlefield[0].tapped);
        }
        if paid_card.is_none() {
            game.play_land(0).unwrap();
        }
        if name == "Mouth of Ronom" {
            game.add_card_to_zone(One, PlayerZone::Battlefield, card("Snow-Covered Mountain"));
        }
        if paid_card == Some("Rath's Edge") {
            game.activate_board_ability_sacrificing(play, &[source.id])
                .unwrap();
        } else {
            game.activate_board_ability(play).unwrap();
        }
        let paid = game.player(One).graveyard.last().map_or("none", |c| c.name);
        assert_eq!(paid, paid_card.unwrap_or("none"));
        game.resolve_stack().unwrap();
        let survived = !game.player(Two).battlefield.is_empty();
        let marked = game
            .player(Two)
            .battlefield
            .first()
            .map_or(0, |b| b.marked_damage());
        assert_eq!(
            (survived, marked),
            if damage > 3 {
                (false, 0)
            } else {
                (true, damage)
            }
        );
        println!("TRACE activation-cost|land-damage-payment|{name}|{paid}|{survived}|{marked}");
    }
}

#[test]
fn power_artifact_reduces_the_untap_cost_until_the_aura_leaves() {
    let mut game = game(
        player(&["Grim Monolith", "Island", "Island"], &["Power Artifact"]),
        player(&[], &[]),
    );
    let rock = reference(&game, One, "Grim Monolith");
    cast_aura(&mut game, rock);
    let aura = reference(&game, One, "Power Artifact");
    for expected in [1, 2] {
        game.activate_mana(One, rock.id, Color::Colorless, None)
            .unwrap();
        activate_self_untap(&mut game, rock);
        let pool = &game.player(One).mana_pool;
        assert_eq!(pool.len(), expected);
        assert!(pool.iter().all(|&m| m == 1 << Color::Colorless as u8));
        println!("TRACE activation-cost|grim-loop-{expected}|{}", pool.len());
    }
    game.move_from_battlefield(One, aura.id, Destination::Graveyard)
        .unwrap();
    game.activate_mana(One, rock.id, Color::Colorless, None)
        .unwrap();
    activate_self_untap(&mut game, rock);
    assert_eq!(game.player(One).mana_pool.len(), 1);
    println!(
        "TRACE activation-cost|grim-aura-gone|{}",
        game.player(One).mana_pool.len()
    );
}

#[test]
fn a_paid_mana_ability_uses_the_discount_in_the_automatic_spell_payment() {
    let mut game = game(
        player(
            &["Celestial Prism", "Island", "Island", "Plains"],
            &["Power Artifact", "Opt"],
        ),
        player(&[], &[]),
    );
    let prism = reference(&game, One, "Celestial Prism");
    cast_aura(&mut game, prism);
    let aura = reference(&game, One, "Power Artifact");
    let mut without_discount = game.clone();
    without_discount
        .move_from_battlefield(One, aura.id, Destination::Graveyard)
        .unwrap();
    assert!(without_discount.cast_main(0, Target::None).is_err());

    let mut manual = game.clone();
    manual
        .activate_mana_filter(One, prism.id, 0, &[Color::Blue])
        .unwrap();
    assert_eq!(manual.player(One).mana_pool, [1 << Color::Blue as u8]);
    assert_eq!(manual.stack_size(), 0);
    let tapped = manual
        .player(One)
        .battlefield
        .iter()
        .filter(|body| body.tapped)
        .count();
    assert_eq!(tapped, 4);
    println!(
        "TRACE activation-cost|mana-filter|{}|{tapped}",
        manual.player(One).mana_pool.len()
    );

    game.cast_main(0, Target::None).unwrap();
    assert!(game.player(One).mana_pool.is_empty());
    assert_eq!(
        game.player(One)
            .battlefield
            .iter()
            .filter(|body| body.tapped)
            .count(),
        4
    );
}

#[test]
fn the_discount_follows_the_enchanted_artifact_across_control_changes() {
    let mut game = game(
        player(
            &["Celestial Prism", "Island", "Island"],
            &["Power Artifact"],
        ),
        player(
            &["Island", "Island", "Island", "Island", "Mountain"],
            &["Steal Artifact"],
        ),
    );
    let prism = reference(&game, One, "Celestial Prism");
    cast_aura(&mut game, prism);
    let aura = reference(&game, One, "Power Artifact");
    game.phase = Phase::End;
    game.advance().unwrap();
    game.phase = Phase::Main1;
    assert_eq!(game.active, Two);
    cast_aura(&mut game, prism);
    let prism = reference(&game, Two, "Celestial Prism");
    let mut lost_discount = game.clone();
    lost_discount
        .move_from_battlefield(One, aura.id, Destination::Graveyard)
        .unwrap();
    assert!(
        lost_discount
            .activate_mana_filter(Two, prism.id, 0, &[Color::Blue])
            .is_err()
    );
    game.activate_mana_filter(Two, prism.id, 0, &[Color::Blue])
        .unwrap();
    assert!(game.player(One).mana_pool.is_empty());
    assert_eq!(game.player(Two).mana_pool, [1 << Color::Blue as u8]);
    println!(
        "TRACE activation-cost|stolen-filter|{}|{}",
        game.player(One).mana_pool.len(),
        game.player(Two).mana_pool.len()
    );
}

#[test]
fn creature_discounts_preserve_colored_mana_and_at_least_one_mana() {
    let own = player(
        &[
            "Training Grounds",
            "Training Grounds",
            "Jade Mage",
            "Sliver Queen",
            "Forest",
        ],
        &["Grizzly Bears"],
    );
    let other = player(&["Jade Mage", "Forest"], &[]);
    let mut game = game(own, other);
    let jade = reference(&game, One, "Jade Mage");
    let queen = reference(&game, One, "Sliver Queen");
    assert!(game.cast_main(0, Target::None).is_err());
    let enemy_mage = reference(&game, Two, "Jade Mage");
    assert!(game.activate_tokens(Two, enemy_mage.id).is_err());
    let mut other_color = game.clone();
    // Both reductions apply to the Queen, but the one mana minimum still consumes the Forest.
    other_color.activate_tokens(One, queen.id).unwrap();
    other_color.resolve_stack().unwrap();
    let min = other_color
        .player(One)
        .battlefield
        .iter()
        .filter(|body| body.tapped)
        .count();
    assert_eq!(min, 1);
    assert!(other_color.activate_tokens(One, queen.id).is_err());
    println!("TRACE activation-cost|minimum-one|{min}");
    game.activate_tokens(One, jade.id).unwrap();
    game.resolve_stack().unwrap();
    let made = game
        .player(One)
        .battlefield
        .iter()
        .filter(|body| body.card.is_token)
        .count();
    assert_eq!(made, 1);
    println!("TRACE activation-cost|colored-creature|{made}");

    let mut no_green = self::game(
        player(&["Training Grounds", "Jade Mage", "Plains"], &[]),
        player(&[], &[]),
    );
    let jade = reference(&no_green, One, "Jade Mage");
    assert!(no_green.activate_tokens(One, jade.id).is_err());
}

#[test]
fn global_and_power_based_discounts_use_current_sources() {
    let mut global = game(
        player(&["Heartstone"], &[]),
        player(&["Sliver Queen", "Forest"], &[]),
    );
    let queen = reference(&global, Two, "Sliver Queen");
    global.activate_tokens(Two, queen.id).unwrap();
    global.resolve_stack().unwrap();
    assert!(
        global
            .player(Two)
            .battlefield
            .iter()
            .any(|b| b.card.is_token)
    );
    println!(
        "TRACE activation-cost|global-discount|{}",
        global
            .player(Two)
            .battlefield
            .iter()
            .filter(|b| b.card.is_token)
            .count()
    );

    let mut dynamic = game(
        player(
            &[
                "Agatha of the Vile Cauldron",
                "Drogskol Cavalry",
                "Forest",
                "Plains",
            ],
            &["Giant Growth"],
        ),
        player(&[], &[]),
    );
    let cavalry = reference(&dynamic, One, "Drogskol Cavalry");
    let agatha = reference(&dynamic, One, "Agatha of the Vile Cauldron");
    assert!(dynamic.activate_tokens(One, cavalry.id).is_err());
    dynamic.cast_main(0, agatha.target()).unwrap();
    dynamic.resolve_stack().unwrap();
    dynamic.activate_tokens(One, cavalry.id).unwrap();
    dynamic.resolve_stack().unwrap();
    assert!(
        dynamic
            .player(One)
            .battlefield
            .iter()
            .any(|b| b.card.is_token && b.card.has_type("Spirit"))
    );
    println!(
        "TRACE activation-cost|source-power|{}",
        dynamic
            .player(One)
            .battlefield
            .iter()
            .filter(|b| b.card.is_token)
            .count()
    );
}

#[test]
fn investigating_creates_a_clue_the_gadgeteer_can_discount() {
    let mut game = game(
        player(&["Forensic Gadgeteer", "Forest"], &["Ornithopter"]),
        player(&[], &[]),
    );
    game.cast_main(0, Target::None).unwrap();
    assert_eq!(game.stack_size(), 2);
    game.resolve_top().unwrap();
    let clue = clue_draw(&game, One);
    game.resolve_top().unwrap();
    game.activate_board_ability(clue).unwrap();
    game.resolve_stack().unwrap();
    assert_eq!(game.player(One).hand[0].name, "Island");
    assert_eq!(
        game.player(One)
            .battlefield
            .iter()
            .filter(|body| body.tapped)
            .count(),
        1
    );
    println!(
        "TRACE activation-cost|discounted-clue|{}|{}",
        game.player(One).hand.len(),
        game.stack_size()
    );
}

#[test]
fn discounts_with_different_floors_apply_in_battlefield_order() {
    for (free, board) in [
        (false, ["Mutagen Man, Living Ooze", "Forensic Gadgeteer"]),
        (true, ["Forensic Gadgeteer", "Mutagen Man, Living Ooze"]),
    ] {
        let mut game = game(player(&board, &["Ornithopter"]), player(&[], &[]));
        game.cast_main(0, Target::None).unwrap();
        game.resolve_stack().unwrap();
        let clue = clue_draw(&game, One);
        let paid = game.activate_board_ability(clue).is_ok();
        assert_eq!(paid, free);
        if paid {
            game.resolve_stack().unwrap();
            assert_eq!(game.player(One).hand.len(), 1);
        }
        println!("TRACE activation-cost|mixed-floors-{free}|{paid}");
    }
}

#[test]
fn cast_triggers_with_a_mana_value_limit_count_the_x_on_the_stack() {
    for x in [1, 2] {
        let mut game = game(
            player(
                &["Bygone Bishop", "Forest", "Forest", "Forest", "Forest"],
                &["Walking Ballista"],
            ),
            player(&[], &[]),
        );
        game.cast_from_x(CastFrom::Hand(0), Target::None, x)
            .unwrap();
        assert_eq!(game.stack_size(), if x == 1 { 2 } else { 1 });
        game.resolve_stack().unwrap();
        let clue = game
            .player(One)
            .battlefield
            .iter()
            .any(|b| b.card.has_type("Clue"));
        assert_eq!(clue, x == 1);
        println!("TRACE activation-cost|investigate-stack-x-{x}|{clue}");
    }
}

#[test]
fn the_ai_enchants_grim_monolith_and_uses_its_discount_to_finish() {
    let a = player(
        &["Grim Monolith", "Ornithopter", "Island", "Island"],
        &["Power Artifact", "Walking Ballista"],
    );
    let mut b = player(&[], &[]);
    b.life = 4;
    let mut game = game(a, b);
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
#[ignore = "timed reference comparison"]
fn activation_cost_benchmark() {
    for batch in 0..9 {
        let mut game = game(
            player(&["Grim Monolith", "Island", "Island"], &["Power Artifact"]),
            player(&[], &[]),
        );
        let rock = reference(&game, One, "Grim Monolith");
        cast_aura(&mut game, rock);
        let start = std::time::Instant::now();
        for _ in 0..100 {
            game.activate_mana(One, rock.id, Color::Colorless, None)
                .unwrap();
            game.activate_board_ability(Play {
                source: rock,
                targets: Targets::All,
                ability: 0,
            })
            .unwrap();
            game.resolve_top().unwrap();
        }
        let elapsed = start.elapsed().as_nanos();
        let player = game.player(One);
        assert_eq!(player.mana_pool.len(), 100);
        assert!(
            player
                .mana_pool
                .iter()
                .all(|&m| m == 1 << Color::Colorless as u8)
        );
        assert!(
            !player
                .battlefield
                .iter()
                .find(|b| b.id == rock.id)
                .unwrap()
                .tapped
        );
        assert_eq!(game.stack_size(), 0);
        if batch >= 2 {
            println!("BENCH {elapsed}");
        }
    }
}
