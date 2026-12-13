use Seat::{One, Two};
use forge_native::{
    catalog::Catalog,
    duel::{AiPolicy, PriorityPlay, choose_priority_play, parse_card, simulation_candidates},
    game::{
        Card, CastFrom, Destination, Game, InPlay, LibraryChoice, Phase, Player, Seat, SpellMana,
        Target,
        board_ability::{Play, Targets},
        card_identity::PlayerZone,
        depths::PermanentRef,
        modal::ModeChoice,
    },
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
    .unwrap()
}
fn player(names: &[&str]) -> Player<'static> {
    let mut p = Player::default();
    for n in names {
        p.put_in_play(card(n));
    }
    p.library = vec![card("Island"); 12];
    p
}
fn body(g: &Game, seat: Seat, i: usize) -> PermanentRef {
    PermanentRef {
        controller: seat,
        id: g.player(seat).battlefield[i].id,
    }
}
fn permanent<'g, 'a>(g: &'g Game<'a>, target: PermanentRef) -> Option<&'g InPlay<'a>> {
    g.player(target.controller)
        .battlefield
        .iter()
        .find(|b| b.id == target.id)
}
fn play(source: PermanentRef, ability: usize, targets: Targets) -> Play {
    Play {
        source,
        ability,
        targets,
    }
}
fn cast(g: &mut Game<'static>, seat: Seat, name: &str, target: Target) {
    let i = g.player(seat).hand.len();
    g.add_card_to_zone(seat, PlayerZone::Hand, card(name));
    g.cast_without_paying(seat, i, target).unwrap();
    g.resolve_top().unwrap();
}

fn mycospawn_fixture() -> Game<'static> {
    let mut p = player(&["Forest", "Wastes", "Wastes", "Wastes", "Wastes", "Wastes"]);
    p.hand.push(card("Sowing Mycospawn"));
    p.library = vec![card("Wasteland"), card("Grizzly Bears")];
    let mut g = Game::new([p, player(&["Island", "Grizzly Bears"])]);
    g.phase = Phase::Main1;
    g
}

fn wastescape_fixture(lands: &[&str]) -> Game<'static> {
    let mut p = player(lands);
    p.hand.push(card("Wastescape Battlemage"));
    let mut game = Game::new([p, player(&["Sol Ring", "Grizzly Bears"])]);
    game.phase = Phase::Main1;
    game
}

fn metamorph_state(
    g: &Game,
    scenario: &str,
    step: &str,
    id: forge_native::game::card_identity::CardId,
) {
    let c = g.card_by_id(id).expect("physical copy card");
    let zone = if g
        .player(One)
        .battlefield
        .iter()
        .any(|b| b.card.game_id == Some(id))
    {
        "Battlefield"
    } else if g.player(One).hand.iter().any(|c| c.game_id == Some(id)) {
        "Hand"
    } else {
        assert!(
            g.player(One)
                .graveyard
                .iter()
                .any(|c| c.game_id == Some(id))
        );
        "Graveyard"
    };
    println!(
        "TRACE board-cost|metamorph-{scenario}-{step}|{}|{}|{}|{}|{}|{}|{}|{}",
        c.name,
        zone,
        c.has_type("Artifact"),
        c.has_type("Creature"),
        c.is_land(),
        c.printed_mana_value(),
        g.player(One).life,
        g.stack_size()
    );
}

#[test]
fn metamorph_copies_artifacts_and_creatures_without_targeting_and_restores_its_printed_card() {
    for (scenario, template, blue) in [
        ("creature", Some("Slippery Bogle"), false),
        ("artifact", Some("Sol Ring"), true),
        ("artifact-land", Some("Darksteel Citadel"), false),
        ("empty", None, false),
    ] {
        let mut p = player(&["Wastes", "Wastes", "Wastes"]);
        if blue {
            p.put_in_play(card("Island"));
        }
        p.hand.push(card("Phyrexian Metamorph"));
        let mut q = player(&["Plains"]);
        if let Some(name) = template {
            q.put_in_play(card(name));
        }
        let mut g = Game::new([p, q]);
        g.phase = Phase::Main1;
        let physical = g.player(One).hand[0].game_id.unwrap();
        g.cast_main(0, Target::None).unwrap();
        assert_eq!(g.player(One).life, if blue { 20 } else { 18 });
        assert!(g.resolve_clone(Some(body(&g, Two, 0))).is_err());
        assert_eq!(g.stack_size(), 1);
        if let Some(name) = template {
            let source = body(&g, Two, 1);
            if scenario == "creature" {
                assert!(permanent(&g, source).unwrap().has_hexproof());
                let mut declined = g.clone();
                declined.resolve_clone(None).unwrap();
                assert_eq!(
                    declined.player(One).graveyard[0].name,
                    "Phyrexian Metamorph"
                );
            }
            g.resolve_clone(Some(source)).unwrap();
            let copied = g.player(One).battlefield.last().unwrap();
            assert_eq!(copied.card.name, name);
            assert_eq!(copied.physical_card().name, "Phyrexian Metamorph");
            assert!(copied.card.has_type("Artifact"));
            metamorph_state(&g, scenario, "entry", physical);
            let copied_id = copied.id;
            if scenario == "creature" {
                assert_eq!(copied.power_toughness(), Some((1, 1)));
                assert!(copied.has_hexproof());
                for _ in 0..3 {
                    g.add_card_to_zone(One, PlayerZone::Battlefield, card("Wastes"));
                }
                let steel = g.add_card_to_zone(One, PlayerZone::Hand, card("Sculpting Steel"));
                g.cast_main(0, Target::None).unwrap();
                g.resolve_clone(Some(PermanentRef {
                    controller: One,
                    id: copied_id,
                }))
                .unwrap();
                let second = g.player(One).battlefield.last().unwrap();
                assert_eq!(second.power_toughness(), Some((1, 1)));
                assert!(second.has_hexproof() && second.card.has_type("Artifact"));
                metamorph_state(&g, scenario, "copy-again", steel);
            }
            g.move_from_battlefield(One, copied_id, Destination::Hand)
                .unwrap();
            assert_eq!(g.player(One).hand[0].name, "Phyrexian Metamorph");
            metamorph_state(&g, scenario, "returned", physical);
        } else {
            g.resolve_top().unwrap();
            assert_eq!(g.player(One).graveyard[0].name, "Phyrexian Metamorph");
            metamorph_state(&g, scenario, "declined", physical);
        }
    }
}

#[test]
fn mirrormade_matches_aura_entry_with_or_without_a_legal_attachment() {
    let mut positive = Game::new([
        player(&["Forest", "Island", "Island", "Island", "Slippery Bogle"]),
        player(&[]),
    ]);
    positive.phase = Phase::Main1;
    let bogle = body(&positive, One, 4);
    cast(&mut positive, One, "Rancor", bogle.target());
    positive.add_card_to_zone(One, PlayerZone::Hand, card("Mirrormade"));
    positive.cast_main(0, Target::None).unwrap();
    positive.resolve_top().unwrap();
    let copy = positive.player(One).battlefield.last().unwrap();
    assert_eq!(copy.physical_card().name, "Mirrormade");
    assert_eq!(copy.enchanted, Some(bogle));
    let power = permanent(&positive, bogle)
        .unwrap()
        .power_toughness()
        .unwrap()
        .0;
    assert_eq!(power, 5);
    println!(
        "TRACE board-cost|copy-aura-attached|{}|{}|{}",
        copy.card.name,
        power,
        positive.stack_size()
    );

    let mut negative = Game::new([
        player(&["Island"; 3]),
        player(&["Island", "Island", "Grizzly Bears"]),
    ]);
    negative.phase = Phase::Main1;
    negative.active = Two;
    let bear = body(&negative, Two, 2);
    cast(&mut negative, Two, "Cartouche of Knowledge", bear.target());
    negative.resolve_top().unwrap();
    negative.active = One;
    negative.add_card_to_zone(One, PlayerZone::Hand, card("Mirrormade"));
    negative.cast_main(0, Target::None).unwrap();
    negative.resolve_top().unwrap();
    assert_eq!(negative.player(One).graveyard[0].name, "Mirrormade");
    assert_eq!(negative.player(One).battlefield.len(), 3);
    println!(
        "TRACE board-cost|copy-aura-no-attachment|{}|{}|{}",
        negative.player(One).graveyard[0].name,
        negative.player(One).hand.len(),
        negative.stack_size()
    );
}

fn kozilek_fixture(library: &[&str]) -> Game<'static> {
    let mut p = player(&["Wastes"; 4]);
    p.hand.push(card("Kozilek's Command"));
    let mut q = player(&["Ornithopter", "Grizzly Bears", "Hill Giant"]);
    q.library = library.iter().map(|name| card(name)).collect();
    let mut g = Game::new([p, q]);
    g.phase = Phase::Main1;
    g.add_card_to_zone(One, PlayerZone::Graveyard, card("Forest"));
    g.add_card_to_zone(Two, PlayerZone::Graveyard, card("Mountain"));
    g
}

fn kozilek_state(g: &Game, scenario: &str, step: &str) {
    let spawns = |seat| {
        g.player(seat)
            .battlefield
            .iter()
            .filter(|b| b.card.has_type("Spawn"))
            .count()
    };
    let exiled = |seat, name| g.player(seat).exile.iter().any(|c| c.name == name);
    println!(
        "TRACE board-cost|kozilek-{scenario}-{step}|{}|{}|{}|{}|{}|{}|{}|{}",
        g.stack_size(),
        spawns(One),
        spawns(Two),
        g.player(Two).hand.len(),
        g.player(Two).library.len(),
        exiled(Two, "Ornithopter"),
        exiled(One, "Forest"),
        exiled(Two, "Mountain"),
    );
}

#[test]
fn kozileks_command_resolves_all_four_modes_at_the_announced_x() {
    for (scenario, x) in [
        ("spawn-scry", 2),
        ("same-player", 2),
        ("two-exiles", 2),
        ("zero", 0),
        ("one-left", 2),
    ] {
        let mut g = kozilek_fixture(&["Island"]);
        let graveyard = |owner| Target::Graveyard {
            owner,
            first: g.player(owner).graveyard[0].graveyard_id.unwrap(),
            second: None,
        };
        let creature = Target::Creature {
            controller: Two,
            id: body(&g, Two, 0).id,
        };
        let modes = match scenario {
            "spawn-scry" => [
                ModeChoice::targeted(1, Two.into()),
                ModeChoice::targeted(0, One.into()),
            ],
            "same-player" => [
                ModeChoice::targeted(1, Two.into()),
                ModeChoice::targeted(0, Two.into()),
            ],
            "zero" => [
                ModeChoice::untargeted(3),
                ModeChoice::targeted(1, Two.into()),
            ],
            "one-left" => [
                ModeChoice::targeted(0, Two.into()),
                ModeChoice::targeted(2, creature),
            ],
            _ => [
                ModeChoice {
                    index: 3,
                    targets: vec![(graveyard(One), 1), (graveyard(Two), 1)],
                },
                ModeChoice::targeted(2, creature),
            ],
        };
        g.cast_modal_x(One, CastFrom::Hand(0), &modes, x).unwrap();
        assert_eq!(
            g.targeted_spell_mana_value(Target::Spell(g.top_spell_id().unwrap())),
            Some(2 + u32::from(x))
        );
        assert_eq!(
            g.player(One)
                .battlefield
                .iter()
                .filter(|body| body.tapped)
                .count(),
            2 + usize::from(x)
        );
        kozilek_state(&g, scenario, "cast");
        if scenario == "one-left" {
            g.move_from_battlefield(Two, 0, Destination::Hand).unwrap();
        }
        g.resolve_top().unwrap();
        kozilek_state(&g, scenario, "resolved");
        match scenario {
            "spawn-scry" => {
                assert_eq!(g.player(Two).hand[0].name, "Island");
                let spawns = &g.player(One).battlefield[4..];
                assert_eq!(spawns.len(), 2);
                assert!(spawns.iter().all(|body| {
                    body.power_toughness() == Some((0, 1))
                        && body
                            .card
                            .mana_abilities()
                            .any(|mana| mana.sacrifice == forge_native::mana::SacrificeCost::Source)
                }));
                assert_eq!(
                    g.player(Two)
                        .battlefield
                        .iter()
                        .filter(|b| b.card.has_type("Spawn"))
                        .count(),
                    2
                );
            }
            "same-player" => {
                assert_eq!(g.player(Two).hand[0].name, "Island");
                assert_eq!(g.player(One).battlefield.len(), 4);
                assert_eq!(
                    g.player(Two)
                        .battlefield
                        .iter()
                        .filter(|b| b.card.has_type("Spawn"))
                        .count(),
                    2
                );
            }
            "two-exiles" => {
                assert!(
                    g.player(Two)
                        .battlefield
                        .iter()
                        .all(|b| b.card.name != "Ornithopter")
                );
                assert!(g.player(One).exile.iter().any(|c| c.name == "Forest"));
                assert!(g.player(Two).exile.iter().any(|c| c.name == "Mountain"));
            }
            "zero" => {
                assert_eq!(g.player(Two).hand[0].name, "Island");
                assert_eq!(g.player(Two).graveyard[0].name, "Mountain");
            }
            _ => {
                assert_eq!(g.player(Two).hand[0].name, "Ornithopter");
                assert_eq!(
                    g.player(Two)
                        .battlefield
                        .iter()
                        .filter(|b| b.card.has_type("Spawn"))
                        .count(),
                    2
                );
            }
        }
    }
}

#[test]
fn kozileks_command_validates_targets_atomically_and_copies_keep_x() {
    let mut g = kozilek_fixture(&["Island"; 12]);
    let source = CastFrom::Hand(0);
    let target = |index| Target::Creature {
        controller: Two,
        id: body(&g, Two, index).id,
    };
    let (bear, giant) = (target(1), target(2));
    let spawn = ModeChoice::targeted(0, One.into());
    let exile_bear = ModeChoice::targeted(2, bear);
    let exile_giant = ModeChoice::targeted(2, giant);
    let grave = Target::Graveyard {
        owner: One,
        first: g.player(One).graveyard[0].graveyard_id.unwrap(),
        second: None,
    };
    for (choices, x) in [
        (vec![spawn.clone(), exile_bear.clone()], 1),
        (vec![spawn.clone(), exile_giant], 2),
        (vec![spawn.clone(), exile_bear.clone()], 3),
        (vec![spawn.clone(), ModeChoice::targeted(3, grave)], 0),
        (
            vec![
                spawn.clone(),
                ModeChoice {
                    index: 3,
                    targets: vec![(grave, 1); 2],
                },
            ],
            2,
        ),
        (vec![spawn.clone(), spawn.clone()], 2),
    ] {
        assert!(g.cast_modal_x(One, source, &choices, x).is_err());
        assert_eq!(g.stack_size(), 0);
        assert!(g.player(One).battlefield.iter().all(|b| !b.tapped));
        assert_eq!(g.player(One).hand[0].name, "Kozilek's Command");
    }
    g.cast_modal_x(One, source, &[spawn, exile_bear], 2)
        .unwrap();
    let original = Target::Spell(g.top_spell_id().unwrap());
    g.add_card_to_zone(Two, PlayerZone::Hand, card("Twincast"));
    g.cast_without_paying(Two, 0, original).unwrap();
    assert!(g.resolve_copy_spell_targets(&[Two.into(), giant]).is_err());
    g.resolve_copy_spell_targets(&[Two.into(), bear]).unwrap();
    g.resolve_stack().unwrap();
    for seat in [One, Two] {
        assert_eq!(
            g.player(seat)
                .battlefield
                .iter()
                .filter(|b| b.card.has_type("Spawn"))
                .count(),
            2
        );
    }
    assert_eq!(g.player(Two).exile[0].name, "Grizzly Bears");
}

#[test]
fn kozileks_command_scry_choice_is_made_before_draw_and_ai_casts_with_x() {
    let mut g = kozilek_fixture(&["Island", "Mountain", "Plains"]);
    g.cast_modal_x(
        One,
        CastFrom::Hand(0),
        &[
            ModeChoice::targeted(1, Two.into()),
            ModeChoice::untargeted(3),
        ],
        2,
    )
    .unwrap();
    assert!(
        g.resolve_top_with_library_choices(&[LibraryChoice::default()])
            .is_err()
    );
    assert_eq!(g.stack_size(), 1);
    g.resolve_top_with_library_choices(&[LibraryChoice {
        keep: vec![1],
        rest: vec![0],
    }])
    .unwrap();
    assert_eq!(g.player(Two).hand[0].name, "Mountain");
    assert_eq!(g.player(Two).library[0].name, "Plains");
    assert_eq!(g.player(Two).library[1].name, "Island");

    let g = kozilek_fixture(&["Island"; 12]);
    let candidates = simulation_candidates(&g, One);
    let first_graveyard_choice = candidates.iter().find_map(|play| {
        let PriorityPlay::Modal(_, modes) = &play.action else {
            return None;
        };
        modes.iter().find(|mode| mode.index == 3)
    });
    assert!(matches!(
        first_graveyard_choice.map(|choice| choice.targets.as_slice()),
        Some([(Target::Graveyard { owner: Two, .. }, 1)])
    ));
    assert!(candidates.iter().any(|play| {
        matches!(&play.action, PriorityPlay::Modal(..))
            && play.simulate(&g, One).is_ok_and(|after| {
                after
                    .player(Two)
                    .exile
                    .iter()
                    .any(|c| c.name == "Grizzly Bears")
            })
    }));
    let mut g = g;
    g.try_ai_cast(CastFrom::Hand(0), |_| Target::None).unwrap();
    let target = Target::Spell(g.top_spell_id().unwrap());
    assert_eq!(g.targeted_spell_mana_value(target), Some(4));
}

fn wastescape_trace(g: &Game, mode: &str, step: &str) {
    let has = |seat, name| {
        g.player(seat)
            .battlefield
            .iter()
            .any(|body| body.card.name == name)
    };
    println!(
        "TRACE board-cost|wastescape-{mode}-{step}|{}|{}|{}|{}|{}|{}",
        g.stack_size(),
        has(One, "Wastescape Battlemage"),
        has(Two, "Sol Ring"),
        has(Two, "Grizzly Bears"),
        g.player(Two)
            .exile
            .iter()
            .any(|card| card.name == "Sol Ring"),
        g.player(Two)
            .hand
            .iter()
            .any(|card| card.name == "Grizzly Bears")
    );
}

#[test]
fn wastescape_battlemage_resolves_each_paid_kicker_independently() {
    use forge_native::game::{KickerKind, KickerPayment};
    for (mode, first, second) in [
        ("none", false, false),
        ("green", true, false),
        ("blue", false, true),
        ("both", true, true),
        ("countered", true, true),
    ] {
        let mut g = wastescape_fixture(&["Forest", "Island", "Wastes", "Wastes", "Wastes"]);
        let own_artifact = g.add_card_to_zone(One, PlayerZone::Battlefield, card("Sol Ring"));
        let own = PermanentRef {
            controller: One,
            id: g
                .player(One)
                .battlefield
                .iter()
                .find(|b| b.card.game_id == Some(own_artifact))
                .unwrap()
                .id,
        };
        let payment = KickerPayment {
            first: u16::from(first),
            second,
        };
        g.cast_with_kickers(One, CastFrom::Hand(0), Target::None, payment)
            .unwrap();
        let spell = g.stack_cards().next().unwrap();
        assert_eq!(spell.times_kicked, u16::from(first) + u16::from(second));
        assert_eq!(spell.paid_kicker(KickerKind::First), first);
        assert_eq!(spell.paid_kicker(KickerKind::Second), second);
        assert_eq!(spell.printed_mana_value(), 2);
        assert_eq!(g.stack_size(), 1 + usize::from(first) + usize::from(second));
        if second {
            let bear = body(&g, Two, 1);
            assert!(
                g.choose_triggered_return_targets(&[body(&g, Two, 0)])
                    .is_err()
            );
            g.choose_triggered_return_targets(&[bear]).unwrap();
        }
        wastescape_trace(&g, mode, "cast");
        if mode == "countered" {
            let id = g.top_spell_id().unwrap();
            cast(&mut g, Two, "Counterspell", Target::Spell(id));
            wastescape_trace(&g, mode, "counter");
        }
        if second {
            g.resolve_top().unwrap();
            assert_eq!(g.player(Two).hand[0].name, "Grizzly Bears");
            wastescape_trace(&g, mode, "bounce");
        }
        if first {
            assert!(g.choose_cast_exile_targets(&[own]).is_err());
            g.resolve_top().unwrap();
            assert_eq!(g.player(Two).exile[0].name, "Sol Ring");
            wastescape_trace(&g, mode, "exile");
        }
        g.resolve_stack().unwrap();
        wastescape_trace(&g, mode, "finished");
    }
}

#[test]
fn wastescape_battlemage_combines_kicker_costs_and_rolls_back_an_unpayable_cast() {
    use forge_native::game::{KickerKind, KickerPayment};
    let mut g = wastescape_fixture(&["Forest", "Island", "Wastes", "Wastes"]);
    assert!(
        g.cast_with_kickers(
            One,
            CastFrom::Hand(0),
            Target::None,
            KickerPayment {
                first: 1,
                second: true
            }
        )
        .is_err()
    );
    assert_eq!(g.stack_size(), 0);
    assert_eq!(g.player(One).hand.len(), 1);
    assert!(g.player(One).battlefield.iter().all(|body| !body.tapped));
    g.try_ai_cast(CastFrom::Hand(0), |_| Target::None).unwrap();
    assert!(
        g.stack_cards()
            .next()
            .unwrap()
            .paid_kicker(KickerKind::First)
    );
    assert!(
        !g.stack_cards()
            .next()
            .unwrap()
            .paid_kicker(KickerKind::Second)
    );

    let mut blue = wastescape_fixture(&["Island", "Wastes", "Wastes", "Wastes"]);
    assert!(
        blue.cast_kicked(One, CastFrom::Hand(0), Target::None, 1)
            .is_err()
    );
    blue.try_ai_cast(CastFrom::Hand(0), |_| Target::None)
        .unwrap();
    let spell = blue.stack_cards().next().unwrap();
    assert!(!spell.paid_kicker(KickerKind::First));
    assert!(spell.paid_kicker(KickerKind::Second));
    blue.resolve_stack().unwrap();
    let battlemage = blue.player(One).battlefield.last().unwrap().id;
    blue.move_from_battlefield(One, battlemage, Destination::Hand)
        .unwrap();
    let returned = &blue.player(One).hand[0];
    assert_eq!(returned.times_kicked, 0);
    assert!(!returned.paid_kicker(KickerKind::Second));
}

#[test]
fn wastescape_battlemage_can_reverse_its_kicker_triggers() {
    use forge_native::game::KickerPayment;
    let mut g = wastescape_fixture(&["Forest", "Island", "Wastes", "Wastes", "Wastes"]);
    g.cast_with_kickers_and_trigger_order(
        One,
        CastFrom::Hand(0),
        Target::None,
        KickerPayment {
            first: 1,
            second: true,
        },
    )
    .unwrap();
    assert_eq!(g.pending_trigger_order().unwrap().entries.len(), 2);
    g.order_priority_triggers(One, &[1, 0]).unwrap();
    assert_eq!(
        g.triggered_zone_change_targets().unwrap(),
        vec![body(&g, Two, 0)]
    );
    g.resolve_top().unwrap();
    assert_eq!(g.player(Two).exile[0].name, "Sol Ring");
    g.resolve_top().unwrap();
    assert_eq!(g.player(Two).hand[0].name, "Grizzly Bears");
}

#[test]
fn wastescape_battlemage_can_pay_the_second_kicker_when_cast_for_free() {
    use forge_native::game::{KickerKind, KickerPayment};
    let mut g = wastescape_fixture(&["Omniscience", "Island", "Island"]);
    g.cast_with_kickers(
        One,
        CastFrom::Hand(0),
        Target::None,
        KickerPayment {
            first: 0,
            second: true,
        },
    )
    .unwrap();
    assert!(
        g.stack_cards()
            .next()
            .unwrap()
            .paid_kicker(KickerKind::Second)
    );
    assert!(
        g.player(One)
            .battlefield
            .iter()
            .filter(|body| body.card.is_land())
            .all(|body| body.tapped)
    );
    g.resolve_stack().unwrap();
    assert_eq!(g.player(Two).hand[0].name, "Grizzly Bears");
    assert_eq!(g.player(Two).battlefield[0].card.name, "Sol Ring");
}

#[test]
fn stormscape_battlemage_applies_only_the_kickers_paid_before_it_entered() {
    use forge_native::game::KickerPayment;
    for (first, second) in [(0, false), (1, false), (0, true), (1, true)] {
        let mut p = player(&[
            "Island", "Plains", "Swamp", "Wastes", "Wastes", "Wastes", "Wastes",
        ]);
        p.hand.push(card("Stormscape Battlemage"));
        let mut g = Game::new([p, player(&["Grizzly Bears", "Black Knight"])]);
        g.phase = Phase::Main1;
        g.cast_with_kickers(
            One,
            CastFrom::Hand(0),
            Target::None,
            KickerPayment { first, second },
        )
        .unwrap();
        assert_eq!(g.stack_size(), 1);
        g.resolve_top().unwrap();
        assert_eq!(g.stack_size(), usize::from(first) + usize::from(second));
        if second {
            assert!(g.choose_triggered_destroy_target(body(&g, Two, 1)).is_err());
            g.choose_triggered_destroy_target(body(&g, Two, 0)).unwrap();
        }
        g.resolve_stack().unwrap();
        assert_eq!(g.player(One).life, 20 + i32::from(first * 3));
        assert_eq!(
            g.player(Two)
                .graveyard
                .iter()
                .any(|card| card.name == "Grizzly Bears"),
            second
        );
    }
}

fn mycospawn_trace(g: &Game, mode: &str, step: &str) {
    let present = |seat, name| {
        g.player(seat)
            .battlefield
            .iter()
            .any(|body| body.card.name == name)
    };
    println!(
        "TRACE board-cost|mycospawn-{mode}-{step}|{}|{}|{}|{}|{}",
        g.stack_size(),
        present(One, "Wasteland"),
        present(One, "Sowing Mycospawn"),
        present(Two, "Island"),
        g.player(One).library.len()
    );
}

#[test]
fn mycospawn_searches_on_cast_and_exiles_a_land_if_kicked_even_if_countered() {
    for mode in ["unkicked", "kicked", "countered"] {
        let mut g = mycospawn_fixture();
        let kicked = mode != "unkicked";
        g.cast_kicked(One, CastFrom::Hand(0), Target::None, u16::from(kicked))
            .unwrap();
        assert_eq!(g.stack_size(), if kicked { 3 } else { 2 });
        if kicked {
            assert!(g.choose_cast_exile_targets(&[body(&g, Two, 1)]).is_err());
            g.choose_cast_exile_targets(&[body(&g, Two, 0)]).unwrap();
        }
        mycospawn_trace(&g, mode, "cast");
        if mode == "countered" {
            let spell = g.top_spell_id().unwrap();
            cast(&mut g, Two, "Counterspell", Target::Spell(spell));
            assert_eq!(g.stack_size(), 2);
            assert_eq!(g.player(One).graveyard[0].name, "Sowing Mycospawn");
            mycospawn_trace(&g, mode, "counter");
        }
        if kicked {
            g.resolve_top().unwrap();
            assert_eq!(g.player(Two).exile[0].name, "Island");
            mycospawn_trace(&g, mode, "exile");
        }
        assert!(g.resolve_fetch_land_choices([Some(0), None]).is_err());
        g.resolve_fetch_land_choices([Some(1), None]).unwrap();
        let fetched = g.player(One).battlefield.last().unwrap();
        assert_eq!(fetched.card.name, "Wasteland");
        assert!(!fetched.tapped);
        assert_eq!(g.player(One).library[0].name, "Grizzly Bears");
        mycospawn_trace(&g, mode, "search");
        g.resolve_stack().unwrap();
        mycospawn_trace(&g, mode, "finished");
    }
}

#[test]
fn mycospawn_can_order_its_triggers_and_rechecks_the_target_visit() {
    let mut g = mycospawn_fixture();
    g.cast_kicked_with_trigger_order(One, CastFrom::Hand(0), Target::None, 1)
        .unwrap();
    let order = g.pending_trigger_order().unwrap();
    assert_eq!(order.chooser, One);
    assert_eq!(order.entries.len(), 2);
    let spell = g.stack_cards().next().unwrap();
    assert!(
        order
            .entries
            .iter()
            .all(|entry| entry.source == spell.game_id)
    );
    g.order_priority_triggers(One, &[1, 0]).unwrap();
    g.resolve_fetch_land_choices([Some(1), None]).unwrap();
    let island = body(&g, Two, 0);
    g.move_from_battlefield(Two, island.id, Destination::Hand)
        .unwrap();
    g.put_from_hand_onto_battlefield(Two, 0).unwrap();
    g.resolve_stack().unwrap();
    assert!(g.player(Two).exile.is_empty());
    assert_eq!(
        g.player(Two).battlefield.last().unwrap().card.name,
        "Island"
    );
    assert_eq!(
        g.player(One).battlefield.last().unwrap().card.name,
        "Sowing Mycospawn"
    );
}

#[test]
fn mycospawn_requires_colorless_for_kicker_and_can_fail_to_find_land() {
    let mut p = player(&["Forest"; 6]);
    p.hand.push(card("Sowing Mycospawn"));
    p.library = vec![card("Grizzly Bears")];
    let mut g = Game::new([p, player(&[])]);
    g.phase = Phase::Main1;
    assert!(
        g.cast_kicked_with_trigger_order(One, CastFrom::Hand(0), Target::None, 1)
            .is_err()
    );
    assert!(g.player(One).battlefield.iter().all(|body| !body.tapped));
    assert_eq!(g.stack_size(), 0);
    g.cast_main(0, Target::None).unwrap();
    g.resolve_fetch_land_choices([None, None]).unwrap();
    g.resolve_top().unwrap();
    assert_eq!(g.player(One).library.len(), 1);
    assert_eq!(
        g.player(One).battlefield.last().unwrap().card.name,
        "Sowing Mycospawn"
    );
}

#[test]
fn mycospawn_ai_pays_kicker_and_each_trigger_can_be_countered_separately() {
    let mut setup = mycospawn_fixture();
    setup
        .try_ai_cast(CastFrom::Hand(0), |_| Target::None)
        .unwrap();
    assert_eq!(setup.stack_size(), 3);
    for (index, searched, exiled) in [(1, false, true), (2, true, false)] {
        let mut g = setup.clone();
        let (_, trigger) = g.stack_targets().nth(index).unwrap();
        cast(&mut g, Two, "Stifle", trigger);
        g.resolve_stack().unwrap();
        assert_eq!(
            g.player(One)
                .battlefield
                .iter()
                .any(|body| body.card.name == "Wasteland"),
            searched
        );
        assert_eq!(
            g.player(Two).exile.iter().any(|card| card.name == "Island"),
            exiled
        );
        assert_eq!(
            g.player(One).battlefield.last().unwrap().card.name,
            "Sowing Mycospawn"
        );
    }
}

fn cast_thought_knot(g: &mut Game<'static>) -> PermanentRef {
    let index = g.player(One).hand.len();
    g.add_card_to_zone(One, PlayerZone::Hand, card("Thought-Knot Seer"));
    g.cast_main(index, Target::None).unwrap();
    g.resolve_top().unwrap();
    body(g, One, g.player(One).battlefield.len() - 1)
}

fn thought_knot_trace(g: &Game, mode: &str, stage: &str) {
    let names = |cards: &[Card]| {
        let mut names: Vec<_> = cards.iter().map(|card| card.name).collect();
        names.sort_unstable();
        names.join(",")
    };
    let opponent = g.player(Two);
    println!(
        "TRACE board-cost|seer-{mode}-{stage}|{}|{}|{}|{}",
        g.stack_size(),
        names(&opponent.hand),
        names(&opponent.exile),
        opponent.library.len()
    );
}

#[test]
fn thought_knot_seer_reveals_nonlands_then_draws_on_each_kind_of_departure() {
    for (mode, to) in [
        ("hand", Destination::Hand),
        ("graveyard", Destination::Graveyard),
        ("exile", Destination::Exile),
        ("early", Destination::Exile),
        ("land-only", Destination::Hand),
    ] {
        let mut opponent = player(&[]);
        opponent.library = vec![card("Island")];
        opponent.hand.push(card("Forest"));
        let land_only = mode == "land-only";
        if !land_only {
            opponent.hand.push(card("Lightning Bolt"));
        }
        let mut g = Game::new([player(&["Wastes"; 4]), opponent]);
        g.phase = Phase::Main1;
        let seer = cast_thought_knot(&mut g);
        assert_eq!(g.opponent_trigger_target(), Some(Two));
        assert!(g.choose_opponent_trigger_target(One).is_err());
        assert!(g.resolve_revealed_exile(Some(0)).is_err());
        if !land_only {
            assert!(g.resolve_revealed_exile(None).is_err());
        }
        thought_knot_trace(&g, mode, "entered");
        if mode == "early" {
            g.move_from_battlefield(One, seer.id, to).unwrap();
            assert_eq!(g.stack_size(), 2);
            g.resolve_top().unwrap();
            thought_knot_trace(&g, mode, "draw-before-exile");
        }
        g.resolve_revealed_exile((!land_only).then_some(1)).unwrap();
        assert_eq!(g.player(Two).exile.len(), usize::from(!land_only));
        assert!(g.game_log(forge_native::game::GameLogVerbosity::High).any(
            |entry| matches!(entry, forge_native::game::GameLogEntry::Revealed {player: Two, name}
                if name == "Forest")
        ));
        thought_knot_trace(&g, mode, "revealed");
        if mode != "early" {
            g.move_from_battlefield(One, seer.id, to).unwrap();
            assert_eq!(g.opponent_trigger_target(), Some(Two));
            g.resolve_top().unwrap();
        }
        assert!(g.player(Two).hand.iter().any(|card| card.name == "Island"));
        assert_eq!(g.player(Two).exile.len(), usize::from(!land_only));
        thought_knot_trace(&g, mode, "finished");
    }
}

#[test]
fn thought_knot_seer_entry_and_departure_target_different_opponents() {
    use Seat::Three;
    let mut second = player(&[]);
    let mut third = player(&[]);
    second
        .hand
        .extend([card("Lightning Bolt"), card("Grizzly Bears")]);
    third.hand.push(card("Shock"));
    let mut g =
        Game::before_table_play(vec![player(&["Wastes"; 4]), second, third], One, &[None; 3])
            .unwrap();
    g.phase = Phase::Main1;
    let seer = cast_thought_knot(&mut g);
    g.choose_entry_card_target(Target::Player(Two)).unwrap();
    g.move_from_battlefield(One, seer.id, Destination::Exile)
        .unwrap();
    g.choose_opponent_trigger_target(Three).unwrap();
    g.resolve_top().unwrap();
    g.resolve_revealed_exile(Some(1)).unwrap();
    assert_eq!(g.player(Two).hand[0].name, "Lightning Bolt");
    assert_eq!(g.player(Two).exile[0].name, "Grizzly Bears");
    assert_eq!(g.player(Three).hand.len(), 2);
    assert_eq!(g.player(Three).hand[1].name, "Island");
}

#[test]
fn thought_knot_seer_triggers_can_be_countered_or_lose_their_target() {
    for leave in [false, true] {
        for protection in [false, true] {
            let mut opponent = player(&[]);
            opponent.hand.push(card("Lightning Bolt"));
            let mut g = Game::new([player(&["Wastes"; 4]), opponent]);
            g.phase = Phase::Main1;
            let seer = cast_thought_knot(&mut g);
            if leave {
                g.resolve_top().unwrap();
                g.move_from_battlefield(One, seer.id, Destination::Hand)
                    .unwrap();
            }
            let (_, target) = g.stack_targets().next_back().unwrap();
            if protection {
                cast(&mut g, Two, "Teferi's Protection", Target::None);
                assert!(g.choose_opponent_trigger_target(Two).is_err());
                g.resolve_top().unwrap();
            } else {
                cast(&mut g, Two, "Stifle", target);
            }
            assert_eq!(g.stack_size(), 0);
            assert_eq!(g.player(Two).library.len(), 12);
            assert_eq!(g.player(Two).hand.len(), usize::from(!leave));
        }
    }
}

#[test]
fn thought_knot_seer_applies_trigger_modifiers_and_ignores_phasing() {
    for (modifier, entry_triggers, death_triggers) in [
        ("Panharmonicon", 2, 1),
        ("Teysa Karlov", 1, 2),
        ("Hushbringer", 0, 0),
    ] {
        let mut p = player(&["Wastes"; 4]);
        p.put_in_play(card(modifier));
        let mut g = Game::new([p, player(&[])]);
        g.phase = Phase::Main1;
        let seer = cast_thought_knot(&mut g);
        assert_eq!(g.stack_size(), entry_triggers, "{modifier}");
        g.resolve_stack().unwrap();
        let mut phased = g.clone();
        phased.phase_out(seer).unwrap();
        assert_eq!(phased.stack_size(), 0);
        g.move_from_battlefield(One, seer.id, Destination::Graveyard)
            .unwrap();
        assert_eq!(g.stack_size(), death_triggers, "{modifier}");
        g.resolve_stack().unwrap();
        assert_eq!(g.player(Two).hand.len(), death_triggers);
    }
}

#[test]
fn eye_of_ugin_tutors_one_colorless_creature_even_if_eye_leaves_play() {
    let mut p = player(&["Eye of Ugin"]);
    for _ in 0..7 {
        p.put_in_play(card("Wastes"));
    }
    p.library = ["Darksteel Myr", "Forest", "Grizzly Bears"]
        .map(card)
        .to_vec();
    let mut g = Game::new([p, player(&[])]);
    g.phase = Phase::Main1;
    let eye = body(&g, One, 0);
    g.activate_board_ability(play(eye, 0, Targets::All))
        .unwrap();
    assert!(g.player(One).battlefield.iter().all(|body| body.tapped));
    println!(
        "TRACE board-cost|eye-tutor-paid|{}|{}",
        g.player(One)
            .battlefield
            .iter()
            .filter(|body| body.tapped)
            .count(),
        g.stack_size()
    );
    for depths in [&[0][..], &[1], &[0, 2]] {
        assert!(g.resolve_library_tutor(depths, Some(0)).is_err());
    }
    assert_eq!(g.stack_size(), 1);
    let mut miss = g.clone();
    miss.resolve_library_tutor(&[], None).unwrap();
    assert!(miss.player(One).hand.is_empty());
    assert_eq!(miss.player(One).library.len(), 3);

    let mut countered = g.clone();
    let (_, target) = countered.stack_targets().next().unwrap();
    cast(&mut countered, Two, "Stifle", target);
    assert_eq!(countered.stack_size(), 0);
    assert_eq!(countered.player(One).library.len(), 3);
    assert!(countered.player(One).hand.is_empty());

    g.move_from_battlefield(One, eye.id, Destination::Graveyard)
        .unwrap();
    g.resolve_library_tutor(&[2], Some(0)).unwrap();
    assert_eq!(g.player(One).hand[0].name, "Darksteel Myr");
    assert_eq!(g.player(One).library.len(), 2);
    println!(
        "TRACE board-cost|eye-tutor-resolved|{}|{}|{}",
        g.player(One).hand[0].name,
        g.player(One).library.len(),
        g.stack_size()
    );
    assert!(g.game_log(forge_native::game::GameLogVerbosity::High).any(
        |entry| matches!(entry, forge_native::game::GameLogEntry::Revealed {player: One, name}
            if name == "Darksteel Myr")
    ));
}

#[test]
fn eye_of_ugin_discounts_only_its_controllers_colorless_eldrazi() {
    use forge_native::mana::Color;
    for (label, seat, name, succeeds) in [
        ("devoid", One, "Eldrazi Skyspawner", true),
        ("opponent", Two, "Eldrazi Skyspawner", false),
        ("bear", One, "Grizzly Bears", false),
        ("myr", One, "Darksteel Myr", false),
    ] {
        let mut g = Game::new([
            player(&["Eye of Ugin", "Tropical Island"]),
            player(&["Island"]),
        ]);
        g.active = seat;
        g.phase = Phase::Main1;
        g.add_card_to_zone(seat, PlayerZone::Hand, card(name));
        let cast = g.cast_main(0, Target::None).is_ok();
        assert_eq!(cast, succeeds, "{seat:?} {name}");
        println!(
            "TRACE board-cost|eye-cast-{label}|{cast}|{}",
            g.stack_size()
        );
        if succeeds {
            let spell = g.stack_cards().next().unwrap();
            assert_eq!(spell.colors, 0);
            assert_eq!(spell.cast_mana.count(Color::Blue), 1);
        }
    }
    let mut g = Game::new([player(&["Eye of Ugin", "Forest"]), player(&[])]);
    g.phase = Phase::Main1;
    g.add_card_to_zone(One, PlayerZone::Hand, card("Nest Invader"));
    assert!(g.cast_main(0, Target::None).is_err());
    assert!(g.player(One).battlefield.iter().all(|body| !body.tapped));
}

#[test]
fn lodestone_golem_taxes_nonartifact_spells_for_either_player() {
    for seat in [One, Two] {
        let mut g = Game::new([
            player(&["Lodestone Golem", "Forest", "Wastes"]),
            player(&["Forest", "Wastes"]),
        ]);
        g.active = seat;
        g.phase = Phase::Main1;
        g.add_card_to_zone(seat, PlayerZone::Hand, card("Grizzly Bears"));
        g.add_card_to_zone(seat, PlayerZone::Hand, card("Iron Myr"));
        let label = if seat == One {
            "controller"
        } else {
            "opponent"
        };
        let bear = g.cast_main(0, Target::None).is_ok();
        assert!(!bear);
        assert!(g.player(seat).battlefield.iter().all(|body| !body.tapped));
        let myr = g.cast_main(1, Target::None).is_ok();
        assert!(myr);
        assert_eq!(g.stack_cards().next().unwrap().name, "Iron Myr");
        println!(
            "TRACE board-cost|lodestone-{label}|{bear}|{myr}|{}",
            g.stack_size()
        );
    }
}

#[test]
fn devoted_druid_pays_its_counter_cost_before_untapping() {
    use forge_native::mana::Color;
    for (label, own, foe, repeats, counters) in [
        ("plain", None, None, 1, 1),
        ("vizier", Some("Vizier of Remedies"), None, 3, 0),
        ("opponent", None, Some("Vizier of Remedies"), 1, 1),
        (
            "solemnity",
            Some("Vizier of Remedies"),
            Some("Solemnity"),
            0,
            0,
        ),
        ("melira", Some("Melira, Sylvok Outcast"), None, 0, 0),
    ] {
        let mut p = player(&["Devoted Druid"]);
        if let Some(name) = own {
            p.put_in_play(card(name));
        }
        let mut q = player(&[]);
        if let Some(name) = foe {
            q.put_in_play(card(name));
        }
        let mut g = Game::new([p, q]);
        g.phase = Phase::Main1;
        let druid = body(&g, One, 0);
        let untap = play(druid, 0, Targets::All);
        for i in 1..=repeats.max(1) {
            g.activate_mana(One, druid.id, Color::Green, None).unwrap();
            let activated = g.activate_board_ability(untap).is_ok();
            assert_eq!(activated, repeats > 0);
            let host = permanent(&g, druid).unwrap();
            assert_eq!((host.tapped, host.minus_one_counters), (true, counters));
            assert_eq!(g.player(One).mana_pool.len(), i);
            assert_eq!(g.stack_size(), usize::from(activated));
            println!(
                "TRACE board-cost|druid-{label}-{i}-paid|{activated}|{}|{}|{i}",
                host.tapped, host.minus_one_counters
            );
            if activated {
                g.resolve_top().unwrap();
                let host = permanent(&g, druid).unwrap();
                assert_eq!((host.tapped, host.minus_one_counters), (false, counters));
                println!(
                    "TRACE board-cost|druid-{label}-{i}-resolved|{activated}|{}|{}|{i}",
                    host.tapped, host.minus_one_counters
                );
            }
        }
        if label == "plain" {
            g.activate_mana(One, druid.id, Color::Green, None).unwrap();
            g.activate_board_ability(untap).unwrap();
            assert!(permanent(&g, druid).is_none());
            assert_eq!(g.stack_size(), 1);
            g.resolve_top().unwrap();
            assert_eq!(g.player(One).graveyard[0].name, "Devoted Druid");
        }
    }
}

#[test]
fn viziers_reduce_a_single_multi_counter_event_once_each() {
    for count in 0..=2 {
        let mut p = player(&["Champion of the Weird", "Hill Giant"]);
        for _ in 0..count {
            p.put_in_play(card("Vizier of Remedies"));
        }
        let mut g = Game::new([p, player(&["Hill Giant"])]);
        g.phase = Phase::Main1;
        let champion = body(&g, One, 0);
        let cost = body(&g, One, 1);
        let target = body(&g, Two, 0);
        g.activate_player_ability_blighting(One, champion.id, Two, cost.id)
            .unwrap();
        assert_eq!(permanent(&g, cost).unwrap().minus_one_counters, 2 - count);
        g.resolve_player_blight(target.id).unwrap();
        assert_eq!(permanent(&g, target).unwrap().minus_one_counters, 2);
    }
}

#[test]
fn the_same_untap_cost_works_with_prevention_and_discard() {
    let mut foe = player(&[]);
    foe.hand = vec![card("Island"), card("Forest")];
    let mut g = Game::new([
        player(&["Vizier of Remedies", "Barrenton Medic", "Cinderhaze Wretch"]),
        foe,
    ]);
    g.phase = Phase::Main1;
    let medic = body(&g, One, 1);
    let wretch = body(&g, One, 2);
    for _ in 0..2 {
        g.activate_player_ability(One, wretch.id, Two).unwrap();
        g.resolve_top().unwrap();
        g.activate_board_ability(play(wretch, 0, Targets::All))
            .unwrap();
        g.resolve_top().unwrap();
    }
    assert!(g.player(Two).hand.is_empty());
    g.active = Two;
    assert!(g.activate_player_ability(One, wretch.id, Two).is_err());
    for _ in 0..2 {
        g.activate_prevention(One, medic.id, Target::Player(One))
            .unwrap();
        g.resolve_top().unwrap();
        g.activate_board_ability(play(medic, 0, Targets::All))
            .unwrap();
        g.resolve_top().unwrap();
    }
    cast(&mut g, Two, "Shock", Target::Player(One));
    assert_eq!(g.player(One).life, 20);
    assert!(
        g.player(One)
            .battlefield
            .iter()
            .all(|b| b.minus_one_counters == 0)
    );
}

#[test]
fn ai_converts_devoted_druid_and_vizier_mana_into_lethal_ballista_damage() {
    use forge_native::game::{Outcome, mana_loops};
    let mut p = player(&["Devoted Druid", "Vizier of Remedies"]);
    p.hand.push(card("Walking Ballista"));
    let mut q = player(&[]);
    q.life = 3;
    let mut g = Game::new([p, q]);
    g.phase = Phase::Main1;
    let mut taps = 0;
    for _ in 0..24 {
        if g.outcome != Outcome::InProgress {
            break;
        }
        let choice = choose_priority_play(&mut g, One, AiPolicy::default()).unwrap();
        if matches!(
            choice,
            PriorityPlay::ManaLoop(mana_loops::Play::TapCreature { .. })
        ) {
            taps += 1;
        }
        g.play_priority_action(One, choice).unwrap();
        g.resolve_stack().unwrap();
    }
    assert_eq!(g.outcome, Outcome::Win(One));
    assert_eq!(taps, 6);
    assert_eq!(g.player(One).battlefield[0].minus_one_counters, 0);
}

#[test]
fn decree_of_silence_sacrifices_after_the_third_counter_unless_solemnity_blocks_counters() {
    use forge_native::game::StatCounter;
    for solemnity in [false, true] {
        let mut controller = player(&["Decree of Silence"]);
        if solemnity {
            controller.put_in_play(card("Solemnity"));
        }
        let mut g = Game::new([controller, player(&[])]);
        g.phase = Phase::Main1;
        let decree = body(&g, One, 0);
        for count in 1..=4 {
            g.add_card_to_zone(Two, PlayerZone::Hand, card("Shock"));
            g.cast_without_paying(Two, 0, Target::Player(One)).unwrap();
            let queued = g.stack_size();
            g.resolve_stack().unwrap();
            let life = g.player(One).life;
            let present = permanent(&g, decree);
            let depletion = present.map_or(0, |p| p.counter_count(StatCounter::Depletion));
            assert_eq!(queued, if solemnity || count < 4 { 2 } else { 1 });
            assert_eq!(life, if solemnity || count < 4 { 20 } else { 18 });
            assert_eq!(present.is_some(), solemnity || count < 3);
            assert_eq!(depletion, if solemnity || count >= 3 { 0 } else { count });
            println!(
                "TRACE board-cost|decree-{solemnity}-{count}|{queued}|{life}|{}|{depletion}",
                present.is_some()
            );
        }
    }
}

#[test]
fn spell_cast_reveal_counters_from_the_top_card_at_resolution() {
    for (branch, top_card, spell, x, countered) in [
        ("match", "Lightning Bolt", "Shock", 0, true),
        ("miss", "Island", "Shock", 0, false),
        ("decline", "Lightning Bolt", "Shock", 0, false),
        ("departed", "Lightning Bolt", "Shock", 0, true),
        ("top", "Island", "Shock", 0, true),
        ("paid-x", "Glorious Anthem", "Banefire", 2, true),
    ] {
        let mut p = player(&["Counterbalance"]);
        p.library = vec![card(top_card)];
        if branch == "top" {
            p.put_in_play(card("Sensei's Divining Top"));
        }
        let mut g = Game::with_starting_player([p, player(&["Mountain"; 3])], Two);
        g.phase = Phase::Main1;
        g.add_card_to_zone(Two, PlayerZone::Hand, card(spell));
        g.cast_with_priority(Two, CastFrom::Hand(0), Target::Player(One), x)
            .unwrap();
        let queued = g.stack_size();
        assert_eq!(queued, 2);
        assert!(g.player(One).public_library_top().is_none());
        match branch {
            "departed" => {
                g.move_from_battlefield(One, body(&g, One, 0).id, Destination::Hand)
                    .unwrap();
            }
            "top" => {
                g.activate_top_draw(body(&g, One, 1)).unwrap();
                g.resolve_top().unwrap();
                assert_eq!(g.player(One).hand[0].name, "Island");
            }
            _ => {}
        }
        if branch == "decline" {
            g.resolve_top_spell_counter(false).unwrap();
        } else {
            g.resolve_top().unwrap();
        }
        let left = g.stack_size();
        assert_eq!(left, usize::from(!countered));
        assert_eq!(
            g.player(One).public_library_top().map(|card| card.name),
            match branch {
                "decline" => None,
                "top" => Some("Sensei's Divining Top"),
                _ => Some(top_card),
            }
        );
        g.resolve_stack().unwrap();
        let expected = if countered { 20 } else { 18 };
        assert_eq!(g.player(One).life, expected);
        assert_eq!(g.player(Two).graveyard.len(), 1);
        assert_eq!(g.player(One).library.len(), 1);
        println!(
            "TRACE board-cost|counterbalance-{branch}|{queued}|{left}|{expected}|{}",
            g.player(One).library.last().unwrap().name
        );
    }
}

#[test]
fn reveal_counter_matches_forges_zero_value_for_an_empty_library() {
    let mut defender = player(&["Counterbalance"]);
    defender.library.clear();
    let mut caster = player(&[]);
    caster.hand.push(card("Mox Pearl"));
    let mut g = Game::with_starting_player([defender, caster], Two);
    g.phase = Phase::Main1;
    g.cast_with_priority(Two, CastFrom::Hand(0), Target::None, 0)
        .unwrap();
    let queued = g.stack_size();
    assert_eq!(queued, 2);
    g.resolve_top().unwrap();
    assert_eq!(g.stack_size(), 0);
    assert_eq!(g.player(Two).graveyard[0].name, "Mox Pearl");
    assert!(g.player(One).public_library_top().is_none());
    println!(
        "TRACE board-cost|counterbalance-empty-library|{queued}|{}",
        g.stack_size()
    );
}

#[test]
fn cast_counters_create_tokens_based_on_the_announced_spell() {
    for (branch, caster, spell, x, queued, left, count) in [
        ("dovescape-x", Two, "Banefire", 2, 2, 0, 3),
        (
            "dovescape-uncounterable",
            Two,
            "Volcanic Fallout",
            0,
            2,
            1,
            3,
        ),
        ("dovescape-creature", Two, "Grizzly Bears", 0, 1, 1, 0),
        ("goby-reduced", One, "Banefire", 2, 2, 0, 2),
        ("goby-opponent", Two, "Shock", 0, 1, 1, 0),
    ] {
        let goby = branch.starts_with("goby-");
        let mut players = [
            player(&[if goby {
                "Grandmother Goby"
            } else {
                "Dovescape"
            }]),
            player(&[]),
        ];
        let p = &mut players[caster as usize];
        for _ in 0..if x > 0 { 2 } else { 3 } {
            p.put_in_play(card("Mountain"));
        }
        for _ in 0..2 {
            p.put_in_play(card("Forest"));
        }
        if x > 0 {
            p.put_in_play(card("Goblin Electromancer"));
        }
        p.hand.push(card(spell));
        let mut g = Game::with_starting_player(players, caster);
        g.phase = Phase::Main1;
        let target = match spell {
            "Shock" | "Banefire" => Target::Player(caster.opponent()),
            _ => Target::None,
        };
        g.cast_with_priority(caster, CastFrom::Hand(0), target, x)
            .unwrap();
        assert_eq!(g.stack_size(), queued);
        if queued > 1 {
            g.resolve_top().unwrap();
        }
        let token_type = if goby { "Merfolk" } else { "Bird" };
        let tokens = g
            .player(caster)
            .battlefield
            .iter()
            .filter(|b| b.card.is_token && b.card.has_type(token_type))
            .count();
        assert_eq!(tokens, count, "{branch}");
        assert!(
            !g.player(caster.opponent())
                .battlefield
                .iter()
                .any(|b| b.card.is_token)
        );
        assert_eq!(g.stack_size(), left);
        println!("TRACE board-cost|cast-counter-{branch}|{queued}|{left}|{tokens}");
    }
}

#[test]
fn cast_trigger_tokens_apply_their_own_activated_and_blocking_rules() {
    use forge_native::game::{Attack, StatCounter};
    let mut p = player(&["Mona Lisa, Ever Adaptable", "Forest", "Forest", "Forest"]);
    p.hand.push(card("Grizzly Bears"));
    let mut g = Game::new([p, player(&[])]);
    g.phase = Phase::Main1;
    g.cast_main(0, Target::None).unwrap();
    g.resolve_stack().unwrap();
    let find = |name| {
        g.player(One)
            .battlefield
            .iter()
            .position(|b| b.card.name == name)
            .unwrap()
    };
    let mutagen = body(&g, One, find("Mutagen Token"));
    let bear = body(&g, One, find("Grizzly Bears"));
    g.activate_board_ability(play(mutagen, 0, Targets::One(bear)))
        .unwrap();
    assert!(permanent(&g, mutagen).is_none());
    g.resolve_top().unwrap();
    let count = permanent(&g, bear)
        .unwrap()
        .counter_count(StatCounter::Plus);
    assert_eq!(count, 1);
    println!(
        "TRACE board-cost|mutagen-activate|{}|{count}",
        permanent(&g, mutagen).is_some()
    );

    let mut p = player(&["Pinnacle Emissary"]);
    p.hand.push(card("Mox Pearl"));
    let mut attackers = player(&["Hill Giant", "Air Elemental"]);
    for body in &mut attackers.battlefield {
        body.summoning_sick = false;
    }
    let mut g = Game::new([p, attackers]);
    g.phase = Phase::Main1;
    g.cast_main(0, Target::None).unwrap();
    g.resolve_stack().unwrap();
    let drone = g
        .player(One)
        .battlefield
        .iter()
        .position(|b| b.card.name == "Drone Token")
        .unwrap();
    g.active = Two;
    g.phase = Phase::Combat;
    g.begin_attacks(&[0, 1], |_| false).unwrap();
    let can_block = |attacker| {
        g.clone()
            .finish_declared_blocks(&[
                Attack {
                    attacker,
                    blockers: vec![drone],
                },
                Attack {
                    attacker: 1 - attacker,
                    blockers: Vec::new(),
                },
            ])
            .is_ok()
    };
    let (ground, flying) = (can_block(0), can_block(1));
    assert_eq!((ground, flying), (false, true));
    println!("TRACE board-cost|drone-blocks|{ground}|{flying}");
}

#[test]
fn chain_of_smog_changes_controller_and_keeps_each_players_discard_choice() {
    let mut p = player(&["Swamp", "Swamp"]);
    p.hand = ["Chain of Smog", "Forest", "Island"].map(card).into();
    let mut q = player(&[]);
    q.hand = ["Forest", "Plains", "Mountain"].map(card).into();
    let mut g = Game::new([p, q]);
    g.phase = Phase::Main1;
    g.cast_main(0, Target::Player(Two)).unwrap();
    let original = g.top_spell_id().unwrap();
    assert!(
        g.resolve_free_chain_copy(Some(Target::Player(One)), Some(&[0, 0]))
            .is_err()
    );
    assert!(
        g.resolve_free_chain_copy(Some(Target::None), Some(&[0, 2]))
            .is_err()
    );
    assert_eq!(g.top_spell_id(), Some(original));
    assert_eq!(g.player(Two).hand.len(), 3);
    g.resolve_free_chain_copy(Some(Target::Player(One)), Some(&[0, 2]))
        .unwrap();
    let copy = g.top_spell_id().unwrap();
    assert_ne!(copy, original);
    assert_eq!(g.stack_targets().next(), Some((Two, Target::Spell(copy))));
    assert_eq!(g.spell_on_stack(copy).unwrap().1, Target::Player(One));
    assert_eq!(g.player(Two).hand[0].name, "Plains");
    println!(
        "TRACE board-cost|smog-retarget|{}|{}|{}",
        g.stack_size(),
        g.player(One).hand.len(),
        g.player(Two).hand[0].name
    );
    g.resolve_free_chain_copy(None, Some(&[0, 1])).unwrap();
    assert!(g.player(One).hand.is_empty());
    assert_eq!(g.player(One).graveyard.len(), 3);
    assert_eq!(
        g.player(One)
            .graveyard
            .iter()
            .filter(|c| c.name == "Chain of Smog")
            .count(),
        1
    );
    assert_eq!(g.player(Two).graveyard.len(), 2);
    println!(
        "TRACE board-cost|smog-decline|{}|{}|{}",
        g.stack_size(),
        g.player(One).graveyard.len(),
        g.player(Two).graveyard.len()
    );
}

#[test]
fn chain_of_smog_can_copy_after_discarding_the_last_card_and_win_with_magecraft() {
    use forge_native::game::Outcome;
    let mut p = player(&["Witherbloom Apprentice", "Swamp", "Swamp"]);
    p.hand = ["Chain of Smog", "Forest"].map(card).into();
    let mut q = player(&[]);
    q.life = 4;
    let mut g = Game::new([p, q]);
    g.phase = Phase::Main1;
    g.cast_main(0, Target::Player(One)).unwrap();
    g.resolve_top().unwrap();
    assert_eq!(g.player(Two).life, 3);
    for copies in 1..=3 {
        g.resolve_free_chain_copy(Some(Target::Player(One)), None)
            .unwrap();
        assert_eq!(g.stack_size(), 2);
        g.resolve_top().unwrap();
        assert_eq!(g.player(Two).life, 3 - copies);
        assert_eq!(g.player(One).life, 21 + copies);
        assert!(g.player(One).hand.is_empty());
        println!(
            "TRACE board-cost|smog-magecraft-{copies}|{}|{}|{}",
            g.stack_size(),
            g.player(One).life,
            g.player(Two).life
        );
    }
    assert_eq!(g.storm_count(), 1);
    assert_eq!(g.outcome, Outcome::Win(One));
}

#[test]
fn chain_of_acid_allows_a_copy_when_the_original_target_survives() {
    let mut p = player(&["Forest", "Forest", "Forest", "Forest", "Sol Ring"]);
    p.hand.push(card("Chain of Acid"));
    let mut g = Game::new([p, player(&["Darksteel Citadel", "Grizzly Bears"])]);
    g.phase = Phase::Main1;
    let citadel = body(&g, Two, 0);
    let ring = body(&g, One, 4);
    g.cast_main(0, citadel.target()).unwrap();
    assert!(
        g.resolve_free_chain_copy(Some(body(&g, Two, 1).target()), None)
            .is_err()
    );
    assert!(permanent(&g, citadel).is_some());
    g.resolve_free_chain_copy(Some(ring.target()), None)
        .unwrap();
    assert_eq!(g.stack_targets().next().unwrap().0, Two);
    assert_eq!(
        g.spell_on_stack(g.top_spell_id().unwrap()).unwrap().1,
        ring.target()
    );
    g.resolve_free_chain_copy(None, None).unwrap();
    let survived = permanent(&g, citadel).is_some();
    let lost = permanent(&g, ring).is_none();
    assert!(survived && lost);
    assert_eq!(g.stack_size(), 0);
    println!(
        "TRACE board-cost|acid-indestructible|{survived}|{lost}|{}",
        g.stack_size()
    );
}

#[test]
fn chain_of_plasma_offers_the_damaged_creatures_controller_a_discard() {
    let mut p = player(&["Mountain", "Mountain"]);
    p.hand.push(card("Chain of Plasma"));
    let mut q = player(&["Grizzly Bears"]);
    q.hand.push(card("Forest"));
    let mut g = Game::new([p, q]);
    g.phase = Phase::Main1;
    let bear = body(&g, Two, 0);
    g.cast_main(0, bear.target()).unwrap();
    assert!(
        g.resolve_discard_to_copy(Some(1), Some(Target::Player(One)))
            .is_err()
    );
    assert_eq!(permanent(&g, bear).unwrap().marked_damage(), 0);
    assert_eq!(g.player(Two).hand.len(), 1);
    g.resolve_discard_to_copy(Some(0), Some(Target::Player(One)))
        .unwrap();
    assert!(permanent(&g, bear).is_none());
    assert!(g.player(Two).hand.is_empty());
    assert_eq!(g.stack_targets().next().unwrap().0, Two);
    println!(
        "TRACE board-cost|plasma-retarget|{}|{}|{}",
        g.stack_size(),
        g.player(One).life,
        g.player(Two).graveyard.len()
    );
    g.resolve_discard_to_copy(None, None).unwrap();
    assert_eq!(g.player(One).life, 17);
    assert_eq!(g.stack_size(), 0);
    println!(
        "TRACE board-cost|plasma-decline|{}|{}",
        g.stack_size(),
        g.player(One).life
    );
}

#[test]
fn counter_cost_and_mana_ability_cannot_spend_the_same_counter() {
    let reservoir = parse_card(concat!(
        "Name:Counter Reservoir\nManaCost:1\nTypes:Artifact\n",
        "A:AB$ Mana | Cost$ T SubCounter<1/CHARGE> | Produced$ U | Amount$ 1\n",
        "A:AB$ GainLife | Cost$ U SubCounter<1/CHARGE> | LifeAmount$ 2\n",
        "Oracle:{T}, Remove a charge counter: Add {U}.\\n{U}, Remove a charge counter: You gain 2 life.\n"
    )).unwrap();
    let mut p = player(&[]);
    p.put_in_play(reservoir);
    p.battlefield[0].charge_counters = 1;
    let mut second = p.clone();
    second.battlefield[0].charge_counters = 2;
    let mut g = Game::new([p, Player::default()]);
    g.phase = Phase::Main1;
    let ability = play(body(&g, One, 0), 0, Targets::All);
    assert!(g.activate_board_ability(ability).is_err());
    assert_eq!(g.player(One).battlefield[0].charge_counters, 1);
    assert!(!g.player(One).battlefield[0].tapped);

    let mut two_counters = Game::new([second, Player::default()]);
    two_counters.phase = Phase::Main1;
    two_counters.activate_board_ability(ability).unwrap();
    assert_eq!(two_counters.player(One).battlefield[0].charge_counters, 0);
    assert!(two_counters.player(One).battlefield[0].tapped);
    two_counters.resolve_top().unwrap();
    assert_eq!(two_counters.player(One).life, 22);

    g.add_card_to_zone(One, PlayerZone::Battlefield, card("Island"));
    g.activate_board_ability(ability).unwrap();
    assert_eq!(g.player(One).battlefield[0].charge_counters, 0);
    assert!(!g.player(One).battlefield[0].tapped);
    assert!(g.player(One).battlefield[1].tapped);
}

#[test]
fn the_ai_moves_a_counter_from_a_spike_in_response_to_lethal_damage() {
    let mut g = Game::new([
        player(&["Spike Feeder", "Grizzly Bears", "Forest", "Forest"]),
        player(&["Mountain"]),
    ]);
    g.phase = Phase::Main1;
    let spike = body(&g, One, 0);
    let bear = body(&g, One, 1);
    let transfer = play(spike, 0, Targets::One(bear));
    let before = choose_priority_play(&mut g, One, AiPolicy::default())
        == Some(PriorityPlay::BoardAbility(transfer));
    assert!(!before);
    g.add_card_to_zone(Two, PlayerZone::Hand, card("Shock"));
    g.cast_without_paying(Two, 0, spike.target()).unwrap();
    let response = choose_priority_play(&mut g, One, AiPolicy::default());
    assert_eq!(response, Some(PriorityPlay::BoardAbility(transfer)));
    g.activate_board_ability(transfer).unwrap();
    g.resolve_stack().unwrap();
    let spike_lives = permanent(&g, spike).is_some();
    let counters = permanent(&g, bear).unwrap().plus_one_counters;
    assert!(!spike_lives);
    assert_eq!(counters, 1);
    println!("TRACE board-cost|counter-transfer|{before}|true|true|{spike_lives}|{counters}");
}

#[test]
fn land_draw_abilities_check_their_requirements_and_count_the_hand_after_drawing() {
    let mut p = player(&["Castle Locthwain", "Swamp", "Swamp", "Swamp"]);
    p.hand.push(card("Forest"));
    let mut g = Game::new([p, Player::default()]);
    g.phase = Phase::Main1;
    let castle = play(body(&g, One, 0), 0, Targets::All);
    g.activate_board_ability(castle).unwrap();
    assert_eq!(g.player(One).life, 20);
    assert_eq!(g.player(One).hand.len(), 1);
    g.resolve_top().unwrap();
    assert_eq!(g.player(One).hand.len(), 2);
    assert_eq!(g.player(One).life, 18);

    let mut g = Game::new([
        player(&["Bonders' Enclave", "Island", "Island", "Island"]),
        Player::default(),
    ]);
    g.phase = Phase::Main1;
    let enclave = play(body(&g, One, 0), 0, Targets::All);
    assert!(g.activate_board_ability(enclave).is_err());
    assert!(g.player(One).battlefield.iter().all(|b| !b.tapped));
    g.add_card_to_zone(One, PlayerZone::Battlefield, card("Shivan Dragon"));
    g.activate_board_ability(enclave).unwrap();
    g.resolve_top().unwrap();
    assert_eq!(g.player(One).hand.len(), 1);
}

#[test]
fn group_draws_beat_an_opponents_empty_library_before_combat() {
    for (name, hand) in [
        ("Mikokoro, Center of the Sea", 1),
        ("Geier Reach Sanitarium", 0),
    ] {
        let mut g = Game::new([player(&[name, "Island", "Island"]), Player::default()]);
        g.phase = Phase::Main1;
        let ability = play(body(&g, One, 0), 0, Targets::All);
        assert_eq!(g.preferred_board_ability(One), Some(ability), "{name}");
        g.activate_board_ability(ability).unwrap();
        g.resolve_top().unwrap();
        assert_eq!(g.player(One).hand.len(), hand, "{name}");
        assert_eq!(g.outcome, forge_native::game::Outcome::Win(One), "{name}");
    }

    let mut actor = player(&["Geier Reach Sanitarium", "Island", "Island"]);
    actor.library.clear();
    let mut g = Game::new([actor, Player::default()]);
    g.phase = Phase::Main1;
    assert_eq!(
        g.preferred_board_ability(One),
        None,
        "both libraries are empty"
    );

    let mut opponent = player(&["Living Conundrum"]);
    opponent.library.clear();
    let actor = player(&["Geier Reach Sanitarium", "Island", "Island"]);
    let mut g = Game::new([actor, opponent]);
    g.phase = Phase::Main1;
    assert_eq!(
        g.preferred_board_ability(One),
        None,
        "the opponent replaces the draw"
    );
}

#[test]
fn geier_reach_discards_even_when_narset_prevents_a_draw() {
    let mut actor = player(&[
        "Geier Reach Sanitarium",
        "Narset, Parter of Veils",
        "Island",
        "Island",
    ]);
    actor.hand.push(card("Forest"));
    let mut g = Game::with_starting_player([actor, player(&[])], Two);
    g.phase = Phase::Main1;
    g.draw_cards(Two, 1);
    let land = body(&g, One, 0);
    let early = g.preferred_board_ability(One).is_some();
    assert!(!early);
    println!("TRACE board-cost|group-loot-geier-early|{early}");
    g.activate_board_ability(play(land, 0, Targets::All))
        .unwrap();
    assert!(g.player(One).battlefield[0].tapped);
    assert_eq!(
        g.player(One)
            .battlefield
            .iter()
            .filter(|body| body.tapped)
            .count(),
        3
    );

    let mut order = Vec::new();
    assert_eq!(
        g.resolve_top_choosing_group_discards(|seat, hand, n| {
            order.push((seat, hand.len(), n));
            vec![if seat == One { hand.len() } else { 0 }]
        }),
        Err("discard index outside hand")
    );
    assert_eq!(order, [(Two, 1, 1), (One, 2, 1)]);
    assert_eq!(g.stack_size(), 1);
    assert_eq!(
        (g.player(One).hand.len(), g.player(One).library.len()),
        (1, 12)
    );
    assert_eq!(
        (g.player(Two).hand.len(), g.player(Two).library.len()),
        (1, 11)
    );
    assert!(g.player(Two).graveyard.is_empty());

    g.move_from_battlefield(One, land.id, Destination::Hand)
        .unwrap();
    g.resolve_top_choosing_group_discards(|_, _, _| vec![0])
        .unwrap();
    assert!(g.player(Two).hand.is_empty());
    assert_eq!(g.player(Two).library.len(), 11);
    assert_eq!(g.player(Two).graveyard[0].name, "Island");
    assert_eq!(g.player(One).graveyard[0].name, "Forest");
    print_group_draw("geier", &g);
}

#[test]
fn group_discard_choices_follow_turn_order_and_skip_eliminated_players() {
    use Seat::{Four, Three};
    let mut g = Game::before_table_play(
        vec![
            player(&["Geier Reach Sanitarium", "Island", "Island"]),
            player(&[]),
            player(&[]),
            player(&[]),
        ],
        Three,
        &[None; 4],
    )
    .unwrap();
    g.phase = Phase::Main1;
    g.concede(Four);
    g.activate_board_ability(play(body(&g, One, 0), 0, Targets::All))
        .unwrap();
    let mut order = Vec::new();
    g.resolve_top_choosing_group_discards(|seat, hand, n| {
        assert_eq!((hand.len(), n), (1, 1));
        order.push(seat);
        vec![0]
    })
    .unwrap();
    assert_eq!(order, [Three, One, Two]);
    for seat in order {
        let player = g.player(seat);
        assert_eq!(
            (
                player.hand.len(),
                player.library.len(),
                player.graveyard.len()
            ),
            (0, 11, 1)
        );
    }
}

fn print_group_draw(case: &str, game: &Game) {
    let actor = game.player(One);
    let other = game.player(Two);
    println!(
        "TRACE board-cost|group-loot-{case}|{}/{}/{}/{}|{}/{}/{}/{}",
        actor.life,
        actor.hand.len(),
        actor.library.len(),
        actor.graveyard.len(),
        other.life,
        other.hand.len(),
        other.library.len(),
        other.graveyard.len()
    );
}

#[test]
fn spells_and_entry_triggers_use_the_same_group_draw_and_discard_order() {
    for (name, label, expected) in [
        ("Burning Inquiry", "inquiry", [(20, 2, 9, 4), (20, 2, 9, 3)]),
        (
            "Noggle Ransacker",
            "ransacker",
            [(20, 3, 10, 1), (20, 3, 10, 1)],
        ),
        ("Urza's Guilt", "guilt", [(16, 1, 10, 4), (16, 1, 10, 3)]),
    ] {
        let setup = [One, Two].map(|_| {
            let mut p = player(&[]);
            p.hand.extend([card("Forest"), card("Grizzly Bears")]);
            p
        });
        let mut g = Game::new(setup);
        g.phase = Phase::Main1;
        g.set_random_seed(31);
        g.add_card_to_zone(One, PlayerZone::Hand, card(name));
        g.cast_without_paying(One, 2, Target::None).unwrap();
        if label == "guilt" {
            let mut order = Vec::new();
            g.resolve_top_choosing_group_discards(|seat, hand, count| {
                assert_eq!((hand.len(), count), (4, 3));
                order.push(seat);
                (0..count).collect()
            })
            .unwrap();
            assert_eq!(order, [One, Two]);
        } else {
            assert!(
                g.resolve_top_choosing_group_discards(|_, _, _| panic!(
                    "a random discard has no choice"
                ))
                .is_err()
            );
            g.resolve_stack().unwrap();
        }
        for (seat, state) in [One, Two].into_iter().zip(expected) {
            let p = g.player(seat);
            assert_eq!(
                (p.life, p.hand.len(), p.library.len(), p.graveyard.len()),
                state,
                "{name}"
            );
        }
        print_group_draw(label, &g);
    }
}

#[test]
fn targeted_lifelink_applies_to_ballista_damage_and_expires_at_cleanup() {
    let mut p = player(&["Alabaster Mage", "Walking Ballista", "Plains", "Island"]);
    p.battlefield[1].plus_one_counters = 3;
    let mut g = Game::new([p, player(&["Grizzly Bears"])]);
    g.phase = Phase::Main1;
    let mage = body(&g, One, 0);
    let ballista = body(&g, One, 1);
    let bear = body(&g, Two, 0);
    assert!(
        g.activate_board_ability(play(mage, 0, Targets::One(bear)))
            .is_err()
    );
    g.activate_board_ability(play(mage, 0, Targets::One(ballista)))
        .unwrap();
    assert!(g.player(One).battlefield[2..].iter().all(|b| b.tapped));
    g.activate_counter_damage(One, ballista.id, Target::Player(Two))
        .unwrap();
    g.resolve_top().unwrap();
    assert_eq!((g.player(One).life, g.player(Two).life), (20, 19));
    g.resolve_top().unwrap();
    g.activate_counter_damage(One, ballista.id, Target::Player(Two))
        .unwrap();
    g.resolve_top().unwrap();
    assert_eq!((g.player(One).life, g.player(Two).life), (21, 18));
    g.phase = Phase::End;
    g.advance().unwrap();
    assert_eq!(g.player(One).battlefield[1].lifelink_instances(), 0);
    g.activate_counter_damage(One, ballista.id, Target::Player(Two))
        .unwrap();
    g.resolve_top().unwrap();
    assert_eq!((g.player(One).life, g.player(Two).life), (21, 17));
}

#[test]
fn old_creatures_stay_ineligible_after_they_change_controller() {
    let mut g = Game::with_starting_player(
        [
            player(&["Oran-Rief, the Vastwood"]),
            player(&["Grizzly Bears"]),
        ],
        Two,
    );
    g.phase = Phase::End;
    g.advance().unwrap();
    let source = body(&g, One, 0);
    let enemy = body(&g, Two, 0);
    cast(&mut g, One, "Act of Treason", enemy.target());
    assert_eq!(g.player(One).battlefield.len(), 2);
    assert_eq!(
        g.board_activation_problem(One, source, 0),
        Some("nothing-to-affect")
    );
    g.add_card_to_zone(One, PlayerZone::Battlefield, card("Runeclaw Bear"));
    assert_eq!(g.board_activation_problem(One, source, 0), None);
    g.activate_board_ability(play(source, 0, Targets::All))
        .unwrap();
    g.add_card_to_zone(Two, PlayerZone::Battlefield, card("Llanowar Elves"));
    g.resolve_top().unwrap();
    assert_eq!(g.player(One).battlefield[1].plus_one_counters, 0);
    assert_eq!(g.player(One).battlefield[2].plus_one_counters, 1);
    assert_eq!(g.player(Two).battlefield[0].plus_one_counters, 1);
}

#[test]
fn land_entry_and_two_distinct_targets_use_normal_priority_and_recheck_each_target() {
    let mut p = player(&["Argothian Elder", "Forest", "Dryad Arbor"]);
    p.battlefield[1].tapped = true;
    p.battlefield[2].tapped = true;
    p.hand.push(card("Oran-Rief, the Vastwood"));
    let mut g = Game::new([p, player(&[])]);
    g.phase = Phase::Main1;
    g.play_land(0).unwrap();
    let tapped_land = body(&g, One, 3);
    assert!(g.player(One).battlefield[3].tapped);
    assert!(
        g.activate_board_ability(play(tapped_land, 0, Targets::All))
            .is_err()
    );
    let source = body(&g, One, 0);
    let forest = body(&g, One, 1);
    let arbor = body(&g, One, 2);
    for targets in [
        Targets::One(arbor),
        Targets::Two(arbor, arbor),
        Targets::Two(source, forest),
    ] {
        assert!(g.activate_board_ability(play(source, 0, targets)).is_err());
        assert_eq!(g.stack_size(), 0);
        assert!(!g.player(One).battlefield[0].tapped);
    }
    g.activate_board_ability(play(source, 0, Targets::Two(forest, arbor)))
        .unwrap();
    cast(&mut g, Two, "Unsummon", arbor.target());
    g.resolve_stack().unwrap();
    assert!(!g.player(One).battlefield[1].tapped);
    assert_eq!(g.player(One).hand[0].name, "Dryad Arbor");
}

#[test]
fn flying_grants_follow_timestamp_order_and_an_older_grant_returns_at_cleanup() {
    let mut g = Game::new([
        player(&[
            "Thundercloud Elemental",
            "Island",
            "Island",
            "Island",
            "Island",
        ]),
        player(&["Grizzly Bears", "Wind Drake", "Levitation"]),
    ]);
    g.phase = Phase::Main1;
    g.check_state_effects();
    let bear = body(&g, Two, 0);
    let drake = body(&g, Two, 1);
    let source = body(&g, One, 0);
    assert!(g.player(Two).battlefield[0].keywords().flying);
    g.activate_board_ability(play(source, 1, Targets::All))
        .unwrap();
    g.resolve_stack().unwrap();
    assert!(g.player(One).battlefield[0].keywords().flying);
    for b in &g.player(Two).battlefield[..2] {
        assert!(!b.keywords().flying);
    }
    cast(&mut g, One, "Flight", bear.target());
    assert!(g.player(Two).battlefield[0].keywords().flying);
    assert!(!g.player(Two).battlefield[1].keywords().flying);
    let aura = body(&g, One, g.player(One).battlefield.len() - 1);
    cast(&mut g, Two, "Disenchant", aura.target());
    assert!(!g.player(Two).battlefield[0].keywords().flying);
    g.phase = Phase::End;
    g.advance().unwrap();
    assert!(
        g.player(Two)
            .battlefield
            .iter()
            .find(|b| b.id == drake.id)
            .unwrap()
            .keywords()
            .flying
    );
    assert!(g.player(Two).battlefield[0].keywords().flying);
}

#[test]
fn monte_carlo_samples_useful_activations_without_spending_real_mana() {
    let mut g = Game::new([
        player(&["Oran-Rief, the Vastwood", "Grizzly Bears"]),
        player(&["Hill Giant"]),
    ]);
    g.phase = Phase::Main2;
    let before = g.observe_searches();
    let _ = choose_priority_play(
        &mut g,
        One,
        AiPolicy {
            spell_search: Some(Default::default()),
            ..Default::default()
        },
    );
    assert!(before.snapshot().decisions_with_rollouts > 0);
    assert!(!g.player(One).battlefield[0].tapped);
    assert_eq!(g.player(One).battlefield[1].plus_one_counters, 0);
    assert_eq!(g.stack_size(), 0);
}

#[test]
fn sign_in_blood_can_draw_for_its_caster_or_finish_an_opponent() {
    use forge_native::duel::PriorityPlay;
    for life in [2, 3] {
        let mut p = player(&["Swamp", "Swamp"]);
        p.hand.push(card("Sign in Blood"));
        let mut g = Game::new([p, player(&[])]);
        g.phase = Phase::Main1;
        g.set_life_total(Two, life);
        let target = if life == 2 { Two } else { One };
        assert!(
            matches!(choose_priority_play(&mut g,One,Default::default()),Some(PriorityPlay::Cast(_,Target::Player(s))) if s==target)
        );
        g.cast_without_paying(One, 0, Target::Player(target))
            .unwrap();
        g.resolve_stack().unwrap();
        assert_eq!(g.player(target).life, if target == Two { 0 } else { 18 });
        assert_eq!(g.player(target).hand.len(), 2);
        assert_eq!(g.player(target).library.len(), 10);
    }
}

#[test]
fn distributed_counters_stay_with_legal_targets_and_illegal_allocations_leave_loyalty_intact() {
    use forge_native::game::{Destination, loyalty};
    let mut g = Game::new([
        player(&["Ajani, Mentor of Heroes", "Ornithopter", "Runeclaw Bear"]),
        player(&["Hill Giant"]),
    ]);
    g.phase = Phase::Main2;
    let a = body(&g, One, 1);
    let b = body(&g, One, 2);
    let enemy = body(&g, Two, 0);
    let source = body(&g, One, 0).id;
    let play = |targets| loyalty::Play {
        source,
        ability: 0,
        x: 0,
        targets: loyalty::Targets::Divided(targets),
    };
    for invalid in [
        [None, None, None],
        [Some((a, 0)), Some((b, 3)), None],
        [Some((a, 1)), Some((a, 2)), None],
        [Some((enemy, 3)), None, None],
        [Some((a, 2)), None, None],
    ] {
        assert!(g.activate_loyalty(One, play(invalid)).is_err());
    }
    assert_eq!(g.player(One).battlefield[0].loyalty_counters, 4);
    g.activate_loyalty(One, play([Some((a, 1)), Some((b, 2)), None]))
        .unwrap();
    g.move_from_battlefield(One, a.id, Destination::Hand)
        .unwrap();
    g.resolve_top().unwrap();
    assert_eq!(g.player(One).battlefield[1].plus_one_counters, 2);
}

#[test]
fn filtered_loyalty_dig_checks_type_and_library_order_and_allows_declining() {
    use forge_native::game::{LibraryChoice, loyalty};
    // The top four are Mountain, Grizzly Bears, Forest, and Pacifism in that order.
    let mut p = player(&["Ajani, Mentor of Heroes"]);
    p.library = ["Swamp", "Pacifism", "Forest", "Grizzly Bears", "Mountain"]
        .map(card)
        .to_vec();
    let mut g = Game::new([p, player(&[])]);
    g.phase = Phase::Main2;
    g.activate_loyalty(
        One,
        loyalty::Play {
            source: body(&g, One, 0).id,
            ability: 1,
            x: 0,
            targets: loyalty::Targets::None,
        },
    )
    .unwrap();
    let mut decline = g.clone();
    assert!(
        g.resolve_top_with_library_choices(&[LibraryChoice {
            keep: vec![0],
            rest: vec![3, 1, 2]
        }])
        .is_err()
    );
    assert!(
        g.resolve_top_with_library_choices(&[LibraryChoice {
            keep: vec![1],
            rest: vec![0, 0, 3]
        }])
        .is_err()
    );
    assert_eq!(g.stack_size(), 1);
    g.resolve_top_with_library_choices(&[LibraryChoice {
        keep: vec![3],
        rest: vec![2, 0, 1],
    }])
    .unwrap();
    assert_eq!(g.player(One).hand[0].name, "Pacifism");
    assert_eq!(
        g.player(One)
            .library
            .iter()
            .rev()
            .map(|c| c.name)
            .collect::<Vec<_>>(),
        ["Swamp", "Forest", "Mountain", "Grizzly Bears"]
    );
    decline
        .resolve_top_with_library_choices(&[LibraryChoice {
            keep: vec![],
            rest: vec![3, 1, 2, 0],
        }])
        .unwrap();
    assert!(decline.player(One).hand.is_empty());
    assert_eq!(decline.player(One).library.last().unwrap().name, "Swamp");
}

#[test]
fn spellbomb_is_sacrificed_to_activate_either_ability_before_opponents_can_respond() {
    let mut p = player(&["Aether Spellbomb", "Island"]);
    p.library.push(card("Grizzly Bears"));
    let mut q = player(&["Grizzly Bears", "Island"]);
    q.hand.push(card("Stifle"));
    let mut game = Game::new([p, q]);
    game.phase = Phase::Main1;
    let host = body(&game, One, 0);
    let enemy = body(&game, Two, 0);
    let invalid = Targets::One(body(&game, Two, 1));
    assert!(game.activate_board_ability(play(host, 0, invalid)).is_err());
    assert_eq!(game.player(One).battlefield.len(), 2);
    assert!(!game.player(One).battlefield[1].tapped);
    let mut bounce = game.clone();
    bounce
        .activate_board_ability(play(host, 0, Targets::One(enemy)))
        .unwrap();
    assert_eq!(bounce.player(One).graveyard[0].name, "Aether Spellbomb");
    let mut stifled = bounce.clone();
    let ability = stifled.abilities_on_stack().next_back().unwrap().id;
    stifled
        .cast_with_priority(
            Two,
            forge_native::game::CastFrom::Hand(0),
            Target::Ability(ability),
            0,
        )
        .unwrap();
    stifled.resolve_stack().unwrap();
    assert_eq!(stifled.player(Two).battlefield[0].id, enemy.id);
    assert_eq!(stifled.player(One).graveyard[0].name, "Aether Spellbomb");
    bounce.resolve_stack().unwrap();
    assert!(
        bounce
            .player(Two)
            .hand
            .iter()
            .any(|c| c.name == "Grizzly Bears")
    );
    game.activate_draw(One, host.id).unwrap();
    assert_eq!(game.player(One).graveyard[0].name, "Aether Spellbomb");
    assert!(game.player(One).hand.is_empty());
    game.resolve_stack().unwrap();
    assert_eq!(game.player(One).hand[0].name, "Grizzly Bears");
}

#[test]
fn mind_over_matter_pays_the_discard_before_choosing_at_resolution() {
    let mut p = player(&[
        "Mind Over Matter",
        "Tolarian Academy",
        "Memnite",
        "Ornithopter",
    ]);
    p.hand = vec![card("Island"), card("Stroke of Genius")];
    let mut g = Game::new([p, player(&["Grizzly Bears", "Glorious Anthem"])]);
    let host = body(&g, One, 0);
    let academy = body(&g, One, 1);
    let invalid = play(host, 0, Targets::One(body(&g, Two, 1)));
    assert!(g.activate_board_ability_discarding(invalid, 0).is_err());
    let untap = play(host, 0, Targets::One(academy));
    assert!(g.activate_board_ability_discarding(untap, 2).is_err());
    assert_eq!((g.player(One).hand.len(), g.stack_size()), (2, 0));
    g.activate_board_ability_discarding(untap, 0).unwrap();
    assert_eq!(g.player(One).hand[0].name, "Stroke of Genius");
    assert_eq!(g.player(One).graveyard[0].name, "Island");
    use forge_native::mana::Color::Blue;
    g.activate_mana_filter(One, academy.id, 0, &[Blue, Blue])
        .unwrap();
    g.resolve_top_tap_or_untap(false).unwrap();
    g.activate_mana_filter(One, academy.id, 0, &[Blue, Blue])
        .unwrap();
    assert_eq!(g.player(One).mana_pool.len(), 4);
    let bear = body(&g, Two, 0);
    g.activate_board_ability_discarding(play(host, 0, Targets::One(bear)), 0)
        .unwrap();
    g.move_from_battlefield(One, host.id, forge_native::game::Destination::Hand)
        .unwrap();
    g.resolve_top().unwrap();
    assert!(g.player(Two).battlefield[0].tapped);
}

#[test]
fn discard_and_tap_costs_validate_the_reserved_card_and_the_sources_tap() {
    let mut p = player(&["Trickster Mage", "Island"]);
    p.hand = vec![card("Island")];
    p.battlefield[0].summoning_sick = true;
    let mut sick = Game::new([p.clone(), player(&["Grizzly Bears"])]);
    let move_ = play(body(&sick, One, 0), 0, Targets::One(body(&sick, Two, 0)));
    assert!(sick.activate_board_ability_discarding(move_, 0).is_err());
    p.battlefield[0].summoning_sick = false;
    let mut empty = p.clone();
    empty.hand.clear();
    let mut empty = Game::new([empty, player(&["Grizzly Bears"])]);
    let move_ = play(body(&empty, One, 0), 0, Targets::One(body(&empty, Two, 0)));
    assert!(empty.activate_board_ability(move_).is_err());
    assert!(empty.player(One).battlefield.iter().all(|b| !b.tapped));
    let mut g = Game::new([p, player(&["Grizzly Bears"])]);
    let mage = body(&g, One, 0);
    let target = body(&g, Two, 0);
    let tap = play(mage, 0, Targets::One(target));
    assert!(g.activate_board_ability_discarding(tap, 1).is_err());
    assert!(g.player(One).battlefield.iter().all(|b| !b.tapped));
    g.activate_board_ability_discarding(tap, 0).unwrap();
    assert!(g.player(One).battlefield.iter().all(|b| b.tapped));
    assert!(g.player(One).hand.is_empty());
    assert!(g.player(One).mana_pool.is_empty());
    g.move_from_battlefield(Two, target.id, forge_native::game::Destination::Hand)
        .unwrap();
    g.resolve_top_tap_or_untap(true).unwrap();
    assert_eq!(g.player(Two).hand[0].name, "Grizzly Bears");
    assert!(g.resolve_top_tap_or_untap(false).is_err());
}

#[test]
fn a_spirit_guide_can_pay_the_mana_cost_only_if_another_card_is_discarded() {
    let script = card("Trickster Mage")
        .script
        .replace("Cost$ U T", "Cost$ 1 T");
    for (hand, reserved) in [
        (["Island", "Simian Spirit Guide"], 0),
        (["Simian Spirit Guide", "Island"], 1),
    ] {
        let mut p = player(&[]);
        p.put_in_play(parse_card(&script).unwrap());
        p.battlefield[0].summoning_sick = false;
        p.hand.extend(hand.map(card));
        let mut g = Game::new([p, player(&["Grizzly Bears"])]);
        let tap = play(body(&g, One, 0), 0, Targets::One(body(&g, Two, 0)));
        assert!(
            g.activate_board_ability_discarding(tap, 1 - reserved)
                .is_err()
        );
        assert_eq!(g.player(One).hand.len(), 2);
        assert!(g.player(One).exile.is_empty());
        assert!(!g.player(One).battlefield[0].tapped);
        g.activate_board_ability_discarding(tap, reserved).unwrap();
        assert!(g.player(One).hand.is_empty());
        assert_eq!(g.player(One).exile[0].name, "Simian Spirit Guide");
        assert_eq!(g.player(One).graveyard[0].name, "Island");
        g.resolve_top_tap_or_untap(true).unwrap();
        assert!(g.player(Two).battlefield[0].tapped);
    }
}

#[test]
fn targeted_activated_pumps_stack_expire_and_recheck_their_target() {
    for (mode, leave) in [("stacked", false), ("departed", true)] {
        let mut g = Game::new([
            player(&["Captive Flame", "Mountain", "Mountain", "Grizzly Bears"]),
            player(&[]),
        ]);
        g.phase = Phase::Main1;
        let target = body(&g, One, 3);
        let ability = play(body(&g, One, 0), 0, Targets::One(target));
        g.activate_board_ability(ability).unwrap();
        g.activate_board_ability(ability).unwrap();
        let bear = &g.player(One).battlefield[3];
        assert_eq!(bear.power_toughness(), Some((2, 2)));
        assert_eq!(g.stack_size(), 2);
        println!("TRACE board-cost|{mode}-paid|2|2|{}", g.stack_size());
        if leave {
            g.move_from_battlefield(One, target.id, Destination::Hand)
                .unwrap();
        }
        g.resolve_top().unwrap();
        let interim = permanent(&g, target).and_then(InPlay::power_toughness);
        assert_eq!(interim, (!leave).then_some((3, 2)));
        let (power, toughness) = interim.unwrap_or_default();
        println!(
            "TRACE board-cost|{mode}-first|{power}|{toughness}|{}",
            g.stack_size()
        );
        g.resolve_top().unwrap();
        let stats = permanent(&g, target).and_then(InPlay::power_toughness);
        assert_eq!(stats, (!leave).then_some((4, 2)));
        let (power, toughness) = stats.unwrap_or_default();
        println!(
            "TRACE board-cost|{mode}-resolved|{power}|{toughness}|{}",
            g.stack_size()
        );
        if !leave {
            g.phase = Phase::End;
            g.advance().unwrap();
            assert_eq!(
                permanent(&g, target).unwrap().power_toughness(),
                Some((2, 2))
            );
        }
    }
}

#[test]
fn a_targeted_pump_can_tap_a_land_for_mana_then_sacrifice_it() {
    let mut g = Game::new([
        player(&["Agent of Shauku", "Swamp", "Swamp", "Grizzly Bears"]),
        player(&[]),
    ]);
    g.phase = Phase::Main1;
    let target = body(&g, One, 3);
    let ability = play(body(&g, One, 0), 0, Targets::One(target));
    assert!(
        g.activate_board_ability_sacrificing(ability, &[target.id])
            .is_err()
    );
    assert_eq!(g.stack_size(), 0);
    let chosen = body(&g, One, 1);
    g.activate_board_ability_sacrificing(ability, &[chosen.id])
        .unwrap();
    assert!(permanent(&g, chosen).is_none());
    let tapped = g
        .player(One)
        .battlefield
        .iter()
        .filter(|b| b.card.is_land() && b.tapped)
        .count();
    assert_eq!(tapped, 1);
    assert_eq!(g.player(One).graveyard.len(), 1);
    println!(
        "TRACE board-cost|sacrifice-land-paid|{tapped}|{}|{}",
        g.player(One).graveyard.len(),
        g.stack_size()
    );
    g.resolve_top().unwrap();
    assert_eq!(
        permanent(&g, target).unwrap().power_toughness(),
        Some((4, 2))
    );
    println!(
        "TRACE board-cost|sacrifice-land-resolved|4|2|{}",
        g.stack_size()
    );
}

#[test]
fn a_toughness_reduction_can_remove_an_indestructible_target() {
    let mut g = Game::new([
        player(&[
            "Bloodtallow Candle",
            "Island",
            "Island",
            "Island",
            "Island",
            "Island",
            "Island",
        ]),
        player(&["Darksteel Myr"]),
    ]);
    g.phase = Phase::Main1;
    let target = body(&g, Two, 0);
    let ability = play(body(&g, One, 0), 0, Targets::One(target));
    assert_eq!(g.preferred_board_ability(One), Some(ability));
    g.activate_board_ability(ability).unwrap();
    assert!(
        g.player(One)
            .graveyard
            .iter()
            .any(|c| c.name == "Bloodtallow Candle")
    );
    assert!(g.player(Two).graveyard.is_empty());
    g.resolve_top().unwrap();
    assert!(permanent(&g, target).is_none());
    println!(
        "TRACE board-cost|shrink-indestructible|{}|{}|{}",
        g.player(One).graveyard.len(),
        g.player(Two).graveyard.len(),
        g.stack_size()
    );
}

#[test]
fn untap_cost_checks_sickness_and_tapped_state_and_can_consume_stun() {
    for (mode, tapped, sick, stun, allowed) in [
        ("untapped", false, false, 0, false),
        ("sick", true, true, 0, false),
        ("ready", true, false, 0, true),
        ("stunned", true, false, 1, true),
    ] {
        let mut p = player(&["Silkbind Faerie", "Plains", "Island"]);
        p.battlefield[0].tapped = tapped;
        p.battlefield[0].summoning_sick = sick;
        p.battlefield[0].stun_counters = stun;
        let mut g = Game::new([p, player(&["Grizzly Bears"])]);
        g.phase = Phase::Main1;
        let src = body(&g, One, 0);
        let dst = body(&g, Two, 0);
        let ability = play(src, 0, Targets::One(dst));
        assert_eq!(g.activate_board_ability(ability).is_ok(), allowed);
        let host = permanent(&g, src).unwrap();
        let tapped_lands = g
            .player(One)
            .battlefield
            .iter()
            .filter(|b| b.card.is_land() && b.tapped)
            .count();
        assert_eq!(tapped_lands, if allowed { 2 } else { 0 });
        assert_eq!(host.tapped, if allowed { stun > 0 } else { tapped });
        assert_eq!(host.stun_counters, if allowed { 0 } else { stun });
        assert!(!permanent(&g, dst).unwrap().tapped);
        println!(
            "TRACE board-cost|{mode}-q-paid|{allowed}|{}|{}|{tapped_lands}|{}",
            host.tapped,
            host.stun_counters,
            g.stack_size()
        );
        if allowed {
            g.resolve_top().unwrap();
            assert!(permanent(&g, dst).unwrap().tapped);
            println!("TRACE board-cost|{mode}-q-resolved|true|{}", g.stack_size());
        }
    }
}

#[test]
fn farmstead_gleaner_can_pay_to_untap_after_skipping_its_turn_based_untap() {
    let mut p = player(&["Farmstead Gleaner", "Plains", "Island"]);
    p.battlefield[0].tapped = true;
    let mut g = Game::before_first_upkeep([p, player(&[])], Two);
    g.phase = Phase::End;
    g.advance().unwrap();
    let source = body(&g, One, 0);
    assert!(permanent(&g, source).unwrap().tapped);
    g.activate_board_ability(play(source, 0, Targets::All))
        .unwrap();
    assert!(!permanent(&g, source).unwrap().tapped);
    assert_eq!(permanent(&g, source).unwrap().plus_one_counters, 0);
    println!("TRACE board-cost|gleaner-q-paid|false|0|{}", g.stack_size());
    g.resolve_top().unwrap();
    assert_eq!(permanent(&g, source).unwrap().plus_one_counters, 1);
    println!(
        "TRACE board-cost|gleaner-q-resolved|false|1|{}",
        g.stack_size()
    );
}

#[test]
fn dreadwing_resolves_a_stat_change_and_a_keyword_as_one_ability() {
    let mut g = Game::new([
        player(&["Dreadwing", "Island", "Mountain", "Plains"]),
        player(&[]),
    ]);
    g.phase = Phase::Main1;
    let host = body(&g, One, 0);
    g.activate_board_ability(play(host, 0, Targets::All))
        .unwrap();
    let wing = permanent(&g, host).unwrap();
    assert_eq!(wing.power_toughness(), Some((1, 1)));
    assert!(!wing.keywords().flying);
    println!(
        "TRACE board-cost|dreadwing-paid|1|1|false|{}",
        g.stack_size()
    );
    g.resolve_top().unwrap();
    let wing = permanent(&g, host).unwrap();
    assert_eq!(wing.power_toughness(), Some((4, 1)));
    assert!(wing.keywords().flying);
    println!(
        "TRACE board-cost|dreadwing-resolved|4|1|true|{}",
        g.stack_size()
    );
    g.phase = Phase::End;
    g.advance().unwrap();
    let wing = permanent(&g, host).unwrap();
    assert_eq!(wing.power_toughness(), Some((1, 1)));
    assert!(!wing.keywords().flying);
}

#[test]
fn adanto_vanguard_can_pay_life_to_survive_destruction() {
    let mut poor = player(&["Adanto Vanguard"]);
    poor.life = 3;
    let mut game = Game::new([poor, player(&[])]);
    let host = body(&game, One, 0);
    assert!(
        game.activate_board_ability(play(host, 0, Targets::All))
            .is_err()
    );
    assert_eq!(game.player(One).life, 3);
    assert_eq!(game.stack_size(), 0);

    let mut g = Game::new([player(&["Adanto Vanguard"]), player(&[])]);
    g.phase = Phase::Main1;
    let host = body(&g, One, 0);
    g.add_card_to_zone(Two, PlayerZone::Hand, card("Terror"));
    g.cast_without_paying(Two, 0, host.target()).unwrap();
    let save = play(host, 0, Targets::All);
    assert_eq!(g.preferred_board_ability(One), Some(save));
    g.activate_board_ability(save).unwrap();
    assert_eq!(g.player(One).life, 16);
    assert!(!permanent(&g, host).unwrap().keywords().indestructible);
    println!("TRACE board-cost|vanguard-paid|16|false|{}", g.stack_size());
    g.resolve_top().unwrap();
    assert!(permanent(&g, host).unwrap().keywords().indestructible);
    println!(
        "TRACE board-cost|vanguard-resolved|16|true|{}",
        g.stack_size()
    );
    g.resolve_top().unwrap();
    assert!(permanent(&g, host).is_some());
    println!(
        "TRACE board-cost|vanguard-terror|16|true|{}",
        g.stack_size()
    );
}

#[test]
fn hajar_buffs_the_legendary_creatures_present_when_the_ability_resolves() {
    let mut g = Game::new([
        player(&[
            "Hajar, Loyal Bodyguard",
            "Isamaru, Hound of Konda",
            "Grizzly Bears",
        ]),
        player(&["Yargle, Glutton of Urborg"]),
    ]);
    g.phase = Phase::Main1;
    let host = body(&g, One, 0);
    let dog = body(&g, One, 1);
    let bear = body(&g, One, 2);
    let foe = body(&g, Two, 0);
    g.activate_board_ability(play(host, 0, Targets::All))
        .unwrap();
    assert!(permanent(&g, host).is_none());
    assert_eq!(g.player(One).graveyard.len(), 1);
    assert!(!permanent(&g, dog).unwrap().keywords().indestructible);
    println!("TRACE board-cost|hajar-paid|1|false|{}", g.stack_size());
    g.add_card_to_zone(One, PlayerZone::Battlefield, card("Jasmine Boreal"));
    let jasmine = body(&g, One, 2);
    g.resolve_top().unwrap();
    assert_eq!(permanent(&g, dog).unwrap().power_toughness(), Some((3, 2)));
    assert_eq!(
        permanent(&g, jasmine).unwrap().power_toughness(),
        Some((5, 5))
    );
    assert!(permanent(&g, dog).unwrap().keywords().indestructible);
    assert!(permanent(&g, jasmine).unwrap().keywords().indestructible);
    assert!(!permanent(&g, bear).unwrap().keywords().indestructible);
    assert!(!permanent(&g, foe).unwrap().keywords().indestructible);
    println!(
        "TRACE board-cost|hajar-resolved|3|2|true|true|false|false|{}",
        g.stack_size()
    );
}

#[test]
fn steppe_glider_rechecks_its_counter_requirement_when_granting_two_keywords() {
    for (mode, counter_remains) in [("retained", true), ("cleared", false)] {
        let mut defending = player(&["Grizzly Bears", "Grizzly Bears"]);
        defending.battlefield[0].plus_one_counters = 1;
        let mut g = Game::new([player(&["Steppe Glider", "Plains", "Plains"]), defending]);
        g.phase = Phase::Main1;
        let host = body(&g, One, 0);
        let target = body(&g, Two, 0);
        let invalid = body(&g, Two, 1);
        assert!(
            g.activate_board_ability(play(host, 0, Targets::One(invalid)))
                .is_err()
        );
        assert!(g.player(One).battlefield.iter().all(|body| !body.tapped));
        g.activate_board_ability(play(host, 0, Targets::One(target)))
            .unwrap();
        if !counter_remains {
            cast(&mut g, One, "Fume Spitter", Target::None);
            let spitter = body(&g, One, 3);
            g.activate_board_ability(play(spitter, 0, Targets::One(target)))
                .unwrap();
            g.resolve_top().unwrap();
        }
        g.resolve_top().unwrap();
        let bear = permanent(&g, target).unwrap();
        let seen = bear.keywords();
        assert_eq!(seen.flying, counter_remains);
        assert_eq!(seen.vigilance, counter_remains);
        println!(
            "TRACE board-cost|glider-{mode}|{}|{}|{}|{}",
            bear.plus_one_counters,
            seen.flying,
            seen.vigilance,
            g.stack_size()
        );
    }
}

#[test]
fn temporary_shadow_changes_which_creatures_can_block() {
    let mut g = Game::new([
        player(&["Grizzly Bears", "Dauthi Embrace", "Swamp", "Swamp"]),
        player(&["Hill Giant", "Dauthi Slayer"]),
    ]);
    g.phase = Phase::Combat;
    g.declare_attackers(&[0], |_| false).unwrap();
    let attacker = body(&g, One, 0);
    let enchantment = body(&g, One, 1);
    let allowed = |game: &Game, index| {
        let mut trial = game.clone();
        let mut blocks = trial.block_declaration();
        blocks
            .add_blocker(attacker.id, body(&trial, Two, index).id)
            .unwrap();
        trial.confirm_block_declaration(&blocks).is_ok()
    };
    assert!(allowed(&g, 0));
    assert!(!allowed(&g, 1));
    g.activate_board_ability(play(enchantment, 0, Targets::One(attacker)))
        .unwrap();
    g.resolve_top().unwrap();
    assert!(permanent(&g, attacker).unwrap().keywords().shadow);
    let ordinary = allowed(&g, 0);
    let shadow = allowed(&g, 1);
    assert!(!ordinary);
    assert!(shadow);
    println!(
        "TRACE board-cost|shadow-blockers|{ordinary}|{shadow}|{}",
        g.stack_size()
    );
}

#[test]
fn a_countered_activation_still_consumes_its_use_for_the_turn() {
    let mut g = Game::new([
        player(&["Beetleform Mage", "Island", "Forest", "Island", "Forest"]),
        player(&["Island"]),
    ]);
    g.phase = Phase::Main1;
    let source = body(&g, One, 0);
    let pump = play(source, 0, Targets::All);
    g.activate_board_ability(pump).unwrap();
    assert!(g.activate_board_ability(pump).is_err());
    assert_eq!(g.stack_size(), 1);
    let activation = g.abilities_on_stack().next_back().unwrap().id;
    cast(&mut g, Two, "Stifle", Target::Ability(activation));
    assert_eq!(g.stack_size(), 0);
    assert_eq!(
        permanent(&g, source).unwrap().power_toughness(),
        Some((2, 2))
    );
    assert!(g.activate_board_ability(pump).is_err());
    println!(
        "TRACE board-cost|beetleform-countered|2|false|{}",
        g.stack_size()
    );

    g.phase = Phase::End;
    g.advance().unwrap();
    g.phase = Phase::Main1;
    g.activate_board_ability(pump).unwrap();
    g.resolve_top().unwrap();
    assert_eq!(
        permanent(&g, source).unwrap().power_toughness(),
        Some((4, 4))
    );
    assert!(g.activate_board_ability(pump).is_err());
    println!(
        "TRACE board-cost|beetleform-next-turn|4|true|{}",
        g.stack_size()
    );
}

#[test]
fn changing_control_does_not_restore_a_per_turn_use() {
    let mut g = Game::new([
        player(&["Beetleform Mage", "Island", "Forest"]),
        player(&["Island", "Forest"]),
    ]);
    g.phase = Phase::Main1;
    let source = body(&g, One, 0);
    g.activate_board_ability(play(source, 0, Targets::All))
        .unwrap();
    cast(&mut g, Two, "Control Magic", source.target());
    let borrowed = PermanentRef {
        controller: Two,
        id: g
            .player(Two)
            .battlefield
            .iter()
            .find(|body| body.card.name == "Beetleform Mage")
            .unwrap()
            .id,
    };
    assert!(
        g.activate_board_ability(play(borrowed, 0, Targets::All))
            .is_err()
    );
    g.resolve_top().unwrap();
    assert_eq!(
        permanent(&g, borrowed).unwrap().power_toughness(),
        Some((4, 4))
    );
    println!(
        "TRACE board-cost|beetleform-transferred|4|false|{}",
        g.stack_size()
    );
}

#[test]
fn a_once_only_activation_stays_spent_until_its_source_becomes_a_new_object() {
    let mut g = Game::new([
        player(&["First Little Pig", "Plains", "Plains", "Plains", "Plains"]),
        player(&["Grizzly Bears", "Sol Ring", "Glorious Anthem"]),
    ]);
    g.phase = Phase::Main1;
    let source = body(&g, One, 0);
    let bear = body(&g, Two, 0);
    let ring = body(&g, Two, 1);
    let anthem = body(&g, Two, 2);
    assert!(
        g.activate_board_ability(play(source, 0, Targets::One(bear)))
            .is_err()
    );
    g.activate_board_ability(play(source, 0, Targets::One(ring)))
        .unwrap();
    g.resolve_top().unwrap();
    assert_eq!(g.player(Two).exile[0].name, "Sol Ring");

    g.phase = Phase::End;
    g.advance().unwrap();
    g.phase = Phase::Main1;
    assert!(
        g.activate_board_ability(play(source, 0, Targets::One(anthem)))
            .is_err()
    );
    println!("TRACE board-cost|pig-spent|1|false|{}", g.stack_size());
    g.move_from_battlefield(One, source.id, Destination::Hand)
        .unwrap();
    g.put_from_hand_onto_battlefield(One, 0).unwrap();
    let returned = body(&g, One, 4);
    assert_ne!(returned, source);
    g.activate_board_ability(play(returned, 0, Targets::One(anthem)))
        .unwrap();
    g.resolve_top().unwrap();
    assert_eq!(g.player(Two).exile[1].name, "Glorious Anthem");
    println!("TRACE board-cost|pig-returned|2|true|{}", g.stack_size());
}

#[test]
fn refueler_allows_one_previously_used_exhaust_activation_on_your_turn() {
    let mut p = player(&["Elvish Refueler", "Greenbelt Guardian"]);
    for _ in 0..10 {
        p.put_in_play(card("Forest"));
    }
    let mut g = Game::new([p, player(&[])]);
    g.phase = Phase::Main1;
    let refueler = body(&g, One, 0);
    let guardian = body(&g, One, 1);
    let fuel = play(refueler, 0, Targets::All);
    let guard = play(guardian, 1, Targets::All);
    for action in [fuel, guard] {
        g.activate_board_ability(action).unwrap();
        g.resolve_top().unwrap();
    }
    assert!(g.activate_board_ability(fuel).is_err());
    println!(
        "TRACE board-cost|exhaust-spent|1|3|false|{}",
        g.stack_size()
    );

    g.phase = Phase::End;
    g.advance().unwrap();
    g.phase = Phase::Main1;
    assert!(g.activate_board_ability(fuel).is_err());
    println!(
        "TRACE board-cost|exhaust-opponent-turn|1|3|false|{}",
        g.stack_size()
    );

    g.phase = Phase::End;
    g.advance().unwrap();
    g.phase = Phase::Main1;
    let mut alternative = g.clone();
    alternative.activate_board_ability(fuel).unwrap();
    alternative.resolve_top().unwrap();
    assert!(alternative.activate_board_ability(guard).is_err());
    g.activate_board_ability(guard).unwrap();
    g.resolve_top().unwrap();
    assert!(g.activate_board_ability(fuel).is_err());
    assert_eq!(permanent(&g, refueler).unwrap().plus_one_counters, 1);
    assert_eq!(permanent(&g, guardian).unwrap().plus_one_counters, 6);
    println!(
        "TRACE board-cost|exhaust-refueled|1|6|false|{}",
        g.stack_size()
    );
}

#[test]
fn boast_requires_an_attack_and_birgi_lets_each_creature_boast_twice() {
    for (mode, extra) in [("default", false), ("birgi", true)] {
        let mut p = player(&[
            "Usher of the Fallen",
            "Plains",
            "Plains",
            "Plains",
            "Plains",
            "Plains",
            "Plains",
        ]);
        if extra {
            p.put_in_play(card("Birgi, God of Storytelling"));
        }
        let mut g = Game::new([p, player(&[])]);
        g.phase = Phase::Main1;
        let usher = play(body(&g, One, 0), 0, Targets::All);
        assert!(g.activate_board_ability(usher).is_err());
        assert!(g.player(One).battlefield.iter().all(|body| !body.tapped));
        g.phase = Phase::Combat;
        g.declare_attackers(&[0], |_| false).unwrap();
        g.activate_board_ability(usher).unwrap();
        g.resolve_top().unwrap();
        assert_eq!(g.activate_board_ability(usher).is_ok(), extra);
        if extra {
            assert!(g.activate_board_ability(usher).is_err());
            g.resolve_top().unwrap();
        }
        assert!(g.activate_board_ability(usher).is_err());
        let warriors = g
            .player(One)
            .battlefield
            .iter()
            .filter(|b| b.card.is_token && b.card.has_type("Warrior"))
            .count();
        assert_eq!(warriors, if extra { 2 } else { 1 });
        println!(
            "TRACE board-cost|boast-{mode}|false|{warriors}|false|{}",
            g.stack_size()
        );
    }
}

#[test]
fn dragonkin_berserker_reduces_the_generic_cost_of_boast_by_dragon_count() {
    for (mode, dragons) in [("one-short", 3), ("four-dragons", 4)] {
        let mut p = player(&["Dragonkin Berserker", "Mountain"]);
        for _ in 0..dragons {
            p.put_in_play(card("Shivan Dragon"));
        }
        let mut g = Game::new([p, player(&["Shivan Dragon"])]);
        g.phase = Phase::Combat;
        g.declare_attackers(&[0], |_| false).unwrap();
        let source = play(body(&g, One, 0), 0, Targets::All);
        let paid = g.activate_board_ability(source).is_ok();
        assert_eq!(paid, dragons == 4);
        if paid {
            g.resolve_top().unwrap();
        }
        let tokens = g
            .player(One)
            .battlefield
            .iter()
            .filter(|b| b.card.is_token && b.card.has_type("Dragon"))
            .count();
        assert_eq!(tokens, usize::from(paid));
        println!(
            "TRACE board-cost|boast-dragon-{mode}|{paid}|{tokens}|{}",
            g.stack_size()
        );
    }
}

#[test]
fn birgis_mana_survives_phase_changes_and_ends_with_the_turn() {
    let mut g = Game::new([
        player(&["Birgi, God of Storytelling", "Mountain"]),
        player(&[]),
    ]);
    g.phase = Phase::Main1;
    g.add_card_to_zone(One, PlayerZone::Hand, card("Shock"));
    g.cast_with_priority(
        One,
        forge_native::game::CastFrom::Hand(0),
        Target::Player(Two),
        0,
    )
    .unwrap();
    assert!(g.player(One).mana_pool.is_empty());
    g.resolve_top().unwrap();
    assert_eq!(g.player(One).mana_pool.len(), 1);
    g.resolve_top().unwrap();
    assert_eq!(g.player(Two).life, 18);
    println!("TRACE board-cost|birgi-mana-main|1|18|{}", g.stack_size());
    g.advance().unwrap();
    assert_eq!(g.phase, Phase::Combat);
    assert_eq!(g.player(One).mana_pool.len(), 1);
    println!("TRACE board-cost|birgi-mana-combat|1|18|{}", g.stack_size());
    g.phase = Phase::End;
    g.advance().unwrap();
    assert!(g.player(One).mana_pool.is_empty());
    println!(
        "TRACE board-cost|birgi-mana-next-turn|0|18|{}",
        g.stack_size()
    );
}

#[test]
fn harnfel_grants_play_until_cleanup_for_each_of_two_exiled_cards() {
    let mut p = player(&["Mountain", "Mountain", "Mountain", "Mountain"]);
    p.library.extend([card("Island"), card("Shock")]);
    let mut g = Game::new([p, player(&[])]);
    g.phase = Phase::Main1;
    let birgi = g.add_card_to_zone(One, PlayerZone::Hand, card("Birgi, God of Storytelling"));
    g.add_card_to_zone(One, PlayerZone::Hand, card("Forest"));
    assert!(
        g.cast_modal_back(One, CastFrom::Hand(0), Target::None, 0, SpellMana::Printed)
            .is_err()
    );
    assert_eq!(g.player(One).hand[0].name, "Birgi, God of Storytelling");
    assert_eq!(g.player(One).hand[0].game_id, Some(birgi));
    g.add_card_to_zone(One, PlayerZone::Battlefield, card("Mountain"));
    assert!(simulation_candidates(&g, One).iter().any(|candidate| {
        candidate.card == birgi && matches!(candidate.action, PriorityPlay::ModalBack { .. })
    }));
    g.cast_modal_back(One, CastFrom::Hand(0), Target::None, 0, SpellMana::Printed)
        .unwrap();
    g.resolve_top().unwrap();
    let source = body(&g, One, 5);
    let harnfel = permanent(&g, source).unwrap();
    assert_eq!(harnfel.card.name, "Harnfel, Horn of Bounty");
    assert_eq!(harnfel.card.game_id, Some(birgi));
    assert!(!harnfel.card.is_transformed());
    g.activate_board_ability_discarding(play(source, 0, Targets::All), 0)
        .unwrap();
    assert!(g.player(One).hand.is_empty());
    assert_eq!(g.player(One).graveyard[0].name, "Forest");
    g.move_from_battlefield(One, source.id, Destination::Hand)
        .unwrap();
    assert_eq!(g.player(One).hand[0].name, "Birgi, God of Storytelling");
    assert_eq!(g.player(One).hand[0].game_id, Some(birgi));
    g.resolve_top().unwrap();
    assert_eq!(
        g.player(One)
            .exile
            .iter()
            .map(|c| c.name)
            .collect::<Vec<_>>(),
        ["Shock", "Island"]
    );
    assert_eq!(g.granted_exile_lands(One).count(), 1);
    assert_eq!(g.granted_exile_sources(One).count(), 1);
    println!("TRACE board-cost|harnfel-exiles|2|1|1|{}", g.stack_size());
    g.phase = Phase::End;
    g.advance().unwrap();
    assert_eq!(g.player(One).exile.len(), 2);
    assert_eq!(g.granted_exile_lands(One).count(), 0);
    assert_eq!(g.granted_exile_sources(One).count(), 0);
    println!("TRACE board-cost|harnfel-expires|2|0|0|{}", g.stack_size());
}

#[test]
fn untap_can_target_either_player_but_other_and_opponent_restrictions_apply() {
    let mut p = player(&["Fatestitcher", "Hyperion Blacksmith", "Memnite"]);
    for b in &mut p.battlefield {
        b.summoning_sick = false;
    }
    let mut q = player(&["Ornithopter", "Grizzly Bears"]);
    q.battlefield[0].tapped = true;
    let mut g = Game::new([p, q]);
    let stitcher = body(&g, One, 0);
    let smith = body(&g, One, 1);
    let own = body(&g, One, 2);
    let other = body(&g, Two, 0);
    let bear = body(&g, Two, 1);
    assert!(
        g.activate_board_ability(play(stitcher, 0, Targets::One(stitcher)))
            .is_err()
    );
    for r in [own, bear] {
        assert!(
            g.activate_board_ability(play(smith, 0, Targets::One(r)))
                .is_err()
        );
    }
    g.activate_board_ability(play(smith, 0, Targets::One(other)))
        .unwrap();
    g.resolve_top_tap_or_untap(false).unwrap();
    assert!(!g.player(Two).battlefield[0].tapped);
    g.activate_board_ability(play(stitcher, 0, Targets::One(smith)))
        .unwrap();
    g.resolve_top().unwrap();
    assert!(g.player(One).battlefield[1].tapped);
}

#[test]
fn partial_menace_blocks_can_be_edited_and_fail_atomically_on_confirmation() {
    let mut g = Game::new([
        player(&["Shakedown Heavy"]),
        player(&["Grizzly Bears", "Hill Giant"]),
    ]);
    g.phase = Phase::Combat;
    let attacker = body(&g, One, 0);
    let first = body(&g, Two, 0);
    let second = body(&g, Two, 1);
    g.declare_attackers(&[0], |_| false).unwrap();
    g.resolve_attack_draw_payment(false).unwrap();
    let mut draft = g.block_declaration();
    draft.add_blocker(attacker.id, first.id).unwrap();
    g.preview_block_declaration(&draft).unwrap();
    assert!(g.confirm_block_declaration(&draft).is_err());
    assert_eq!(g.block_declaration().blockers_of(attacker.id), &[first.id]);
    assert!(g.player(Two).battlefield[0].is_blocking());
    assert!(!g.player(Two).battlefield[1].is_blocking());
    assert_eq!(g.stack_size(), 0);
    draft.add_blocker(attacker.id, second.id).unwrap();
    g.confirm_block_declaration(&draft).unwrap();
    assert!(g.player(Two).battlefield.iter().all(|b| b.is_blocking()));
    assert!(g.preview_block_declaration(&draft).is_err());
}

#[test]
fn stale_blocker_selection_cannot_assign_a_replacement_at_the_same_index() {
    use forge_native::game::Destination;
    let mut g = Game::new([
        player(&["Grizzly Bears"]),
        player(&["Hill Giant", "Sporecap Spider"]),
    ]);
    g.phase = Phase::Combat;
    let a = body(&g, One, 0);
    let b = body(&g, Two, 0);
    g.declare_attackers(&[0], |_| false).unwrap();
    let mut draft = g.block_declaration();
    draft.add_blocker(a.id, b.id).unwrap();
    g.preview_block_declaration(&draft).unwrap();
    g.move_from_battlefield(Two, b.id, Destination::Hand)
        .unwrap();
    g.put_from_hand_onto_battlefield(Two, 0).unwrap();
    assert!(g.confirm_block_declaration(&draft).is_err());
    assert!(g.player(Two).battlefield.iter().all(|b| !b.is_blocking()));
    draft.undo_blocking_assignment(b.id);
    draft.add_blocker(a.id, body(&g, Two, 1).id).unwrap();
    g.confirm_block_declaration(&draft).unwrap();
    assert!(!g.player(Two).battlefield[0].is_blocking());
    assert!(g.player(Two).battlefield[1].is_blocking());
}

#[test]
fn changing_the_spirit_target_rebuilds_ward_and_preserves_a_blocked_attacker() {
    let mut g = Game::new([player(&["Tolarian Terror"]), player(&["Sporecap Spider"])]);
    g.phase = Phase::Combat;
    let a = body(&g, One, 0);
    let b = body(&g, Two, 0);
    g.declare_attackers(&[0], |_| false).unwrap();
    let mut blocks = g.block_declaration();
    blocks.add_blocker(a.id, b.id).unwrap();
    g.confirm_block_declaration(&blocks).unwrap();

    g.add_card_to_zone(Two, PlayerZone::Hand, card("Hollowhenge Spirit"));
    g.put_from_hand_onto_battlefield(Two, 0).unwrap();
    g.choose_triggered_combat_target(a).unwrap();
    assert_eq!(g.stack_size(), 2);
    g.choose_triggered_combat_target(b).unwrap();
    assert_eq!(g.stack_size(), 1);
    g.resolve_top().unwrap();
    assert!(g.player(One).battlefield[0].is_attacking());
    assert!(!g.player(Two).battlefield[0].is_blocking());
    g.advance_combat_damage().unwrap();
    assert_eq!(g.player(Two).life, 20);
}

#[test]
fn blocked_withdrawal_follows_the_attacker_through_a_control_change_but_not_a_blink() {
    use forge_native::game::Destination;
    for blink in [false, true] {
        let mut g = Game::new([player(&["Gustcloak Runner"]), player(&["Giant Spider"])]);
        g.phase = Phase::Combat;
        let a = body(&g, One, 0);
        let b = body(&g, Two, 0);
        g.declare_attackers(&[0], |_| false).unwrap();
        let mut blocks = g.block_declaration();
        blocks.add_blocker(a.id, b.id).unwrap();
        g.confirm_block_declaration(&blocks).unwrap();
        if blink {
            g.move_from_battlefield(One, a.id, Destination::Hand)
                .unwrap();
            g.put_from_hand_onto_battlefield(One, 0).unwrap();
            let id = body(&g, One, 0);
            cast(&mut g, Two, "Twiddle", id.target());
            assert!(g.player(One).battlefield[0].tapped);
            g.put_rule_counters(id, forge_native::game::rule_counters::Kind::Stun, 1)
                .unwrap();
            g.resolve_blocked_withdrawal(true).unwrap();
            assert_eq!(g.player(One).battlefield[0].stun_counters, 1);
        } else {
            cast(&mut g, Two, "Act of Aggression", a.target());
            let stolen = g
                .player(Two)
                .battlefield
                .iter()
                .find(|b| b.card.name == "Gustcloak Runner")
                .unwrap();
            assert!(!stolen.is_attacking());
            // Tap the newly controlled object so the pending untap has a visible result.
            let r = PermanentRef {
                controller: Two,
                id: stolen.id,
            };
            cast(&mut g, One, "Twiddle", r.target());
            assert!(
                g.player(Two)
                    .battlefield
                    .iter()
                    .find(|b| b.id == r.id)
                    .unwrap()
                    .tapped
            );
            g.resolve_blocked_withdrawal(true).unwrap();
            assert!(
                !g.player(Two)
                    .battlefield
                    .iter()
                    .find(|b| b.id == r.id)
                    .unwrap()
                    .tapped
            );
        }
    }
}

#[test]
fn toils_requires_two_distinct_targets_and_keeps_each_resolution_choice_with_its_clause() {
    use forge_native::game::{CastFrom, Destination};
    let mut p = player(&["Island", "Island", "Island"]);
    p.hand.push(card("Toils of Night and Day"));
    let mut g = Game::new([p, player(&["Grizzly Bears", "Sol Ring"])]);
    g.phase = Phase::Main1;
    let a = body(&g, Two, 0);
    let b = body(&g, Two, 1);
    let source = CastFrom::Hand(0);
    assert!(
        g.cast_target_clauses(One, source, &[&[a.target()], &[a.target()]])
            .is_err()
    );
    assert_eq!(g.player(One).hand.len(), 1);
    g.cast_target_clauses(One, source, &[&[a.target()], &[b.target()]])
        .unwrap();
    g.move_from_battlefield(Two, a.id, Destination::Hand)
        .unwrap();
    assert!(g.resolve_tap_or_untap_clauses(&[true]).is_err());
    assert_eq!(g.stack_size(), 1);
    g.resolve_tap_or_untap_clauses(&[false, true]).unwrap();
    assert!(g.player(Two).battlefield[0].tapped);
}

#[test]
fn graveyard_discounts_preserve_colored_costs_and_count_artifact_creatures_once() {
    let mut p = player(&["Island", "Forest"]);
    p.graveyard = vec![card("Shock"); 10];
    p.hand.push(card("Cryptic Serpent"));
    let mut g = Game::new([p, player(&[])]);
    g.phase = Phase::Main1;
    assert!(g.cast_main(0, Target::None).is_err());
    assert!(g.player(One).battlefield.iter().all(|b| !b.tapped));
    g.add_card_to_zone(One, PlayerZone::Battlefield, card("Island"));
    g.cast_main(0, Target::None).unwrap();
    assert!(!g.player(One).battlefield[1].tapped);

    let mut p = player(&["Swamp", "Swamp", "Swamp", "Swamp"]);
    p.hand.push(card("Chitin Gravestalker"));
    p.graveyard.push(card("Ornithopter"));
    let mut g = Game::new([p, player(&[])]);
    g.phase = Phase::Main1;
    assert!(g.cast_main(0, Target::None).is_err());
    g.add_card_to_zone(One, PlayerZone::Graveyard, card("Sol Ring"));
    g.cast_main(0, Target::None).unwrap();
    assert!(g.player(One).battlefield.iter().all(|b| b.tapped));
}
