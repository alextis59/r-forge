use forge_native::{
    catalog::Catalog,
    duel::parse_card,
    game::{
        Card, CastFrom, Game, Phase, Player, Seat,
        Seat::{One, Two},
        Target,
        card_identity::{CardId, PlayerZone},
        cast_restriction::EntryChoice,
        depths::{Action, PermanentRef},
        loyalty,
    },
    mana::Color,
};
use std::sync::OnceLock;

const ARCHON: &str = "Archon of Emeria";
const CHANCELLOR: &str = "Chancellor of the Annex";

fn card(name: &str) -> Card<'static> {
    static DB: OnceLock<Catalog> = OnceLock::new();
    let catalog = DB.get_or_init(|| Catalog::installed().unwrap());
    parse_card(catalog.get(name).unwrap()).unwrap_or_else(|error| panic!("{name}: {error}"))
}

fn permanent(g: &Game, seat: Seat, name: &str) -> PermanentRef {
    let body = g
        .player(seat)
        .battlefield
        .iter()
        .find(|b| b.card.name == name)
        .unwrap();
    PermanentRef {
        controller: seat,
        id: body.id,
    }
}

fn target(g: &Game, seat: Seat, name: &str) -> Target {
    permanent(g, seat, name).target()
}

fn cast(g: &mut Game<'static>, seat: Seat, name: &str, target: Target) -> CardId {
    let index = g.player(seat).hand.len();
    let id = g.add_card_to_zone(seat, PlayerZone::Hand, card(name));
    g.cast_with_priority(seat, CastFrom::Hand(index), target, 0)
        .unwrap();
    id
}

fn lands(g: &mut Game<'static>, seat: Seat, land: &str, count: usize) {
    for _ in 0..count {
        g.add_card_to_zone(seat, PlayerZone::Battlefield, card(land));
    }
}

fn peacekeeper(name: &str, copies: usize, opponent: Player<'static>) -> Game<'static> {
    let mut game = Game::new([Player::default(), opponent]);
    game.phase = Phase::Main1;
    lands(&mut game, One, "Plains", 3 * copies);
    for _ in 0..copies {
        cast(&mut game, One, "Anointed Peacekeeper", Target::None);
        let announced_name = card(name);
        game.with_entry_choices(
            &[
                (One, EntryChoice::LookAtOpponent(Two)),
                (One, EntryChoice::Name(&announced_name)),
            ],
            Game::resolve_top,
        )
        .unwrap();
    }
    game
}

fn tapped_lands(game: &Game, player: Seat) -> usize {
    game.player(player)
        .battlefield
        .iter()
        .filter(|body| body.tapped && body.card.is_land())
        .count()
}

#[test]
fn peacekeeper_taxes_only_opposing_spells_and_stacks_with_other_copies() {
    for (scenario, mana, copies, expected_taps, expected_life) in [
        ("named-low", 1, 1, 0, 20),
        ("named-paid", 3, 1, 3, 17),
        ("other-spell", 1, 1, 1, 18),
        ("own-spell", 1, 1, 1, 17),
        ("stacked-low", 3, 2, 0, 20),
        ("stacked-paid", 5, 2, 5, 17),
        ("removed", 1, 1, 1, 17),
    ] {
        let mut game = peacekeeper("Lightning Bolt", copies, Player::default());
        let caster = if scenario == "own-spell" { One } else { Two };
        let victim = caster.opponent();
        lands(&mut game, caster, "Mountain", mana);
        if scenario == "removed" {
            lands(&mut game, victim, "Swamp", 3);
            let keeper = target(&game, victim, "Anointed Peacekeeper");
            cast(&mut game, victim, "Murder", keeper);
            game.resolve_top().unwrap();
        }
        let name = if scenario == "other-spell" {
            "Shock"
        } else {
            "Lightning Bolt"
        };
        game.add_card_to_zone(caster, PlayerZone::Hand, card(name));
        let before = tapped_lands(&game, caster);
        let played = game
            .cast_with_priority(caster, CastFrom::Hand(0), Target::Player(victim), 0)
            .is_ok();
        assert_eq!(played, expected_taps != 0, "{scenario}");
        if played {
            game.resolve_top().unwrap();
        } else {
            assert_eq!(game.player(caster).hand[0].name, name);
        }
        let tapped = tapped_lands(&game, caster) - before;
        let life = game.player(victim).life;
        assert_eq!((tapped, life), (expected_taps, expected_life), "{scenario}");
        println!("TRACE peacekeeper|{scenario}|{played}|{tapped}|{life}");
    }
}

#[test]
fn peacekeeper_taxes_abilities_on_the_battlefield_and_in_hand() {
    for (scenario, name, mana, expected) in [
        ("wasteland-low", "Wasteland", 1, 1),
        ("wasteland-paid", "Wasteland", 2, 0),
        ("wasteland-own", "Wasteland", 2, 0),
        ("ballista-low", "Walking Ballista", 1, 20),
        ("ballista-paid", "Walking Ballista", 2, 19),
        ("cycling-low", "Street Wraith", 1, 20),
        ("cycling-paid", "Street Wraith", 2, 18),
        ("loyalty-low", "Karn, Scion of Urza", 1, 5),
        ("loyalty-paid", "Karn, Scion of Urza", 2, 6),
        ("mana-filter", "Darkwater Catacombs", 1, 2),
    ] {
        let mut opponent = Player::default();
        if name == "Walking Ballista" {
            opponent.put_in_play(card(name));
            opponent.battlefield[0].plus_one_counters = 2;
        }
        let mut game = peacekeeper(name, 1, opponent);
        let caster = if scenario == "wasteland-own" {
            One
        } else {
            Two
        };
        let victim = caster.opponent();
        game.active = caster;
        lands(&mut game, caster, "Island", mana);
        if name == "Street Wraith" {
            game.add_card_to_zone(caster, PlayerZone::Hand, card(name));
            game.add_card_to_zone(caster, PlayerZone::Library, card("Forest"));
        } else if name != "Walking Ballista" {
            game.add_card_to_zone(caster, PlayerZone::Battlefield, card(name));
        }
        if name == "Wasteland" {
            game.add_card_to_zone(victim, PlayerZone::Battlefield, card("Ancient Tomb"));
        }
        let before = tapped_lands(&game, caster);
        let result = if name == "Street Wraith" {
            game.cycle(caster, 0)
        } else {
            let host = permanent(&game, caster, name);
            match name {
                "Wasteland" => {
                    let tomb = permanent(&game, victim, "Ancient Tomb");
                    game.activate_permanent_ability(host, Action::DestroyLand(tomb))
                }
                "Walking Ballista" => {
                    game.activate_counter_damage(caster, host.id, Target::Player(victim))
                }
                "Karn, Scion of Urza" => game.activate_loyalty(
                    caster,
                    loyalty::Play {
                        source: host.id,
                        ability: 0,
                        targets: loyalty::Targets::None,
                        x: 0,
                    },
                ),
                _ => game.activate_mana_filter(caster, host.id, 0, &[Color::Blue, Color::Black]),
            }
        };
        let played = result.is_ok();
        assert_eq!(played, !scenario.ends_with("low"), "{scenario}: {result:?}");
        if played && !matches!(name, "Karn, Scion of Urza" | "Darkwater Catacombs") {
            game.resolve_top().unwrap();
        }
        let detail = match name {
            "Wasteland" => i32::from(
                game.player(victim)
                    .battlefield
                    .iter()
                    .any(|b| b.card.name == "Ancient Tomb"),
            ),
            "Walking Ballista" => game.player(victim).life,
            "Street Wraith" => game.player(caster).life,
            "Karn, Scion of Urza" => i32::from(
                game.player(caster)
                    .battlefield
                    .iter()
                    .find(|b| b.card.name == name)
                    .unwrap()
                    .loyalty_counters,
            ),
            _ => i32::try_from(game.player(caster).mana_pool.len()).unwrap(),
        };
        assert_eq!(detail, expected);
        let tapped = tapped_lands(&game, caster) - before;
        assert_eq!(tapped, if played { 2 } else { 0 }, "{scenario}");
        println!("TRACE peacekeeper|{scenario}|{played}|{tapped}|{detail}");
    }
}

#[test]
fn peacekeeper_looks_privately_and_accepts_a_name_outside_the_hand() {
    let mut opponent = Player::default();
    opponent.hand = vec![card("Shock")];
    let game = peacekeeper("Wasteland", 1, opponent);
    assert_eq!(
        game.player(Two).hand[0].seen_in_hand_by,
        Some((One, game.turn))
    );
    assert!(!game.player(Two).hand[0].revealed_in_hand);
    assert_eq!(
        game.player(One).battlefield.last().unwrap().entry_choice,
        Some(forge_native::game::cast_restriction::Chosen::Name(
            "Wasteland".into()
        ))
    );
}

#[test]
fn archon_limits_spells_and_taps_only_opposing_nonbasic_lands() {
    for (scenario, tapped, limited) in [
        ("opponent-nonbasic", true, true),
        ("opponent-basic", false, true),
        ("own-nonbasic", false, true),
        ("removed", false, false),
    ] {
        let host = if scenario == "own-nonbasic" { One } else { Two };
        let mut players = [Player::default(), Player::default()];
        players[host as usize].put_in_play(card(ARCHON));
        let mut g = Game::new(players);
        g.phase = Phase::Main1;
        if scenario == "removed" {
            lands(&mut g, One, "Swamp", 3);
            let archon = target(&g, host, ARCHON);
            cast(&mut g, One, "Murder", archon);
        } else {
            cast(&mut g, One, "Memnite", Target::None);
        }
        g.resolve_top().unwrap();
        let land = if scenario == "opponent-basic" {
            "Snow-Covered Plains"
        } else {
            "Wasteland"
        };
        g.add_card_to_zone(One, PlayerZone::Hand, card(land));
        g.play_land(0).unwrap();
        let tapped_now = g
            .player(One)
            .battlefield
            .iter()
            .find(|body| body.card.name == land)
            .unwrap()
            .tapped;
        g.add_card_to_zone(One, PlayerZone::Hand, card("Ornithopter"));
        let limited_now = g.cast_main(0, Target::None).is_err();
        assert_eq!((tapped_now, limited_now), (tapped, limited), "{scenario}");
        println!("TRACE initiative-rules|{scenario}|archon|{tapped_now}|{limited_now}");
    }
}

fn trace(g: &Game, scenario: &str, step: &str, id: Option<CardId>) {
    let caster = g.player(Two);
    let zone = if let Some(id) = id {
        if caster
            .battlefield
            .iter()
            .any(|b| b.card.game_id == Some(id))
        {
            "Battlefield"
        } else if caster.graveyard.iter().any(|c| c.game_id == Some(id)) {
            "Graveyard"
        } else {
            assert!(g.stack_size() > 0);
            "Stack"
        }
    } else {
        "-"
    };
    let chancellors = g
        .player(One)
        .hand
        .iter()
        .filter(|c| c.name == CHANCELLOR)
        .count();
    let tapped = caster
        .battlefield
        .iter()
        .filter(|b| b.card.is_land() && b.tapped)
        .count();
    println!(
        "TRACE initiative-rules|{scenario}|{step}|{}|{chancellors}|{}|{tapped}|{zone}",
        g.stack_size(),
        caster.command_zone.len()
    );
}

#[test]
fn chancellor_reveals_from_opening_hand_and_taxes_each_opponents_first_spell() {
    for (scenario, fees, mana, survives) in [
        ("declined", 0, 0, true),
        ("unpaid", 1, 0, false),
        ("paid", 1, 1, true),
        ("refused", 1, 1, false),
        ("two-paid", 2, 2, true),
        ("stifled", 1, 0, true),
        ("battlefield", 0, 0, false),
        ("leaves", 0, 0, false),
    ] {
        let mut owner = Player::default();
        let in_play = matches!(scenario, "battlefield" | "leaves");
        if in_play {
            owner.put_in_play(card(CHANCELLOR));
        } else {
            owner.hand = vec![card(CHANCELLOR); fees.max(1)];
        }
        let mut g = Game::from_kept_hands(
            [owner, Player::default()],
            One,
            [(0..fees).collect(), Vec::new()],
        )
        .unwrap();
        g.active = Two;
        g.phase = Phase::Main1;
        lands(&mut g, Two, "Island", mana);
        assert_eq!(g.player(Two).command_zone.len(), fees);
        trace(&g, scenario, "before", None);
        let id = cast(&mut g, Two, "Memnite", Target::None);
        assert_eq!(g.stack_size(), 1 + fees + usize::from(in_play));
        assert!(g.player(Two).command_zone.is_empty());
        if let Some(last) = g.abilities_on_stack().last() {
            assert_eq!(last.controller, if in_play { One } else { Two });
        }
        trace(&g, scenario, "first-spell", Some(id));
        match scenario {
            "stifled" => {
                lands(&mut g, One, "Island", 1);
                let trigger = g.abilities_on_stack().last().unwrap().id;
                cast(&mut g, One, "Stifle", Target::Ability(trigger));
                g.resolve_top().unwrap();
            }
            "leaves" => {
                lands(&mut g, One, "Swamp", 3);
                let chancellor = target(&g, One, CHANCELLOR);
                cast(&mut g, One, "Murder", chancellor);
                g.resolve_top().unwrap();
            }
            "paid" | "two-paid" => {
                for _ in 0..fees {
                    g.resolve_top_paying_counter_fee(true).unwrap();
                }
            }
            "refused" => g.resolve_top_paying_counter_fee(false).unwrap(),
            "unpaid" => {
                assert_eq!(
                    g.resolve_top_paying_counter_fee(true),
                    Err("cannot pay counterspell fee")
                );
                assert_eq!(g.stack_size(), 2);
            }
            _ => {}
        }
        g.resolve_stack().unwrap();
        assert_eq!(
            g.player(Two)
                .battlefield
                .iter()
                .any(|b| b.card.game_id == Some(id)),
            survives
        );
        trace(&g, scenario, "first-result", Some(id));
        let second = cast(&mut g, Two, "Ornithopter", Target::None);
        assert_eq!(
            g.stack_size(),
            if scenario == "battlefield" { 2 } else { 1 }
        );
        trace(&g, scenario, "second-spell", Some(second));
        g.resolve_stack().unwrap();
        assert_eq!(
            g.player(Two)
                .battlefield
                .iter()
                .any(|b| b.card.game_id == Some(second)),
            scenario != "battlefield"
        );
        trace(&g, scenario, "second-result", Some(second));
    }
}
