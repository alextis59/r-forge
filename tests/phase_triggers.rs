use forge_native::{
    catalog::Catalog,
    duel::parse_card,
    game::{
        Card, Destination, Effect, Game, GameLogEntry, GameLogVerbosity, InPlay, LibraryChoice,
        Outcome, Phase, Player, Seat,
        Seat::{One, Two},
        StatCounter, Target,
        card_identity::PlayerZone,
        depths::PermanentRef,
        library_play::{Cast, Choice as PlayChoice, SpellFace},
        phase_trigger::PeekChoice,
        rule_counters::{Kind as RuleCounter, Replacement as RuleReplacement},
        split_card::Half,
        vault::Action as VaultAction,
    },
    mana::Color,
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

fn player_with_board(board: &[&str]) -> Player<'static> {
    let mut player = Player::default();
    for &name in board {
        player.put_in_play(card(name));
    }
    player.library = ["Mountain", "Plains"].map(card).to_vec();
    player
}

fn fixture(own_board: &[&str], other_board: &[&str]) -> Game<'static> {
    Game::new([own_board, other_board].map(player_with_board))
}

fn find<'g>(game: &'g Game<'static>, seat: Seat, name: &str) -> &'g InPlay<'static> {
    game.player(seat)
        .battlefield
        .iter()
        .find(|body| body.card.name == name)
        .unwrap_or_else(|| panic!("missing {name}"))
}

fn trace(game: &Game, scenario: &str, step: &str) {
    let player = game.player(One);
    let mut countered = player
        .battlefield
        .iter()
        .filter(|body| body.plus_one_counters != 0)
        .map(|body| format!("{}={}", body.card.name, body.plus_one_counters))
        .collect::<Vec<_>>();
    countered.sort_unstable();
    let mut hand = player.hand.iter().map(|card| card.name).collect::<Vec<_>>();
    hand.sort_unstable();
    println!(
        "TRACE phase-trigger|{scenario}|{step}|{}|{}|{}|{}|{}|{}",
        game.stack_size(),
        player.life,
        game.player(Two).life,
        countered.join(","),
        hand.join(","),
        player.library.last().map_or("-", |card| card.name),
    );
}

fn production_trace(g: &Game, scenario: &str, step: &str) {
    let battlefield = &g.player(One).battlefield;
    let artifacts = battlefield
        .iter()
        .filter(|b| b.card.has_type("Artifact"))
        .count();
    let mut tokens = battlefield
        .iter()
        .filter(|b| b.card.is_token)
        .map(|b| b.card.display_name())
        .collect::<Vec<_>>();
    tokens.sort_unstable();
    let aura = battlefield
        .iter()
        .any(|b| b.card.name == "Mechanized Production");
    println!(
        "TRACE phase-trigger|mechanized-{scenario}|{step}|{}|{}|{}|{}|{}",
        g.stack_size(),
        artifacts,
        tokens.join(","),
        aura,
        g.outcome == Outcome::Win(One)
    );
}

#[test]
fn mechanized_production_copies_then_checks_the_largest_controlled_name_group() {
    for (scenario, copies, won) in [
        ("basic", 1, false),
        ("seven", 1, true),
        ("doubled", 2, true),
        ("mixed", 1, false),
        ("other-name", 1, true),
        ("opponent-name", 1, false),
        ("aura-left", 1, false),
        ("host-left", 0, false),
        ("host-left-win", 0, true),
        ("both-left", 0, false),
        ("host-phased", 1, false),
    ] {
        let mut p = player_with_board(&["Island", "Island", "Island", "Island", "Sol Ring"]);
        let mut q = player_with_board(&[]);
        match scenario {
            "seven" => (0..6).for_each(|_| p.put_in_play(card("Sol Ring"))),
            "doubled" => {
                (0..5).for_each(|_| p.put_in_play(card("Sol Ring")));
                p.put_in_play(card("Anointed Procession"));
            }
            "mixed" => {
                (0..4).for_each(|_| p.put_in_play(card("Memnite")));
                (0..3).for_each(|_| p.put_in_play(card("Ornithopter")));
            }
            "other-name" | "host-left-win" => (0..8).for_each(|_| p.put_in_play(card("Memnite"))),
            "opponent-name" => (0..8).for_each(|_| q.put_in_play(card("Memnite"))),
            "both-left" => {
                let mut sweep = Card::plain("Artifact and enchantment sweep");
                sweep.types = "Instant";
                sweep.spell = [Effect::DestroyAllPermanents {
                    kinds: "Artifact,Enchantment",
                    no_regeneration: false,
                }]
                .into();
                q.hand.push(sweep);
            }
            _ => {}
        }
        p.hand.push(card("Mechanized Production"));
        let mut g = Game::new([p, q]);
        g.phase = Phase::Main1;
        let host = PermanentRef {
            controller: One,
            id: find(&g, One, "Sol Ring").id,
        };
        g.cast_main(0, host.target()).unwrap();
        g.resolve_stack().unwrap();
        let aura = find(&g, One, "Mechanized Production").id;
        g.phase = Phase::End;
        g.advance().unwrap();
        g.phase = Phase::End;
        g.advance().unwrap();
        assert_eq!(g.active, One);
        assert_eq!(g.stack_size(), 1);
        production_trace(&g, scenario, "announced");
        match scenario {
            "aura-left" => g
                .move_from_battlefield(One, aura, Destination::Hand)
                .unwrap(),
            "host-left" | "host-left-win" => {
                g.move_from_battlefield(One, host.id, Destination::Hand)
                    .unwrap();
            }
            "both-left" => g.cast_without_paying(Two, 0, Target::None).unwrap(),
            "host-phased" => g.phase_out(host).unwrap(),
            _ => {}
        }
        g.resolve_stack().unwrap();
        assert_eq!(g.outcome == Outcome::Win(One), won, "{scenario}");
        assert_eq!(
            g.player(One)
                .battlefield
                .iter()
                .filter(|b| b.card.is_token && b.card.name == "Sol Ring")
                .count(),
            copies,
            "{scenario}"
        );
        production_trace(&g, scenario, "resolved");
        if scenario == "basic" {
            g.phase = Phase::Main2;
            g.advance().unwrap();
            g.resolve_stack().unwrap();
            let token = g
                .player(One)
                .battlefield
                .iter()
                .find(|b| b.card.is_token)
                .unwrap();
            assert!(!token.has_haste());
            production_trace(&g, scenario, "end");
        }
    }
}

#[test]
fn mechanized_production_can_enchant_only_an_artifact_its_caster_controls() {
    let mut g = fixture(
        &["Island", "Island", "Island", "Island", "Sol Ring"],
        &["Sol Ring"],
    );
    g.phase = Phase::Main1;
    g.add_card_to_zone(One, PlayerZone::Hand, card("Mechanized Production"));
    let other = PermanentRef {
        controller: Two,
        id: find(&g, Two, "Sol Ring").id,
    };
    let island = PermanentRef {
        controller: One,
        id: find(&g, One, "Island").id,
    };
    for target in [other, island] {
        assert!(g.cast_main(0, target.target()).is_err());
        assert_eq!(g.stack_size(), 0);
        assert!(g.player(One).battlefield.iter().all(|b| !b.tapped));
    }
}

fn vault_trace(game: &Game, scenario: &str, step: &str) {
    let player = game.player(One);
    let tapped = player
        .battlefield
        .iter()
        .find(|b| b.card.name == "Mana Vault")
        .map_or("-", |b| if b.tapped { "true" } else { "false" });
    let tapped_lands = player
        .battlefield
        .iter()
        .filter(|b| b.card.is_land() && b.tapped)
        .count();
    println!(
        "TRACE phase-trigger|mana-vault-{scenario}|{step}|{}|{}|{tapped}|{tapped_lands}",
        game.stack_size(),
        player.life
    );
}

#[test]
fn mana_vault_rechecks_tap_state_at_draw_and_pays_at_upkeep() {
    for (scenario, lands, tapped, life) in [
        ("pay", 4, true, 20),
        ("decline", 4, true, 19),
        ("unaffordable", 3, true, 19),
        ("untapped", 4, false, 20),
        ("leave-upkeep", 4, true, 20),
        ("leave-draw", 4, true, 19),
        ("phase-draw", 4, true, 20),
        ("untap-draw", 4, true, 20),
        ("stun", 4, true, 19),
    ] {
        let mut player = player_with_board(&["Mana Vault", "Voltaic Key"]);
        player.battlefield[0].tapped = tapped;
        for _ in 0..lands {
            player.put_in_play(card("Wastes"));
        }
        let mut g = Game::new([player, player_with_board(&[])]);
        g.turn = 2;
        let vault = PermanentRef {
            controller: One,
            id: find(&g, One, "Mana Vault").id,
        };
        let key = PermanentRef {
            controller: One,
            id: find(&g, One, "Voltaic Key").id,
        };
        if scenario == "stun" {
            g.add_scenario_rule_counter(vault, RuleCounter::Stun)
                .unwrap();
        }
        assert_eq!(g.stack_size(), 1);
        vault_trace(&g, scenario, "upkeep");
        if scenario == "leave-upkeep" {
            g.move_from_battlefield(One, vault.id, Destination::Hand)
                .unwrap();
        }
        match scenario {
            "decline" | "leave-draw" | "phase-draw" | "untap-draw" => {
                g.resolve_optional_permanent_trigger(false).unwrap();
            }
            "unaffordable" => {
                assert!(g.resolve_optional_permanent_trigger(true).is_err());
                assert_eq!(g.stack_size(), 1);
                assert!(
                    g.player(One)
                        .battlefield
                        .iter()
                        .filter(|b| b.card.is_land())
                        .all(|b| !b.tapped)
                );
                g.resolve_top().unwrap();
            }
            _ => g.resolve_top().unwrap(),
        }
        if scenario == "stun" {
            assert!(
                !find(&g, One, "Mana Vault").has_rule_counter_replacement(RuleReplacement::Untap)
            );
        }
        vault_trace(&g, scenario, "settled");
        g.advance().unwrap();
        assert_eq!(g.phase, Phase::Draw);
        vault_trace(&g, scenario, "draw");
        if scenario == "leave-draw" {
            g.move_from_battlefield(One, vault.id, Destination::Hand)
                .unwrap();
        }
        if scenario == "phase-draw" {
            g.phase_out(vault).unwrap();
        }
        if scenario == "untap-draw" {
            g.activate_vault_action(key, VaultAction::Untap(vault))
                .unwrap();
        }
        g.resolve_stack().unwrap();
        assert_eq!(g.player(One).life, life);
        vault_trace(&g, scenario, "finished");
    }
}

#[test]
fn mana_vault_adds_three_colorless_and_stays_tapped_during_untap() {
    let mut g = fixture(&["Mana Vault", "Wastes"], &[]);
    let id = find(&g, One, "Mana Vault").id;
    g.resolve_optional_permanent_trigger(false).unwrap();
    g.activate_mana(One, id, Color::Colorless, None).unwrap();
    assert_eq!(
        g.player(One).mana_pool,
        vec![1 << Color::Colorless as u8; 3]
    );
    g.phase = Phase::End;
    g.advance().unwrap();
    assert_eq!(g.active, Two);
    assert_eq!(g.stack_size(), 0);
    g.phase = Phase::End;
    g.advance().unwrap();
    assert_eq!(g.active, One);
    assert_eq!(g.phase, Phase::Upkeep);
    assert!(g.player(One).mana_pool.is_empty());
    assert!(find(&g, One, "Mana Vault").tapped);
    assert_eq!(g.stack_size(), 1);
}

#[test]
fn mana_vault_can_supply_its_own_payment_and_its_damage_can_be_prevented() {
    let mut g = fixture(&["Mana Vault", "Wastes"], &[]);
    g.resolve_optional_permanent_trigger(true).unwrap();
    assert!(find(&g, One, "Wastes").tapped);
    assert!(!find(&g, One, "Mana Vault").tapped);

    let mut g = fixture(&["Mana Vault", "Plains"], &[]);
    let id = find(&g, One, "Mana Vault").id;
    g.turn = 2;
    g.resolve_optional_permanent_trigger(false).unwrap();
    g.activate_mana(One, id, Color::Colorless, None).unwrap();
    g.advance().unwrap();
    assert_eq!(g.stack_size(), 1);
    let salve = card("Healing Salve");
    let mode = salve
        .modal
        .as_ref()
        .unwrap()
        .modes
        .iter()
        .position(|m| m.description.starts_with("Prevent"))
        .unwrap();
    let hand = g.player(One).hand.len();
    g.add_card_to_zone(One, PlayerZone::Hand, salve);
    g.cast_modal(
        One,
        forge_native::game::CastFrom::Hand(hand),
        &[forge_native::game::modal::ModeChoice::targeted(
            mode,
            One.into(),
        )],
    )
    .unwrap();
    g.resolve_stack().unwrap();
    assert_eq!(g.player(One).life, 20);
}

#[test]
fn kinship_separates_the_private_look_from_the_public_reveal() {
    for (mode, top) in [
        ("pass-trigger", "Hill Giant"),
        ("pass-reveal", "Hill Giant"),
        ("ineligible", "Giant Spider"),
        ("reveal", "Hill Giant"),
        ("source-left", "Hill Giant"),
        ("changeling", "Universal Automaton"),
    ] {
        let mut own = player_with_board(&["Wandering Graybeard"]);
        own.library[1] = card(top);
        let mut game = Game::new([own, player_with_board(&[])]);
        let scenario = format!("kinship-{mode}");
        assert_eq!(game.stack_size(), 1);
        assert!(game.known_library_top(One, One).is_none());
        trace(&game, &scenario, "announced");
        if mode == "source-left" {
            let id = find(&game, One, "Wandering Graybeard").id;
            game.move_from_battlefield(One, id, Destination::Graveyard)
                .unwrap();
        }
        if mode == "pass-trigger" {
            game.resolve_optional_permanent_trigger(false).unwrap();
        } else {
            assert!(game.resolve_peek_with(Two, |_| unreachable!()).is_err());
            game.resolve_peek_with(One, |peeked| {
                assert_eq!(peeked.name, top);
                mode != "pass-reveal"
            })
            .unwrap();
        }
        let viewed = game.known_library_top(One, One).map(|c| c.name);
        let public = game.known_library_top(One, Two).map(|c| c.name);
        let revealed = matches!(mode, "reveal" | "source-left" | "changeling");
        assert_eq!(viewed, (mode != "pass-trigger").then_some(top));
        assert_eq!(public, revealed.then_some(top));
        assert_eq!(game.player(One).life, if revealed { 24 } else { 20 });
        trace(&game, &scenario, "resolved");
        println!(
            "TRACE phase-trigger|{scenario}|visibility|{}|{}",
            viewed.unwrap_or("-"),
            public.unwrap_or("-")
        );
    }
}

#[test]
fn kinship_reveal_follows_the_scripted_effect_chain() {
    let mut own = player_with_board(&["Winnower Patrol"]);
    own.library[1] = card("Llanowar Elves");
    let mut game = Game::new([own, player_with_board(&[])]);
    game.resolve_peek_reveal(true).unwrap();
    assert_eq!(find(&game, One, "Winnower Patrol").plus_one_counters, 1);
    trace(&game, "kinship-winnower", "resolved");

    let mut own = player_with_board(&["Pyroclast Consul", "Grizzly Bears"]);
    own.library[1] = card("Spark Elemental");
    let mut game = Game::new([
        own,
        player_with_board(&["Rumbling Baloth", "Grizzly Bears"]),
    ]);
    game.resolve_peek_reveal(true).unwrap();
    let damage = [("Pyroclast Consul", One), ("Rumbling Baloth", Two)]
        .map(|(name, seat)| find(&game, seat, name).marked_damage());
    let deaths = [One, Two].map(|seat| {
        game.player(seat)
            .graveyard
            .iter()
            .filter(|card| card.name == "Grizzly Bears")
            .count()
    });
    assert_eq!(damage, [2, 2]);
    assert_eq!(deaths, [1, 1]);
    println!(
        "TRACE phase-trigger|kinship-consul|{}|{}|{}|{}",
        damage[0], damage[1], deaths[0], deaths[1]
    );

    for reveal in [false, true] {
        let mut own = player_with_board(&["Sensation Gorger"]);
        let mut other = player_with_board(&[]);
        own.library = ["Mountain", "Plains", "Island", "Forest", "Goblin Piker"]
            .map(card)
            .to_vec();
        other.library = ["Plains", "Mountain", "Island", "Forest", "Swamp"]
            .map(card)
            .to_vec();
        own.hand = vec![card("Rumbling Baloth")];
        other.hand = vec![card("Grizzly Bears")];
        let mut game = Game::new([own, other]);
        game.resolve_peek_reveal(reveal).unwrap();
        let hands = [One, Two].map(|seat| game.player(seat).hand.len());
        let graveyards = [One, Two].map(|seat| game.player(seat).graveyard.len());
        assert_eq!(hands, if reveal { [4; 2] } else { [1; 2] });
        assert_eq!(graveyards, if reveal { [1; 2] } else { [0; 2] });
        trace(&game, &format!("kinship-gorger-{reveal}"), "resolved");
        println!(
            "TRACE phase-trigger|kinship-gorger-{reveal}|counts|{}|{}|{}|{}",
            hands[0], hands[1], graveyards[0], graveyards[1]
        );
    }
}

#[test]
fn each_opponent_chooses_their_discard_after_the_kinship_reveal() {
    for reveal in [false, true] {
        let mut own = player_with_board(&["Squeaking Pie Grubfellows"]);
        let mut other = player_with_board(&[]);
        own.library[1] = card("Goblin Piker");
        other.hand = ["Forest", "Grizzly Bears"].map(card).to_vec();
        let mut game = Game::new([own, other]);
        if reveal {
            assert!(
                game.resolve_phase_discards(Some((One, true)), |_, _, _| vec![2])
                    .is_err()
            );
            assert_eq!(game.stack_size(), 1);
            assert!(game.known_library_top(One, Two).is_none());
            assert_eq!(game.player(Two).hand.len(), 2);
        }
        let called = std::cell::Cell::new(false);
        game.resolve_phase_discards(Some((One, reveal)), |seat, hand, count| {
            assert_eq!(seat, Two);
            assert_eq!(count, 1);
            assert_eq!(hand[0].name, "Forest");
            called.set(true);
            vec![0]
        })
        .unwrap();
        assert_eq!(called.get(), reveal);
        let opponent = game.player(Two);
        let discarded = opponent.graveyard.first().map_or("-", |card| card.name);
        assert_eq!(discarded, if reveal { "Forest" } else { "-" });
        assert_eq!(opponent.hand.len(), if reveal { 1 } else { 2 });
        println!(
            "TRACE phase-trigger|kinship-grubfellows-{reveal}|{discarded}|{}",
            opponent.hand.len()
        );
    }
}

#[test]
fn kinship_reveal_can_create_a_wolf() {
    let mut own = player_with_board(&["Wolf-Skull Shaman"]);
    own.library[1] = card("Elvish Visionary");
    let mut game = Game::new([own, player_with_board(&[])]);
    game.resolve_peek_reveal(true).unwrap();
    let wolf = find(&game, One, "Wolf Token");
    assert!(wolf.card.is_token && wolf.card.has_type("Wolf"));
    let (power, toughness) = wolf.signed_power_toughness().unwrap();
    assert_eq!((power, toughness), (2, 2));
    println!("TRACE phase-trigger|kinship-wolf|{power}|{toughness}");
}

#[test]
fn consul_ai_checks_casualties_at_the_look_and_reveal_prompts() {
    for (mode, own, other, expected) in [
        ("own", Some("Grizzly Bears"), None, (false, false, 0, 0)),
        ("enemy", None, Some("Grizzly Bears"), (true, true, 0, 1)),
        (
            "even",
            Some("Grizzly Bears"),
            Some("Grizzly Bears"),
            (true, true, 1, 1),
        ),
        (
            "better-enemy",
            Some("Llanowar Elves"),
            Some("Grizzly Bears"),
            (true, true, 1, 1),
        ),
        (
            "protection",
            Some("Silver Knight"),
            Some("Darksteel Myr"),
            (true, true, 0, 0),
        ),
        ("no-casualties", None, None, (true, true, 0, 0)),
        (
            "forced-look",
            Some("Grizzly Bears"),
            None,
            (true, false, 0, 0),
        ),
    ] {
        let mut own_board = vec!["Pyroclast Consul"];
        own_board.extend(own);
        let other_board = other.into_iter().collect::<Vec<_>>();
        let mut own = player_with_board(&own_board);
        own.library[1] = card("Spark Elemental");
        let mut game = Game::new([own, player_with_board(&other_board)]);
        if mode == "forced-look" {
            game.resolve_optional_permanent_trigger(true).unwrap();
        } else {
            game.resolve_top().unwrap();
        }
        let peeked = [One, Two].map(|viewer| {
            game.known_library_top(One, viewer)
                .map_or("-", |card| card.name)
        });
        let deaths = [One, Two].map(|seat| game.player(seat).graveyard.len());
        let marked = find(&game, One, "Pyroclast Consul").marked_damage();
        assert_eq!(
            (peeked[0] != "-", peeked[1] != "-", deaths[0], deaths[1]),
            expected,
            "{mode}"
        );
        assert_eq!(marked, if expected.1 { 2 } else { 0 });
        println!(
            "TRACE phase-trigger|consul-ai-{mode}|{}|{}|{}|{}|{marked}",
            peeked[0], peeked[1], deaths[0], deaths[1]
        );
    }
}

#[test]
fn gorger_ai_treats_the_linked_draw_as_mandatory_while_the_source_is_in_play() {
    for (library_size, leave_play) in [(3, false), (5, false), (8, false), (3, true), (8, true)] {
        let mut own = player_with_board(&["Sensation Gorger"]);
        own.library = vec![card("Forest"); library_size];
        *own.library.last_mut().unwrap() = card("Goblin Piker");
        let mut other = player_with_board(&[]);
        other.library = ["Plains", "Mountain", "Island", "Forest", "Swamp"]
            .map(card)
            .to_vec();
        let mut game = Game::new([own, other]);
        if leave_play {
            let id = find(&game, One, "Sensation Gorger").id;
            game.move_from_battlefield(One, id, Destination::Graveyard)
                .unwrap();
        }
        game.resolve_top().unwrap();
        let hands = [One, Two].map(|seat| game.player(seat).hand.len());
        assert_eq!(
            hands,
            if leave_play && library_size == 3 {
                [0, 0]
            } else {
                [library_size.min(4), 4]
            }
        );
        let seen = game.game_log(GameLogVerbosity::Medium).any(|event| {
            matches!(
                event, GameLogEntry::Revealed { player: One, name } if name == "Goblin Piker"
            )
        });
        let known = game.known_library_top(One, One).is_some();
        let private = if known || seen { "Goblin Piker" } else { "-" };
        let public = if seen { "Goblin Piker" } else { "-" };
        let variant = if leave_play { "left" } else { "in-play" };
        println!(
            "TRACE phase-trigger|gorger-ai-{library_size}-{variant}|{private}|{public}|{}|{}",
            hands[0], hands[1]
        );
    }
}

#[test]
fn each_player_discards_their_hand_at_the_end_step() {
    let mut own = player_with_board(&["Sire of Insanity"]);
    let mut other = player_with_board(&[]);
    own.hand = ["Forest", "Mountain"].map(card).to_vec();
    other.hand = vec![card("Grizzly Bears")];
    let mut game = Game::new([own, other]);
    game.phase = Phase::Main2;
    game.advance().unwrap();
    assert_eq!(game.stack_size(), 1);
    game.resolve_top().unwrap();
    let hands = [One, Two].map(|seat| game.player(seat).hand.len());
    let discarded = [One, Two].map(|seat| game.player(seat).graveyard.len());
    assert_eq!(hands, [0, 0]);
    assert_eq!(discarded, [2, 1]);
    println!(
        "TRACE phase-trigger|sire-of-insanity|{}|{}|{}|{}",
        hands[0], hands[1], discarded[0], discarded[1]
    );
}

#[test]
fn each_player_can_choose_one_card_to_discard_at_upkeep() {
    let mut own = player_with_board(&["Cunning Lethemancer"]);
    let mut other = player_with_board(&[]);
    own.hand = ["Forest", "Mountain"].map(card).to_vec();
    other.hand = ["Grizzly Bears", "Plains"].map(card).to_vec();
    let mut game = Game::new([own, other]);
    game.resolve_phase_discards(None, |_, hand, count| {
        assert_eq!((hand.len(), count), (2, 1));
        vec![0]
    })
    .unwrap();
    let discarded = [One, Two].map(|seat| game.player(seat).graveyard[0].name);
    assert_eq!(discarded, ["Forest", "Grizzly Bears"]);
    println!(
        "TRACE phase-trigger|cunning-lethemancer|{}|{}",
        discarded[0], discarded[1]
    );
}

#[test]
fn heralds_horn_reveals_only_a_creature_of_the_chosen_type() {
    for (mode, top, accept) in [
        ("reveal", "Hill Giant", true),
        ("decline", "Hill Giant", false),
        ("ineligible", "Giant Spider", true),
    ] {
        let mut own = player_with_board(&["Herald's Horn"]);
        own.library[1] = card(top);
        own.hand = vec![card("Hill Giant"); 3];
        let mut game = Game::new([own, player_with_board(&[])]);
        assert_eq!(
            find(&game, One, "Herald's Horn").chosen_creature_type(),
            Some("Giant")
        );
        game.resolve_peek_reveal(accept).unwrap();
        let hand = &game.player(One).hand;
        if mode == "reveal" {
            assert_eq!(hand.len(), 4);
            assert_eq!(hand.last().unwrap().name, top);
            assert_eq!(hand.last().unwrap().seen_in_hand_by, Some((Two, game.turn)));
        } else {
            assert_eq!(hand.len(), 3);
            assert_eq!(game.known_library_top(One, One).unwrap().name, top);
        }
        assert!(game.known_library_top(One, Two).is_none());
        trace(&game, &format!("heralds-horn-{mode}"), "resolved");
    }
}

#[test]
fn cabaretti_ascendancy_can_take_bottom_or_leave_the_peeked_card() {
    for (mode, top, reveal, move_card, expected_top, taken) in [
        ("creature", "Grizzly Bears", true, false, "Mountain", true),
        (
            "planeswalker",
            "Jace Beleren",
            true,
            false,
            "Mountain",
            true,
        ),
        (
            "bottom-after-decline",
            "Grizzly Bears",
            false,
            true,
            "Mountain",
            false,
        ),
        ("bottom-ineligible", "Forest", true, true, "Mountain", false),
        ("leave-ineligible", "Forest", false, false, "Forest", false),
        (
            "leave-after-decline",
            "Grizzly Bears",
            false,
            false,
            "Grizzly Bears",
            false,
        ),
    ] {
        let mut own = player_with_board(&["Cabaretti Ascendancy"]);
        own.library[1] = card(top);
        let mut game = Game::new([own, player_with_board(&[])]);
        let peeked = game.player(One).library.last().unwrap();
        let identity = (peeked.game_id, peeked.zone_changes);
        assert!(game.resolve_phase_peek(Two, |_| unreachable!()).is_err());
        game.resolve_phase_peek(One, |peeked| {
            assert_eq!(peeked.name, top);
            PeekChoice {
                reveal: Some(reveal),
                move_card: Some(move_card),
            }
        })
        .unwrap();
        let player = game.player(One);
        assert_eq!(player.hand.len(), usize::from(taken));
        assert_eq!(player.library.last().unwrap().name, expected_top);
        if taken {
            assert_eq!(player.hand[0].name, top);
            assert_eq!(player.hand[0].seen_in_hand_by, Some((Two, game.turn)));
        } else if move_card {
            let bottom = &player.library[0];
            assert_eq!(bottom.name, top);
            assert_eq!((bottom.game_id, bottom.zone_changes), identity);
            assert!(player.public_library_bottom().is_empty());
        }
        let order = player
            .library
            .iter()
            .rev()
            .map(|c| c.name)
            .collect::<Vec<_>>()
            .join(",");
        println!(
            "TRACE phase-trigger|cabaretti-{mode}|{order}|{}",
            player.hand.len()
        );
    }
}

#[test]
fn into_the_wilds_puts_the_privately_viewed_land_onto_the_battlefield() {
    for (mode, name, yes) in [
        ("land", "Forest", true),
        ("decline", "Forest", false),
        ("nonland", "Grizzly Bears", true),
    ] {
        let mut own = player_with_board(&["Into the Wilds", "Kazandu Nectarpot"]);
        own.library[1] = card(name);
        let mut game = Game::new([own, player_with_board(&[])]);
        game.resolve_phase_peek(One, |top| {
            assert_eq!(top.name, name);
            PeekChoice {
                reveal: None,
                move_card: Some(yes),
            }
        })
        .unwrap();
        game.resolve_stack().unwrap();
        let player = game.player(One);
        let landed = usize::from(mode == "land");
        assert_eq!(
            player
                .battlefield
                .iter()
                .filter(|b| b.card.is_land())
                .count(),
            landed
        );
        assert_eq!(player.life, 20 + landed as i32);
        assert!(game.known_library_top(One, Two).is_none());
        assert_eq!(
            game.known_library_top(One, One).map(|c| c.name),
            (landed == 0).then_some(name)
        );
        game.phase = Phase::Main1;
        assert!(game.can_play_land());
        trace(&game, &format!("into-the-wilds-{mode}"), "resolved");
    }
}

#[test]
fn gathering_stone_has_the_same_choices_on_entry_and_upkeep() {
    for entry in [true, false] {
        for (mode, top, reveal, move_card, hand, grave) in [
            ("take", "Hill Giant", true, false, 4, 0),
            ("mill-match", "Hill Giant", false, true, 3, 1),
            ("mill-miss", "Forest", true, true, 3, 1),
            ("leave", "Hill Giant", false, false, 3, 0),
        ] {
            let board: &[&str] = if entry { &[] } else { &["Gathering Stone"] };
            let mut own = player_with_board(board);
            own.library[1] = card(top);
            own.hand = vec![card("Hill Giant"); 3];
            let mut game = Game::new([own, player_with_board(&[])]);
            if entry {
                game.phase = Phase::Main1;
                let i = game.player(One).hand.len();
                game.add_card_to_zone(One, PlayerZone::Hand, card("Gathering Stone"));
                game.put_from_hand_onto_battlefield(One, i).unwrap();
            }
            assert_eq!(
                find(&game, One, "Gathering Stone").chosen_creature_type(),
                Some("Giant")
            );
            assert_eq!(game.stack_size(), 1);
            game.resolve_phase_peek(One, |card| {
                assert_eq!(card.name, top);
                PeekChoice {
                    reveal: Some(reveal),
                    move_card: Some(move_card),
                }
            })
            .unwrap();
            let player = game.player(One);
            assert_eq!((player.hand.len(), player.graveyard.len()), (hand, grave));
            let discarded = player.graveyard.first().map_or("-", |c| c.name);
            assert_eq!(discarded, if grave > 0 { top } else { "-" });
            let timing = if entry { "entry" } else { "upkeep" };
            let scenario = format!("gathering-stone-{timing}-{mode}");
            trace(&game, &scenario, "resolved");
            println!("TRACE phase-trigger|{scenario}|graveyard|{discarded}");
        }
    }
}

fn top_cast_checkpoint(game: &Game, scenario: &str, step: &str) {
    let player = game.player(One);
    let names = |cards: &[Card]| {
        let mut names = cards.iter().map(Card::display_name).collect::<Vec<_>>();
        names.sort_unstable();
        names.join(",")
    };
    let stack = game
        .stack_cards()
        .map(Card::display_name)
        .collect::<Vec<_>>()
        .join(",");
    let top = player.library.last().map_or("-", Card::display_name);
    let seen = game
        .known_library_top(One, Two)
        .map_or("-", Card::display_name);
    println!(
        "TRACE phase-trigger|{scenario}|{step}|{stack}|{top}|{seen}|{}|{}|{}",
        names(&player.hand),
        names(&player.graveyard),
        game.player(Two).life,
    );
}

#[test]
fn galvanoth_casts_eligible_spells_during_upkeep_and_pays_additional_costs() {
    for (mode, top) in [
        ("bolt", "Lightning Bolt"),
        ("ice", "Fire // Ice"),
        ("discard", "Tormenting Voice"),
        ("no-mana-cost", "Ancestral Vision"),
        ("unaffordable", "Tormenting Voice"),
        ("tax-paid", "Lightning Bolt"),
        ("tax-unpaid", "Lightning Bolt"),
        ("decline", "Lightning Bolt"),
        ("blocked", "Lightning Bolt"),
        ("nonspell", "Grizzly Bears"),
    ] {
        let mut own = player_with_board(&["Galvanoth"]);
        own.library = ["Mountain", "Plains", "Forest", "Island", top]
            .map(card)
            .to_vec();
        if mode == "discard" {
            own.hand = vec![card("Swamp")];
        }
        if mode == "tax-paid" {
            own.put_in_play(card("Wastes"));
        }
        let other: &[_] = match mode {
            "blocked" => &["Drannith Magistrate"],
            "ice" => &["Grizzly Bears"],
            "tax-paid" | "tax-unpaid" => &["Thorn of Amethyst"],
            _ => &[],
        };
        let mut game = Game::new([own, player_with_board(other)]);
        let peeked_id = game.player(One).library.last().unwrap().game_id;
        if mode == "bolt" {
            assert!(
                game.resolve_phase_library_play(One, |_| (
                    PeekChoice::default(),
                    PlayChoice::Spell(Cast::default())
                ))
                .is_err()
            );
            assert_eq!(game.stack_size(), 1);
            assert_eq!(game.player(One).library.last().unwrap().game_id, peeked_id);
            assert!(game.known_library_top(One, One).is_none());
        }
        if matches!(mode, "unaffordable" | "blocked" | "tax-unpaid") {
            game.resolve_top().unwrap();
        } else {
            let cast = match mode {
                "decline" => PlayChoice::Decline,
                "discard" => PlayChoice::Spell(Cast {
                    discards: Some(&[0]),
                    ..Default::default()
                }),
                "ice" => PlayChoice::Spell(Cast {
                    face: SpellFace::Split(Half::Right),
                    target: Target::Creature {
                        controller: Two,
                        id: find(&game, Two, "Grizzly Bears").id,
                    },
                    ..Default::default()
                }),
                "no-mana-cost" => PlayChoice::Spell(Cast {
                    target: Target::Player(One),
                    ..Default::default()
                }),
                _ => PlayChoice::Spell(Cast {
                    target: Target::Player(Two),
                    ..Default::default()
                }),
            };
            game.resolve_phase_library_play(One, |c| {
                assert_eq!(c.game_id, peeked_id);
                (PeekChoice::default(), cast)
            })
            .unwrap();
        }
        let casted = matches!(
            mode,
            "bolt" | "ice" | "discard" | "tax-paid" | "no-mana-cost"
        );
        assert_eq!(game.stack_size(), usize::from(casted), "{mode}");
        assert!(game.known_library_top(One, Two).is_none());
        if let Some(spell) = game.stack_cards().next() {
            assert_eq!(spell.game_id, peeked_id);
            assert_eq!(spell.name, if mode == "ice" { "Ice" } else { top });
            if mode == "tax-paid" {
                assert!(find(&game, One, "Wastes").tapped);
                assert_ne!(spell.cast_mana, Default::default());
            } else {
                assert_eq!(spell.cast_mana, Default::default());
            }
            assert_eq!(spell.x_paid, 0);
        }
        let scenario = format!("galvanoth-{mode}");
        top_cast_checkpoint(&game, &scenario, "cast");
        game.resolve_stack().unwrap();
        let hand = &game.player(One).hand;
        if mode == "discard" {
            assert_eq!(
                hand.iter().map(|c| c.name).collect::<Vec<_>>(),
                ["Island", "Forest"]
            );
            assert!(game.player(One).graveyard.iter().any(|c| c.name == "Swamp"));
        }
        if mode == "ice" {
            assert!(find(&game, Two, "Grizzly Bears").tapped);
            assert_eq!(hand[0].name, "Island");
        }
        if mode == "no-mana-cost" {
            assert_eq!(hand.len(), 3);
        }
        assert_eq!(
            game.player(Two).life,
            if matches!(mode, "bolt" | "tax-paid") {
                17
            } else {
                20
            }
        );
        top_cast_checkpoint(&game, &scenario, "resolved");
    }
}

#[test]
fn leaf_crowned_elder_separates_revealing_from_playing() {
    for mode in ["cast", "keep", "private", "land"] {
        let mut elder = card("Leaf-Crowned Elder");
        let name = if mode == "land" {
            elder.types = "Creature Treefolk Shaman Dryad";
            "Dryad Arbor"
        } else {
            "Elvish Visionary"
        };
        let mut own = Player::default();
        own.put_in_play(elder);
        own.library = ["Mountain", "Plains", name].map(card).to_vec();
        let mut game = Game::new([own, player_with_board(&[])]);
        let identity = game.player(One).library.last().unwrap().game_id;
        let play = match mode {
            "keep" => PlayChoice::Decline,
            "land" => PlayChoice::Land(forge_native::game::CardFace::Front),
            _ => PlayChoice::Spell(Cast::default()),
        };
        game.resolve_phase_library_play(One, |_| {
            (
                PeekChoice {
                    reveal: Some(mode != "private"),
                    ..Default::default()
                },
                play,
            )
        })
        .unwrap();
        assert_eq!(game.stack_size(), usize::from(mode == "cast"));
        if mode == "land" {
            assert_eq!(find(&game, One, "Dryad Arbor").card.game_id, identity);
            assert_eq!(game.player(One).remaining_land_plays(), 0);
        }
        let scenario = format!("leaf-crowned-elder-{mode}");
        top_cast_checkpoint(&game, &scenario, "cast");
        game.resolve_stack().unwrap();
        if mode == "cast" {
            assert_eq!(find(&game, One, "Elvish Visionary").card.game_id, identity);
            assert_eq!(game.player(One).hand[0].name, "Plains");
        }
        top_cast_checkpoint(&game, &scenario, "resolved");
    }
}

#[test]
fn descendants_path_bottoms_the_revealed_card_only_if_it_stays_in_the_library() {
    for mode in [
        "cast",
        "declined",
        "opponent-only",
        "noncreature",
        "prohibited",
    ] {
        let mut own = player_with_board(&["Descendants' Path"]);
        let mut other = player_with_board(&[]);
        if mode != "opponent-only" {
            own.put_in_play(card("Grizzly Bears"));
        } else {
            other.put_in_play(card("Grizzly Bears"));
        }
        if mode == "prohibited" {
            other.put_in_play(card("Drannith Magistrate"));
        }
        let top = if mode == "noncreature" {
            "Forest"
        } else {
            "Runeclaw Bear"
        };
        own.library = ["Mountain", "Plains", top].map(card).to_vec();
        let mut game = Game::new([own, other]);
        let original = game.player(One).library.last().unwrap();
        let identity = (original.game_id, original.zone_changes);
        if mode == "prohibited" {
            game.resolve_top().unwrap();
        } else {
            let play = if mode == "declined" {
                PlayChoice::Decline
            } else {
                PlayChoice::Spell(Cast::default())
            };
            game.resolve_phase_library_play(One, |_| (PeekChoice::default(), play))
                .unwrap();
        }
        let scenario = format!("descendants-path-{mode}");
        assert_eq!(game.stack_size(), usize::from(mode == "cast"), "{mode}");
        let bottom = game.player(One).public_library_bottom();
        if mode == "cast" {
            assert!(bottom.is_empty());
        } else {
            assert_eq!(bottom[0].name, top);
            assert_eq!((bottom[0].game_id, bottom[0].zone_changes), identity);
        }
        top_cast_checkpoint(&game, &scenario, "cast");
        game.resolve_stack().unwrap();
        if mode == "cast" {
            assert_eq!(find(&game, One, top).card.game_id, identity.0);
        }
        top_cast_checkpoint(&game, &scenario, "resolved");
    }
}

#[test]
fn upkeep_conditions_are_rechecked_before_counters_are_placed() {
    for remove in [false, true] {
        let name = if remove {
            "scute-land-lost"
        } else {
            "scute-land-held"
        };
        let mut game = fixture(
            &[
                "Scute Mob",
                "Forest",
                "Island",
                "Mountain",
                "Plains",
                "Swamp",
            ],
            &[],
        );
        assert_eq!(game.stack_size(), 1);
        trace(&game, name, "announced");
        if remove {
            let id = find(&game, One, "Forest").id;
            game.move_from_battlefield(One, id, Destination::Hand)
                .unwrap();
        }
        game.resolve_stack().unwrap();
        assert_eq!(
            find(&game, One, "Scute Mob").plus_one_counters,
            if remove { 0 } else { 4 }
        );
        trace(&game, name, "resolved");
    }

    for remove in [false, true] {
        let name = if remove {
            "upkeep-chain-source-lost"
        } else {
            "upkeep-chain"
        };
        let mut game = fixture(
            &["Fretwork Colony", "Drana's Emissary", "Celestial Force"],
            &[],
        );
        assert_eq!(game.stack_size(), 3);
        trace(&game, name, "announced");
        if remove {
            let id = find(&game, One, "Fretwork Colony").id;
            game.move_from_battlefield(One, id, Destination::Graveyard)
                .unwrap();
        }
        game.resolve_stack().unwrap();
        assert_eq!(game.player(One).life, 23);
        assert_eq!(game.player(Two).life, 19);
        if !remove {
            assert_eq!(find(&game, One, "Fretwork Colony").plus_one_counters, 1);
        }
        trace(&game, name, "resolved");
    }
}

#[test]
fn beginning_of_combat_checks_other_creatures_before_attacks() {
    let mut game = fixture(&["Nessian Hornbeetle", "Rumbling Baloth"], &[]);
    game.phase = Phase::Main1;
    game.advance().unwrap();
    assert_eq!(game.phase, Phase::Combat);
    assert_eq!(game.stack_size(), 1);
    assert!(game.declare_attackers(&[1], |_| true).is_err());
    trace(&game, "combat", "announced");
    game.resolve_top().unwrap();
    assert_eq!(find(&game, One, "Nessian Hornbeetle").plus_one_counters, 1);
    trace(&game, "combat", "resolved");
    game.declare_attackers(&[1], |_| true).unwrap();
}

#[test]
fn variable_upkeep_draw_life_and_damage_use_resolution_state() {
    for remove in [false, true] {
        let name = if remove {
            "muse-zombie-left"
        } else {
            "muse-two-zombies"
        };
        let mut game = fixture(&["Graveborn Muse", "Walking Corpse"], &[]);
        assert_eq!(game.stack_size(), 1);
        trace(&game, name, "announced");
        if remove {
            game.move_from_battlefield(
                One,
                find(&game, One, "Walking Corpse").id,
                Destination::Hand,
            )
            .unwrap();
        }
        game.resolve_stack().unwrap();
        assert_eq!(game.player(One).life, if remove { 19 } else { 18 });
        assert_eq!(game.player(One).hand.len(), 2);
        trace(&game, name, "resolved");
    }
    for remove in [false, true] {
        let name = if remove {
            "furnace-land-left"
        } else {
            "furnace-two-basics"
        };
        let mut game = fixture(&["Plains", "Island"], &["Furnace Punisher"]);
        assert_eq!(game.stack_size(), 1);
        trace(&game, name, "announced");
        if remove {
            game.move_from_battlefield(One, find(&game, One, "Island").id, Destination::Hand)
                .unwrap();
        }
        game.resolve_stack().unwrap();
        assert_eq!(game.player(One).life, if remove { 18 } else { 20 });
        assert_eq!(game.player(Two).life, 20);
        trace(&game, name, "resolved");
    }
    for frozen in [false, true] {
        let name = if frozen {
            "drain-life-frozen"
        } else {
            "drain-life-lost"
        };
        let other = if frozen {
            &["Platinum Emperion"][..]
        } else {
            &[]
        };
        let mut game = fixture(&["Agent of Masks"], other);
        assert_eq!(game.stack_size(), 1);
        game.resolve_stack().unwrap();
        assert_eq!(game.player(One).life, if frozen { 20 } else { 21 });
        assert_eq!(game.player(Two).life, if frozen { 20 } else { 19 });
        trace(&game, name, "resolved");
    }
}

#[test]
fn a_combat_trigger_rechecks_both_sides_of_a_calculated_comparison() {
    for equalize in [false, true] {
        let name = if equalize {
            "enforcer-life-equalized"
        } else {
            "enforcer-life-ahead"
        };
        let mut game = fixture(&["Glorious Enforcer"], &[]);
        game.set_life_total(One, 23);
        game.phase = Phase::Main1;
        game.advance().unwrap();
        assert_eq!(game.stack_size(), 1);
        if equalize {
            game.set_life_total(Two, 23);
        }
        game.resolve_stack().unwrap();
        let double_strike = find(&game, One, "Glorious Enforcer")
            .keywords()
            .double_strike;
        assert_eq!(double_strike, !equalize);
        println!("TRACE phase-trigger|{name}|{double_strike}");
    }
}

#[test]
fn descent_remembers_permanent_cards_that_already_left_the_graveyard() {
    for permanent in [false, true] {
        let mut game = fixture(&["Child of the Volcano", "Grizzly Bears"], &[]);
        let name = if permanent {
            "descend-card-moved"
        } else {
            "descend-instant"
        };
        game.phase = Phase::Main2;
        if permanent {
            let bear = find(&game, One, "Grizzly Bears").id;
            game.move_from_battlefield(One, bear, Destination::Graveyard)
                .unwrap();
            game.move_from_graveyard(One, 0, Destination::Hand).unwrap();
        } else {
            game.add_card_to_zone(One, PlayerZone::Hand, card("Shock"));
            game.cast_without_paying(One, 0, Target::Player(Two))
                .unwrap();
            game.resolve_stack().unwrap();
        }
        game.advance().unwrap();
        assert_eq!(game.stack_size(), usize::from(permanent));
        trace(&game, name, "announced");
        game.resolve_stack().unwrap();
        assert_eq!(
            find(&game, One, "Child of the Volcano").plus_one_counters,
            u16::from(permanent)
        );
        trace(&game, name, "resolved");
    }
}

fn trace_tokens(game: &Game, name: &str, ty: &str, expected: usize) {
    let tokens = game
        .player(One)
        .battlefield
        .iter()
        .filter(|body| body.card.is_token && body.card.has_type(ty))
        .count();
    assert_eq!(tokens, expected, "{name}");
    println!("TRACE phase-trigger|{name}|{tokens}");
}

#[test]
fn akromas_combat_chain_counts_each_keyword_on_resolution() {
    let mut game = fixture(
        &[
            "Akroma, Vision of Ixidor",
            "Serra Angel",
            "Rograkh, Son of Rohgahh",
            "Slippery Bogle",
        ],
        &["Serra Angel"],
    );
    game.phase = Phase::Main1;
    game.advance().unwrap();
    assert_eq!(game.stack_size(), 1);
    let rograkh = find(&game, One, "Rograkh, Son of Rohgahh").id;
    game.add_card_to_zone(One, PlayerZone::Hand, card("Jump"));
    game.cast_without_paying(
        One,
        0,
        Target::Creature {
            controller: One,
            id: rograkh,
        },
    )
    .unwrap();
    game.resolve_stack().unwrap();
    for (seat, name, power, toughness) in [
        (One, "Akroma, Vision of Ixidor", 6, 6),
        (One, "Serra Angel", 6, 6),
        (One, "Rograkh, Son of Rohgahh", 5, 6),
        (One, "Slippery Bogle", 2, 2),
        (Two, "Serra Angel", 4, 4),
    ] {
        let body = find(&game, seat, name);
        assert_eq!(
            body.signed_power_toughness(),
            Some((power, toughness)),
            "{name}"
        );
        let role = if seat == One {
            "controller"
        } else {
            "opponent"
        };
        println!("TRACE phase-trigger|akroma-keywords|{role}|{name}|{power}|{toughness}");
    }
}

#[test]
fn betor_evaluates_three_toughness_thresholds() {
    for (name, board, remove, draw, untap, half) in [
        (
            "low",
            &["Betor, Kin to All"][..],
            false,
            false,
            false,
            false,
        ),
        (
            "ten",
            &["Betor, Kin to All", "Ornithopter", "Memnite"][..],
            false,
            true,
            false,
            false,
        ),
        (
            "twenty",
            &["Betor, Kin to All", "Darksteel Colossus", "Grizzly Bears"][..],
            false,
            true,
            true,
            false,
        ),
        (
            "forty",
            &[
                "Betor, Kin to All",
                "Darksteel Colossus",
                "Darksteel Colossus",
                "Darksteel Colossus",
            ][..],
            false,
            true,
            true,
            true,
        ),
        (
            "below-forty-at-resolution",
            &[
                "Betor, Kin to All",
                "Darksteel Colossus",
                "Darksteel Colossus",
                "Darksteel Colossus",
            ][..],
            true,
            true,
            true,
            false,
        ),
    ] {
        let mut player = player_with_board(board);
        for body in &mut player.battlefield {
            body.tapped = true;
        }
        let mut game = Game::new([player, player_with_board(&[])]);
        game.set_life_total(Two, 21);
        game.phase = Phase::Main2;
        game.advance().unwrap();
        assert_eq!(game.stack_size(), usize::from(draw));
        if remove {
            let id = find(&game, One, "Darksteel Colossus").id;
            game.move_from_battlefield(One, id, Destination::Hand)
                .unwrap();
        }
        game.resolve_stack().unwrap();
        let hand = game.player(One).hand.len();
        let tapped = game
            .player(One)
            .battlefield
            .iter()
            .filter(|body| body.tapped)
            .count();
        let life = game.player(Two).life;
        assert_eq!(hand, usize::from(draw) + usize::from(remove));
        assert_eq!(tapped, if untap { 0 } else { board.len() });
        assert_eq!(life, if half { 10 } else { 21 });
        println!("TRACE phase-trigger|betor-{name}|{hand}|{tapped}|{life}");
    }
}

#[test]
fn kes_counts_the_new_counter_before_drawing_and_sacrificing() {
    for starting in [0u16, 8] {
        let mut player = player_with_board(&["Kes, Evolving Telepath"]);
        player.battlefield[0].card.time_counters = starting;
        player.library = vec![card("Plains"); 10];
        let mut game = Game::new([player, player_with_board(&[])]);
        game.phase = Phase::Main2;
        game.advance().unwrap();
        assert_eq!(game.stack_size(), 1);
        game.resolve_stack().unwrap();
        let p = game.player(One);
        let alive = !p.battlefield.is_empty();
        let count = p
            .battlefield
            .first()
            .map_or(0, |body| body.counter_count(StatCounter::Time));
        assert_eq!(alive, starting == 0);
        assert_eq!(count, u16::from(alive));
        assert_eq!(p.hand.len(), usize::from(starting + 1));
        assert_eq!(p.graveyard.len(), usize::from(!alive));
        println!(
            "TRACE phase-trigger|kes-{starting}|{alive}|{count}|{}|{}",
            p.hand.len(),
            p.graveyard.len()
        );
    }
}

#[test]
fn remembered_damage_excludes_prevention_and_includes_damage_to_frozen_life() {
    for (name, board, shield, life) in [
        ("normal", &[][..], false, (21, 19)),
        ("prevented", &["Samite Healer"][..], true, (20, 20)),
        ("frozen", &["Platinum Emperion"][..], false, (21, 20)),
    ] {
        let mut opponent = player_with_board(board);
        if shield {
            opponent.battlefield[0].summoning_sick = false;
        }
        let mut game = Game::new([player_with_board(&["Creeping Bloodsucker"]), opponent]);
        assert_eq!(game.stack_size(), 1);
        if shield {
            let id = find(&game, Two, "Samite Healer").id;
            game.activate_prevention(Two, id, Target::Player(Two))
                .unwrap();
        }
        game.resolve_stack().unwrap();
        let actual = (game.player(One).life, game.player(Two).life);
        assert_eq!(actual, life);
        println!(
            "TRACE phase-trigger|bloodsucker-{name}|{}|{}",
            actual.0, actual.1
        );
    }
}

#[test]
fn odric_shares_current_combat_keywords_until_cleanup() {
    for remove in [false, true] {
        let mut game = fixture(
            &[
                "Odric, Lunarch Marshal",
                "Farbog Revenant",
                "Giant Spider",
                "Grizzly Bears",
            ],
            &["Serra Angel"],
        );
        game.phase = Phase::Main1;
        game.advance().unwrap();
        assert_eq!(game.stack_size(), 1);
        if remove {
            let spider = find(&game, One, "Giant Spider").id;
            game.move_from_battlefield(One, spider, Destination::Hand)
                .unwrap();
        }
        game.resolve_stack().unwrap();
        for (seat, name) in [(One, "Grizzly Bears"), (Two, "Serra Angel")] {
            let kw = find(&game, seat, name).keywords();
            let expected = (
                seat == One && !remove,
                seat == One,
                seat == One,
                seat == Two,
            );
            assert_eq!((kw.reach, kw.skulk, kw.lifelink, kw.flying), expected);
            println!(
                "TRACE phase-trigger|odric-{remove}|{name}|{}|{}|{}|{}",
                kw.reach, kw.skulk, kw.lifelink, kw.flying
            );
        }
        game.phase = Phase::End;
        game.advance().unwrap();
        let kw = find(&game, One, "Grizzly Bears").keywords();
        assert!(!kw.reach && !kw.skulk && !kw.lifelink);
    }
}

#[test]
fn phase_surveil_moves_the_selected_card_to_the_graveyard() {
    let mut game = fixture(&["Sultai Ascendancy"], &[]);
    assert_eq!(game.stack_size(), 1);
    game.resolve_top_with_library_choices(&[LibraryChoice {
        keep: vec![1],
        rest: vec![0],
    }])
    .unwrap();
    let p = game.player(One);
    assert_eq!(p.graveyard[0].name, "Plains");
    assert_eq!(p.library.last().unwrap().name, "Mountain");
    println!(
        "TRACE phase-trigger|sultai-ascendancy|{}|{}",
        p.graveyard[0].name,
        p.library.last().unwrap().name
    );
}

#[test]
fn variable_tokens_count_attachments_deaths_and_descents() {
    let mut player = player_with_board(&[
        "Kemba, Kha Regent",
        "Grizzly Bears",
        "Lightning Greaves",
        "Bonesplitter",
    ]);
    player.battlefield[2].attached_to = Some(player.battlefield[0].id);
    player.battlefield[3].attached_to = Some(player.battlefield[1].id);
    let mut game = Game::new([player, player_with_board(&[])]);
    assert_eq!(game.stack_size(), 1);
    game.resolve_stack().unwrap();
    trace_tokens(&game, "kemba-own-equipment", "Cat", 1);

    for equipment_leaves in [false, true] {
        let mut player = player_with_board(&["Kemba, Kha Regent", "Lightning Greaves"]);
        let kemba = player.battlefield[0].id;
        let equipment = player.battlefield[1].id;
        player.battlefield[1].attached_to = Some(kemba);
        let mut game = Game::new([player, player_with_board(&[])]);
        game.move_from_battlefield(One, kemba, Destination::Hand)
            .unwrap();
        if equipment_leaves {
            game.move_from_battlefield(One, equipment, Destination::Hand)
                .unwrap();
        }
        game.resolve_stack().unwrap();
        let step = if equipment_leaves {
            "kemba-equipment-also-left"
        } else {
            "kemba-source-left"
        };
        trace_tokens(&game, step, "Cat", usize::from(!equipment_leaves));
    }

    let mut game = fixture(
        &["Mahadi, Emporium Master", "Grizzly Bears"],
        &["Walking Corpse", "Sol Ring"],
    );
    game.phase = Phase::Main2;
    for (seat, name) in [(One, "Grizzly Bears"), (Two, "Sol Ring")] {
        let id = find(&game, seat, name).id;
        game.move_from_battlefield(seat, id, Destination::Graveyard)
            .unwrap();
    }
    game.advance().unwrap();
    let corpse = find(&game, Two, "Walking Corpse").id;
    game.move_from_battlefield(Two, corpse, Destination::Graveyard)
        .unwrap();
    game.resolve_stack().unwrap();
    trace_tokens(&game, "mahadi-creatures-died", "Treasure", 2);

    let mut game = fixture(&["The Mycotyrant", "Island", "Forest"], &[]);
    game.phase = Phase::Main2;
    for name in ["Forest", "Island"] {
        let id = find(&game, One, name).id;
        game.move_from_battlefield(One, id, Destination::Graveyard)
            .unwrap();
    }
    game.advance().unwrap();
    game.resolve_stack().unwrap();
    trace_tokens(&game, "mycotyrant-descents", "Fungus", 2);

    let mut game = fixture(&["Baird, Argivian Recruiter", "Grizzly Bears"], &[]);
    game.phase = Phase::Main2;
    game.add_card_to_zone(One, PlayerZone::Hand, card("Giant Growth"));
    let bear = find(&game, One, "Grizzly Bears").id;
    game.cast_without_paying(
        One,
        0,
        Target::Creature {
            controller: One,
            id: bear,
        },
    )
    .unwrap();
    game.resolve_top().unwrap();
    game.advance().unwrap();
    assert_eq!(game.stack_size(), 1);
    game.resolve_stack().unwrap();
    trace_tokens(&game, "baird-power-above-base", "Soldier", 1);
}

#[test]
fn defiler_requires_the_active_player_to_sacrifice_a_monocolored_creature() {
    let mut game = fixture(
        &["Grizzly Bears", "Watchwolf", "Darksteel Myr"],
        &["Defiler of Souls"],
    );
    assert_eq!(game.stack_size(), 1);
    for rejected in ["Watchwolf", "Darksteel Myr"] {
        let id = find(&game, One, rejected).id;
        assert!(game.resolve_phase_sacrifice([Some(id), None]).is_err());
    }
    let bear = find(&game, One, "Grizzly Bears").id;
    game.resolve_phase_sacrifice([Some(bear), None]).unwrap();
    assert_eq!(game.player(One).graveyard.len(), 1);
    let sacrificed = game.player(One).graveyard[0].name;
    assert_eq!(sacrificed, "Grizzly Bears");
    println!("TRACE phase-trigger|defiler-sacrifice|{sacrificed}");
}

#[test]
fn the_end_step_distinguishes_creature_deaths_from_other_departures() {
    for (name, departed, to, counters) in [
        (
            "artifact-graveyard",
            "Sol Ring",
            Destination::Graveyard,
            [0, 1],
        ),
        (
            "creature-graveyard",
            "Grizzly Bears",
            Destination::Graveyard,
            [1, 1],
        ),
        (
            "creature-exile",
            "Grizzly Bears",
            Destination::Exile,
            [0, 0],
        ),
    ] {
        let mut game = fixture(&["Bulette", "Ichor Shade", "Archwing Dragon"], &[departed]);
        game.phase = Phase::Main2;
        game.move_from_battlefield(Two, find(&game, Two, departed).id, to)
            .unwrap();
        game.advance().unwrap();
        assert_eq!(game.stack_size(), 1 + counters.iter().sum::<u16>() as usize);
        trace(&game, name, "announced");
        game.resolve_stack().unwrap();
        assert_eq!(find(&game, One, "Bulette").plus_one_counters, counters[0]);
        assert_eq!(
            find(&game, One, "Ichor Shade").plus_one_counters,
            counters[1]
        );
        assert_eq!(game.player(One).hand[0].name, "Archwing Dragon");
        trace(&game, name, "resolved");
    }
}

#[test]
fn an_optional_upkeep_trigger_can_be_declined_and_scry_checks_the_order() {
    let mut game = fixture(&["Rushwood Elemental"], &[]);
    trace(&game, "optional", "announced");
    game.resolve_optional_permanent_trigger(false).unwrap();
    assert_eq!(find(&game, One, "Rushwood Elemental").plus_one_counters, 0);
    trace(&game, "optional", "declined");

    let mut game = fixture(&["Geist of the Archives"], &[]);
    trace(&game, "scry", "announced");
    let bad = LibraryChoice {
        keep: vec![1],
        rest: vec![],
    };
    assert!(game.resolve_top_with_library_choices(&[bad]).is_err());
    assert_eq!(game.stack_size(), 1);
    let bottom = LibraryChoice {
        keep: vec![],
        rest: vec![0],
    };
    game.resolve_top_with_library_choices(&[bottom]).unwrap();
    assert_eq!(game.player(One).library.last().unwrap().name, "Mountain");
    trace(&game, "scry", "resolved");
}

#[test]
fn life_gained_after_a_loss_still_counts_for_the_end_step() {
    let mut game = fixture(&["Savage Gorger"], &[]);
    game.phase = Phase::Main2;
    game.set_life_total(Two, 19);
    game.set_life_total(Two, 20);
    game.advance().unwrap();
    assert_eq!(game.stack_size(), 1);
    trace(&game, "life-history", "announced");
    game.resolve_top().unwrap();
    assert_eq!(find(&game, One, "Savage Gorger").plus_one_counters, 1);
    trace(&game, "life-history", "resolved");
}
