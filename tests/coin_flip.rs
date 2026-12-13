use forge_native::{
    catalog::Catalog,
    duel::parse_card,
    game::{
        Card, CastFrom, Game, GameEvent, Phase, Player, Seat,
        Seat::{One, Two},
        Target,
        board_ability::{Play, Targets},
        card_identity::{CardId, PlayerZone},
        coin_flip::{Choice, Face},
        depths::PermanentRef,
    },
};
use std::sync::OnceLock;

fn card(name: &str) -> Card<'static> {
    static CATALOG: OnceLock<Catalog> = OnceLock::new();
    let catalog = CATALOG.get_or_init(|| Catalog::installed().unwrap());
    parse_card(catalog.get(name).unwrap()).unwrap_or_else(|error| panic!("{name}: {error}"))
}

fn fixture(board: &[&str]) -> Game<'static> {
    let mut player = Player::default();
    player.library = vec![card("Island"); 10];
    for &name in board {
        player.put_in_play(card(name));
    }
    let mut game = Game::new([player, Player::default()]);
    game.observe_events(true);
    game
}

fn permanent(g: &Game, seat: Seat, name: &str) -> (PermanentRef, CardId) {
    let body = g
        .player(seat)
        .battlefield
        .iter()
        .find(|b| b.card.name == name)
        .unwrap();
    (
        PermanentRef {
            controller: seat,
            id: body.id,
        },
        body.card.game_id.unwrap(),
    )
}

fn cast(g: &mut Game<'static>, seat: Seat, name: &str, target: Target) -> CardId {
    let index = g.player(seat).hand.len();
    let id = g.add_card_to_zone(seat, PlayerZone::Hand, card(name));
    g.cast_with_priority(seat, CastFrom::Hand(index), target, 0)
        .unwrap();
    id
}

fn activate(g: &mut Game, source: PermanentRef) {
    g.activate_board_ability(Play {
        source,
        ability: 0,
        targets: Targets::All,
    })
    .unwrap();
}

fn trace(g: &Game, scenario: &str, step: &str, id: CardId, flips: usize) {
    let p = g.player(One);
    let zone = if p.battlefield.iter().any(|b| b.card.game_id == Some(id)) {
        "Battlefield"
    } else if p.graveyard.iter().any(|c| c.game_id == Some(id)) {
        "Graveyard"
    } else if p.hand.iter().any(|c| c.game_id == Some(id)) {
        "Hand"
    } else {
        assert!(g.stack_size() > 0);
        "Stack"
    };
    let mut tokens: Vec<_> = p
        .battlefield
        .iter()
        .filter(|b| b.card.is_token)
        .map(|b| b.card.name)
        .collect();
    tokens.sort();
    println!(
        "TRACE coin-flip|{scenario}|{step}|{}|{flips}|{}|{}|{}|{zone}|{}",
        g.stack_size(),
        p.life,
        p.hand.len(),
        g.pending_extra_turns(One),
        tokens.join(",")
    );
}

fn observed(g: &mut Game) -> Vec<(Face, Option<Face>)> {
    g.take_events()
        .into_iter()
        .filter_map(|event| match event {
            GameEvent::CoinFlipped {
                player: One,
                face,
                called,
            } => Some((face, called)),
            _ => None,
        })
        .collect()
}

#[test]
fn mana_crypt_uses_the_retained_coin_face_and_can_damage_after_leaving() {
    for (scenario, seed, called, kept, expected_life) in [
        ("crypt-loss", 2, Face::Heads, Face::Tails, 17),
        ("crypt-win", 0, Face::Heads, Face::Heads, 20),
        ("crypt-left", 2, Face::Heads, Face::Tails, 17),
        ("tails-call", 2, Face::Tails, Face::Tails, 20),
        ("thumb", 6, Face::Heads, Face::Heads, 20),
        ("thumb-keep-loss", 6, Face::Heads, Face::Tails, 17),
    ] {
        let board = if scenario.starts_with("thumb") {
            ["Mana Crypt", "Krark's Thumb", "Tavern Scoundrel"].as_slice()
        } else {
            ["Mana Crypt"].as_slice()
        };
        let mut g = fixture(board);
        let (source, id) = permanent(&g, One, "Mana Crypt");
        assert_eq!(g.stack_size(), 1);
        trace(&g, scenario, "trigger", id, 0);
        if scenario == "crypt-left" {
            for _ in 0..2 {
                g.add_card_to_zone(Two, PlayerZone::Battlefield, card("Plains"));
            }
            cast(&mut g, Two, "Disenchant", source.target());
            g.resolve_top().unwrap();
            trace(&g, scenario, "removed", id, 0);
        }
        g.set_random_seed(seed);
        g.resolve_top_with_coin_choices(|player, choice| {
            assert_eq!(player, One);
            match choice {
                Choice::Call => called,
                Choice::Keep { called: selected } => {
                    assert!(scenario.starts_with("thumb"));
                    assert_eq!(selected, Some(called));
                    kept
                }
            }
        })
        .unwrap();
        assert_eq!(observed(&mut g), [(kept, Some(called))]);
        assert_eq!(g.player(One).life, expected_life);
        assert_eq!(g.stack_size(), usize::from(scenario == "thumb"));
        trace(&g, scenario, "flipped", id, 1);
        if scenario == "thumb" {
            g.resolve_top().unwrap();
            assert_eq!(
                g.player(One)
                    .battlefield
                    .iter()
                    .filter(|b| b.card.is_token)
                    .count(),
                2
            );
            trace(&g, scenario, "reaction", id, 1);
        }
    }
}

#[test]
fn coin_flips_can_be_cast_activated_or_triggered_by_entry() {
    for (seed, heads) in [(0, true), (2, false)] {
        for name in [
            "Stitch in Time",
            "Sorcerer's Strongbox",
            "Bottle of Suleiman",
            "Wild Wurm",
        ] {
            let mut g = fixture(&["Island", "Island", "Mountain", "Mountain"]);
            g.phase = Phase::Main1;
            let id = if matches!(name, "Sorcerer's Strongbox" | "Bottle of Suleiman") {
                let id = g.add_card_to_zone(One, PlayerZone::Battlefield, card(name));
                let (source, _) = permanent(&g, One, name);
                activate(&mut g, source);
                id
            } else {
                cast(&mut g, One, name, Target::None)
            };
            let scenario = format!("{name}-{}", if heads { "win" } else { "loss" });
            trace(&g, &scenario, "announced", id, 0);
            g.set_random_seed(seed);
            g.resolve_top().unwrap();
            if name == "Wild Wurm" {
                assert!(observed(&mut g).is_empty());
                trace(&g, &scenario, "entered", id, 0);
                g.resolve_top().unwrap();
            }
            let face = if heads { Face::Heads } else { Face::Tails };
            assert_eq!(observed(&mut g), [(face, Some(Face::Heads))]);
            match name {
                "Stitch in Time" => assert_eq!(g.pending_extra_turns(One), usize::from(heads)),
                "Sorcerer's Strongbox" => {
                    assert_eq!(g.player(One).hand.len(), if heads { 3 } else { 0 })
                }
                "Bottle of Suleiman" => assert_eq!(g.player(One).life, if heads { 20 } else { 15 }),
                "Wild Wurm" => assert_eq!(g.player(One).hand.len(), usize::from(!heads)),
                _ => unreachable!(),
            }
            trace(&g, &scenario, "resolved", id, 1);
        }
    }
}

#[test]
fn a_batch_performs_each_applicable_branch_and_notifies_only_called_results() {
    let witness = parse_card(
        "Name:Batch Witness\nManaCost:0\nTypes:Creature Human Rogue\nPT:3/3\nT:Mode$ FlippedCoinOnce | ValidPlayer$ You | TriggerZones$ Battlefield | Secondary$ True | Execute$ ReadyToken\nSVar:ReadyToken:DB$ PutCounter | Defined$ Self | CounterType$ P1P1 | CounterNum$ 1 | SubAbility$ Token\nSVar:Token:DB$ Token | TokenTapped$ True | TokenScript$ c_a_treasure_sac | TokenOwner$ You",
    ).unwrap();
    for (called, script) in [
        (
            true,
            "Name:Coin Fixture\nManaCost:0\nTypes:Artifact\nA:AB$ FlipCoin | Cost$ T | FlipUntilYouLose$ True | WinSubAbility$ Draw | LoseSubAbility$ Damage\nSVar:Draw:DB$ Draw | Defined$ You | NumCards$ 1\nSVar:Damage:DB$ DealDamage | Defined$ You | NumDmg$ 2",
        ),
        (
            false,
            "Name:Coin Fixture\nManaCost:0\nTypes:Artifact\nA:AB$ FlipCoin | Cost$ T | Amount$ 3 | NoCall$ True | HeadsSubAbility$ Draw | TailsSubAbility$ Damage\nSVar:Draw:DB$ Draw | Defined$ You | NumCards$ 1\nSVar:Damage:DB$ DealDamage | Defined$ You | NumDmg$ 2",
        ),
    ] {
        let mut g = fixture(&["Tavern Scoundrel"]);
        g.phase = Phase::Main1;
        g.add_card_to_zone(One, PlayerZone::Battlefield, witness.clone());
        let id = g.add_card_to_zone(One, PlayerZone::Battlefield, parse_card(script).unwrap());
        let (source, _) = permanent(&g, One, "Coin Fixture");
        activate(&mut g, source);
        let scenario = if called { "until-loss" } else { "uncalled" };
        g.set_random_seed(1);
        g.resolve_top().unwrap();
        let call = called.then_some(Face::Heads);
        assert_eq!(
            observed(&mut g),
            [
                (Face::Heads, call),
                (Face::Heads, call),
                (Face::Tails, call)
            ]
        );
        assert_eq!(g.player(One).hand.len(), 1);
        assert_eq!(g.player(One).life, 18);
        assert_eq!(g.stack_size(), if called { 3 } else { 1 });
        trace(&g, scenario, "flipped", id, 3);
        g.resolve_stack().unwrap();
        assert_eq!(
            g.player(One)
                .battlefield
                .iter()
                .filter(|b| b.card.is_token)
                .count(),
            if called { 5 } else { 1 }
        );
        trace(&g, scenario, "resolved", id, 3);
        let board = &g.player(One).battlefield;
        let power = board
            .iter()
            .find(|body| body.card.name == "Batch Witness")
            .unwrap()
            .power_toughness()
            .unwrap()
            .0;
        let tapped = board
            .iter()
            .filter(|body| body.card.is_token && body.tapped)
            .count();
        assert_eq!((power, tapped), (4, 1));
        println!("TRACE coin-flip|{scenario}|batch-reaction|{power}|{tapped}");
    }
}
