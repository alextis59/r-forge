use forge_native::{
    catalog::Catalog,
    duel::{PriorityPlay, parse_card},
    game::{
        Card, CastFrom, Destination, EquipPayment, Game, Phase, Player, Seat,
        Seat::{One, Two},
        Target,
        attachment_transfer::Choice,
        card_identity::PlayerZone,
        depths::PermanentRef,
    },
};
use std::sync::OnceLock;

const FRODO: &str = "Frodo, Determined Hero";

fn card(name: &str) -> Card<'static> {
    static DATA: OnceLock<Catalog> = OnceLock::new();
    parse_card(
        DATA.get_or_init(|| Catalog::installed().unwrap())
            .get(name)
            .unwrap(),
    )
    .unwrap_or_else(|error| panic!("{name}: {error}"))
}

fn player(board: &[&str]) -> Player<'static> {
    let mut p = Player::default();
    for name in ["Plains"; 3]
        .into_iter()
        .chain(["Island", "Island", "Mountain", "Forest"])
        .chain(board.iter().copied())
    {
        p.put_in_play(card(name));
    }
    for body in &mut p.battlefield {
        body.summoning_sick = false;
    }
    p.library = (0..5).map(|_| card("Forest")).collect();
    p
}

fn fixture(own: &[&str], other: &[&str]) -> Game<'static> {
    let mut g = Game::new([player(own), player(other)]);
    g.phase = Phase::Main1;
    g
}

fn permanent(g: &Game, seat: Seat, name: &str) -> PermanentRef {
    let id = g
        .player(seat)
        .battlefield
        .iter()
        .find(|b| b.card.name == name)
        .unwrap_or_else(|| panic!("missing {name}"))
        .id;
    PermanentRef {
        controller: seat,
        id,
    }
}

fn attached(g: &Game, gear: PermanentRef) -> Option<PermanentRef> {
    g.player(gear.controller)
        .battlefield
        .iter()
        .find(|b| b.id == gear.id)
        .and_then(|b| b.equipment_target(gear.controller))
}

fn cast(g: &mut Game<'static>, caster: Seat, name: &str, target: Target) {
    let index = g.player(caster).hand.len();
    g.add_card_to_zone(caster, PlayerZone::Hand, card(name));
    g.cast_with_priority(caster, CastFrom::Hand(index), target, 0)
        .unwrap();
    g.resolve_top().unwrap();
}

fn trace(g: &Game, case: &str, step: &str) {
    let board = |seat| {
        let mut state = g
            .player(seat)
            .battlefield
            .iter()
            .filter_map(|b| {
                if b.card.has_type("Equipment") || b.card.has_type("Aura") {
                    let name = b
                        .equipment_target(seat)
                        .or(b.enchanted)
                        .and_then(|r| {
                            g.player(r.controller)
                                .battlefield
                                .iter()
                                .find(|recipient| recipient.id == r.id)
                        })
                        .map_or_else(
                            || match b.enchanted_player {
                                Some(One) => "@one",
                                Some(Two) => "@two",
                                _ => "-",
                            },
                            |r| r.card.name,
                        );
                    Some(format!("{}>{name}", b.card.name))
                } else {
                    b.power_toughness()
                        .map(|(p, t)| format!("{}={p}/{t}/{}", b.card.name, b.marked_damage()))
                }
            })
            .collect::<Vec<_>>();
        state.sort_unstable();
        state.join(",")
    };
    println!(
        "TRACE attachment-trigger|{case}|{step}|{}|{}|{}",
        g.stack_size(),
        board(One),
        board(Two)
    );
}

fn job_trace(g: &Game, case: &str, step: &str, target: PermanentRef) {
    let body = g
        .player(target.controller)
        .battlefield
        .iter()
        .find(|b| b.id == target.id)
        .unwrap();
    let (power, toughness) = body.power_toughness().unwrap();
    let subtypes = [
        "Artificer",
        "Bear",
        "Blinkmoth",
        "Hero",
        "Knight",
        "Monk",
        "Warrior",
    ]
    .into_iter()
    .filter(|subtype| body.card.has_type(subtype))
    .collect::<Vec<_>>();
    println!(
        "TRACE attachment-trigger|job-{case}|{step}|{}|{power}/{toughness}|{}|{}|{}|{}",
        g.stack_size(),
        subtypes.join(","),
        body.card.colors == 0,
        body.ward_costs().next().is_some(),
        body.keywords().flying,
    );
}

#[test]
fn job_select_moves_creature_type_grants_with_the_equipment() {
    let mut g = fixture(&["Grizzly Bears"], &[]);
    for _ in 0..11 {
        g.add_card_to_zone(One, PlayerZone::Battlefield, card("Plains"));
    }
    let bear = permanent(&g, One, "Grizzly Bears");
    cast(&mut g, One, "Monk's Fist", Target::None);
    assert_eq!(g.stack_size(), 1);
    g.resolve_top().unwrap();
    let fist = permanent(&g, One, "Monk's Fist");
    let hero = permanent(&g, One, "Hero Token");
    job_trace(&g, "monk", "created", hero);
    assert_eq!(attached(&g, fist), Some(hero));
    g.equip(fist.id, bear.id).unwrap();
    g.resolve_top().unwrap();
    job_trace(&g, "monk", "equipped-bear", bear);
    job_trace(&g, "monk", "unequipped-hero", hero);
    let is_monk = |g: &Game, target: PermanentRef| {
        g.player(target.controller)
            .battlefield
            .iter()
            .find(|b| b.id == target.id)
            .unwrap()
            .card
            .has_type("Monk")
    };
    assert!(is_monk(&g, bear));
    assert!(!is_monk(&g, hero));

    g.add_card_to_zone(One, PlayerZone::Hand, card("Clone"));
    g.cast_with_priority(One, CastFrom::Hand(0), Target::None, 0)
        .unwrap();
    g.resolve_clone(Some(bear)).unwrap();
    let clone = PermanentRef {
        controller: One,
        id: g.player(One).battlefield.last().unwrap().id,
    };
    job_trace(&g, "monk", "clone", clone);
    assert!(!is_monk(&g, clone));

    g.phase_out(fist).unwrap();
    job_trace(&g, "monk", "phased-out", bear);
    assert!(!is_monk(&g, bear));
    g.phase_in(fist).unwrap();
    job_trace(&g, "monk", "phased-in", bear);
    assert!(is_monk(&g, bear));

    cast(&mut g, One, "Warrior's Sword", Target::None);
    g.resolve_top().unwrap();
    let sword = permanent(&g, One, "Warrior's Sword");
    g.equip(sword.id, bear.id).unwrap();
    g.resolve_top().unwrap();
    job_trace(&g, "monk", "two-equipment", bear);
    let mut history = g.checkpoint_history();
    let checkpoint = history.capture(&g).unwrap();
    g.move_from_battlefield(One, fist.id, Destination::Hand)
        .unwrap();
    job_trace(&g, "monk", "one-equipment", bear);
    assert!(!is_monk(&g, bear));
    assert!(history.restore(&mut g, &checkpoint));
    assert!(is_monk(&g, bear));
    assert_eq!(attached(&g, fist), Some(bear));
}

#[test]
fn job_equipment_combines_subtypes_with_timed_types_and_other_static_effects() {
    let mut g = fixture(&["Blinkmoth Nexus"], &[]);
    let nexus = permanent(&g, One, "Blinkmoth Nexus");
    cast(&mut g, One, "Monk's Fist", Target::None);
    g.resolve_top().unwrap();
    let fist = permanent(&g, One, "Monk's Fist");
    g.activate_animation(nexus).unwrap();
    g.resolve_top().unwrap();
    job_trace(&g, "timestamp", "animated", nexus);
    g.equip(fist.id, nexus.id).unwrap();
    g.resolve_top().unwrap();
    job_trace(&g, "timestamp", "equipped", nexus);
    g.activate_animation(nexus).unwrap();
    g.resolve_top().unwrap();
    job_trace(&g, "timestamp", "reanimated", nexus);
    assert_eq!(attached(&g, fist), Some(nexus));
    let animated = g
        .player(One)
        .battlefield
        .iter()
        .find(|b| b.id == nexus.id)
        .unwrap();
    assert!(animated.card.has_type("Blinkmoth"));
    assert!(!animated.card.has_type("Monk"));

    let mut g = fixture(&["Grizzly Bears"], &[]);
    let bear = permanent(&g, One, "Grizzly Bears");
    cast(&mut g, One, "Paladin's Arms", Target::None);
    g.resolve_top().unwrap();
    let hero = permanent(&g, One, "Hero Token");
    job_trace(&g, "paladin", "created", hero);
    let arms = permanent(&g, One, "Paladin's Arms");
    g.equip(arms.id, bear.id).unwrap();
    g.resolve_top().unwrap();
    job_trace(&g, "paladin", "equipped-bear", bear);
    job_trace(&g, "paladin", "unequipped-hero", hero);
    assert_eq!(attached(&g, arms), Some(bear));

    let mut g = fixture(&["Ornithopter"], &["Sol Ring"]);
    cast(&mut g, One, "Machinist's Arsenal", Target::None);
    g.resolve_top().unwrap();
    let hero = permanent(&g, One, "Hero Token");
    job_trace(&g, "machinist", "created", hero);
    let ornithopter = permanent(&g, One, "Ornithopter");
    g.move_from_battlefield(One, ornithopter.id, Destination::Hand)
        .unwrap();
    job_trace(&g, "machinist", "lost-artifact", hero);

    let mut g = fixture(&[], &[]);
    cast(&mut g, One, "Dragoon's Lance", Target::None);
    g.resolve_top().unwrap();
    let hero = permanent(&g, One, "Hero Token");
    job_trace(&g, "dragoon", "own-turn", hero);
    g.phase = Phase::End;
    g.advance().unwrap();
    assert_eq!(g.active, Two);
    job_trace(&g, "dragoon", "opponent-turn", hero);
}

#[test]
fn equipment_entry_triggers_attach_only_to_their_new_tokens() {
    for scenario in [
        "nettlecyst",
        "doubled",
        "choose-second",
        "panharmonicon",
        "countered",
        "left",
        "returned",
        "phased",
        "stolen",
        "rebel",
    ] {
        let mut g = match scenario {
            "nettlecyst" => fixture(
                &["Grizzly Bears", "Ornithopter", "Spear of Heliod"],
                &["Ornithopter"],
            ),
            "doubled" => fixture(&["Anointed Procession"], &[]),
            "choose-second" => fixture(&["Anointed Procession", "Glorious Anthem"], &[]),
            "panharmonicon" => fixture(&["Panharmonicon"], &[]),
            "left" | "returned" | "phased" => fixture(&["Glorious Anthem"], &[]),
            "stolen" => fixture(&[], &["Vedalken Orrery"]),
            _ => fixture(&[], &[]),
        };
        let name = match scenario {
            "nettlecyst" | "stolen" => "Nettlecyst",
            "rebel" => "Barbed Batterfist",
            _ => "Flayer Husk",
        };
        cast(&mut g, One, name, Target::None);
        let equipment = permanent(&g, One, name);
        assert_eq!(attached(&g, equipment), None);
        assert_eq!(
            g.stack_size(),
            if scenario == "panharmonicon" { 2 } else { 1 }
        );
        let label = format!("equipment-token-{scenario}");
        trace(&g, &label, "announced");
        match scenario {
            "countered" => {
                let trigger = g.abilities_on_stack().next().unwrap();
                g.add_card_to_zone(Two, PlayerZone::Hand, card("Stifle"));
                g.cast_with_priority(Two, CastFrom::Hand(0), Target::Ability(trigger.id), 0)
                    .unwrap();
            }
            "left" | "returned" => {
                g.move_from_battlefield(One, equipment.id, Destination::Hand)
                    .unwrap();
                if scenario == "returned" {
                    g.put_from_hand_onto_battlefield(One, 0).unwrap();
                }
            }
            "phased" => g.phase_out(equipment).unwrap(),
            "stolen" => cast(&mut g, Two, "Steal Artifact", equipment.target()),
            "choose-second" => {
                assert!(g.resolve_token_attachments(&[(equipment.id, 2)]).is_err());
                assert_eq!(g.stack_size(), 1);
                assert!(
                    g.player(One)
                        .battlefield
                        .iter()
                        .all(|body| !body.card.is_token)
                );
            }
            _ => {}
        }
        while g.stack_size() > 0 {
            if scenario == "choose-second" {
                g.resolve_token_attachments(&[(equipment.id, 1)]).unwrap();
            } else {
                g.resolve_top().unwrap();
            }
            trace(&g, &label, &format!("remaining-{}", g.stack_size()));
        }
        let tokens: Vec<_> = g
            .player(One)
            .battlefield
            .iter()
            .filter(|b| b.card.is_token)
            .collect();
        let expected = match scenario {
            "countered" => &[][..],
            "left" | "phased" | "doubled" | "panharmonicon" => &[(1, 1)],
            "stolen" => &[(3, 3)],
            "choose-second" => &[(1, 1), (2, 2)],
            "returned" => &[(2, 2), (1, 1)],
            "nettlecyst" => &[(4, 4)],
            "rebel" => &[(3, 1)],
            _ => unreachable!(),
        };
        assert_eq!(
            tokens
                .iter()
                .map(|b| b.power_toughness().unwrap())
                .collect::<Vec<_>>(),
            expected,
            "{scenario}"
        );
        if scenario == "choose-second" {
            assert_eq!(attached(&g, equipment).map(|r| r.id), Some(tokens[1].id));
        }
        if scenario == "stolen" {
            let stolen = permanent(&g, Two, name);
            assert_eq!(
                attached(&g, stolen),
                Some(PermanentRef {
                    controller: One,
                    id: tokens[0].id
                })
            );
        }
        if scenario == "nettlecyst" {
            let spear = permanent(&g, One, "Spear of Heliod");
            g.move_from_battlefield(One, spear.id, Destination::Hand)
                .unwrap();
            trace(&g, &label, "lost-dual-type");
            let bear = permanent(&g, One, "Grizzly Bears");
            g.equip(equipment.id, bear.id).unwrap();
            g.resolve_top().unwrap();
            trace(&g, &label, "reequipped");
            assert_eq!(attached(&g, equipment), Some(bear));
            assert!(g.player(One).battlefield.iter().all(|b| !b.card.is_token));
        }
    }
}

#[test]
fn frodo_requires_one_controlled_equipment_and_resolves_against_current_visits() {
    for case in [
        "attached",
        "declined",
        "equipment-returned",
        "recipient-left",
    ] {
        let mut g = fixture(
            &[
                "Vulshok Morningstar",
                "Bonesplitter",
                "Loxodon Warhammer",
                "Grizzly Bears",
            ],
            &["Vulshok Morningstar"],
        );
        let choice = permanent(&g, One, "Vulshok Morningstar");
        let expensive = permanent(&g, One, "Loxodon Warhammer");
        let cheap = permanent(&g, One, "Bonesplitter");
        let foreign = permanent(&g, Two, "Vulshok Morningstar");
        cast(&mut g, One, FRODO, Target::None);
        assert!(g.choose_attachment_trigger_targets(&[]).is_err());
        assert!(g.choose_attachment_trigger_targets(&[cheap]).is_err());
        assert!(g.choose_attachment_trigger_targets(&[foreign]).is_err());
        assert!(
            g.choose_attachment_trigger_targets(&[choice, expensive])
                .is_err()
        );
        g.choose_attachment_trigger_targets(&[choice]).unwrap();
        assert_eq!(g.attachment_trigger_targets(), Some(vec![choice]));
        trace(&g, case, "announced");
        let frodo = permanent(&g, One, FRODO);
        if case == "equipment-returned" {
            g.move_from_battlefield(One, choice.id, Destination::Hand)
                .unwrap();
            g.put_from_hand_onto_battlefield(One, 0).unwrap();
        }
        if case == "recipient-left" {
            g.move_from_battlefield(One, frodo.id, Destination::Hand)
                .unwrap();
        }
        g.resolve_optional_permanent_trigger(case != "declined")
            .unwrap();
        let current = permanent(&g, One, "Vulshok Morningstar");
        assert_eq!(attached(&g, current), (case == "attached").then_some(frodo));
        trace(&g, case, "resolved");
    }
}

#[test]
fn frodos_attack_attaches_equipment_and_its_own_turn_prevention_remains_active() {
    let mut g = fixture(&[FRODO, "Loxodon Warhammer"], &[]);
    let frodo = permanent(&g, One, FRODO);
    let hammer = permanent(&g, One, "Loxodon Warhammer");
    g.advance().unwrap();
    let index = g
        .player(One)
        .battlefield
        .iter()
        .position(|b| b.id == frodo.id)
        .unwrap();
    g.declare_attackers(&[index], |_| true).unwrap();
    g.choose_attachment_trigger_targets(&[hammer]).unwrap();
    trace(&g, "attack", "announced");
    g.resolve_optional_permanent_trigger(true).unwrap();
    assert_eq!(attached(&g, hammer), Some(frodo));
    cast(&mut g, Two, "Lightning Bolt", frodo.target());
    trace(&g, "attack", "damage-on-its-turn");
    assert_eq!(permanent(&g, One, FRODO), frodo);
}

#[test]
fn armory_automaton_moves_legal_equipment_of_either_controller() {
    for case in ["armory-all", "armory-partial", "armory-zero"] {
        let mut g = fixture(
            &["Vulshok Morningstar", "Grizzly Bears"],
            &["Loxodon Warhammer", "Silvercoat Lion"],
        );
        let own = permanent(&g, One, "Vulshok Morningstar");
        let other = permanent(&g, Two, "Loxodon Warhammer");
        g.attach_permanent(own, permanent(&g, One, "Grizzly Bears"))
            .unwrap();
        g.attach_permanent(other, permanent(&g, Two, "Silvercoat Lion"))
            .unwrap();
        cast(&mut g, One, "Armory Automaton", Target::None);
        let all = [own, other];
        assert!(g.choose_attachment_trigger_targets(&[own, own]).is_err());
        g.choose_attachment_trigger_targets(if case == "armory-zero" { &[] } else { &all })
            .unwrap();
        trace(&g, case, "announced");
        if case == "armory-partial" {
            g.move_from_battlefield(Two, other.id, Destination::Hand)
                .unwrap();
        }
        g.resolve_optional_permanent_trigger(true).unwrap();
        let host = permanent(&g, One, "Armory Automaton");
        assert_eq!(
            attached(&g, own),
            Some(if case == "armory-zero" {
                permanent(&g, One, "Grizzly Bears")
            } else {
                host
            })
        );
        if case == "armory-all" {
            assert_eq!(attached(&g, other), Some(host));
        }
        trace(&g, case, "resolved");
    }
}

#[test]
fn self_attachment_and_sigardas_aid_attach_the_correct_equipment() {
    let mut armor = fixture(&["Grizzly Bears"], &["Silvercoat Lion"]);
    cast(&mut armor, One, "Bramble Armor", Target::None);
    let target = permanent(&armor, One, "Grizzly Bears");
    assert!(
        armor
            .choose_attachment_trigger_targets(&[permanent(&armor, Two, "Silvercoat Lion")])
            .is_err()
    );
    armor.choose_attachment_trigger_targets(&[target]).unwrap();
    trace(&armor, "armor", "announced");
    armor.resolve_stack().unwrap();
    assert_eq!(
        attached(&armor, permanent(&armor, One, "Bramble Armor")),
        Some(target)
    );
    trace(&armor, "armor", "resolved");

    let mut aid = fixture(&["Sigarda's Aid", "Grizzly Bears", "Bonesplitter"], &[]);
    aid.active = Two;
    aid.add_card_to_zone(One, PlayerZone::Hand, card("Grizzly Bears"));
    assert!(
        aid.cast_with_priority(One, CastFrom::Hand(0), Target::None, 0)
            .is_err()
    );
    cast(&mut aid, One, "Vulshok Morningstar", Target::None);
    let target = permanent(&aid, One, "Grizzly Bears");
    aid.choose_attachment_trigger_targets(&[target]).unwrap();
    trace(&aid, "aid", "announced");
    aid.resolve_optional_permanent_trigger(true).unwrap();
    assert_eq!(
        attached(&aid, permanent(&aid, One, "Vulshok Morningstar")),
        Some(target)
    );
    assert_eq!(attached(&aid, permanent(&aid, One, "Bonesplitter")), None);
    trace(&aid, "aid", "resolved");
}

#[test]
fn attachment_follow_ups_apply_to_the_creature_and_expire_at_cleanup() {
    for mode in ["armor-held", "armor-gone"] {
        let mut g = fixture(&["Grizzly Bears"], &[]);
        let target = permanent(&g, One, "Grizzly Bears");
        cast(&mut g, One, "Celestial Armor", Target::None);
        g.choose_attachment_trigger_targets(&[target]).unwrap();
        if mode == "armor-gone" {
            let gear = permanent(&g, One, "Celestial Armor");
            g.move_from_battlefield(One, gear.id, Destination::Hand)
                .unwrap();
        }
        g.resolve_stack().unwrap();
        let read = |g: &Game, step| {
            let bear = g
                .player(One)
                .battlefield
                .iter()
                .find(|b| b.id == target.id)
                .unwrap();
            println!(
                "TRACE attachment-trigger|{mode}|{step}|{}|{}|{}",
                g.stack_size(),
                bear.has_hexproof(),
                bear.has_indestructible()
            );
            (bear.has_hexproof(), bear.has_indestructible())
        };
        assert_eq!(read(&g, "follow-up"), (true, true));
        g.phase = Phase::End;
        g.advance().unwrap();
        assert_eq!(read(&g, "cleanup"), (false, false));
    }

    let mut g = fixture(&["Prodigal Sorcerer", "Swamp"], &["Silvercoat Lion"]);
    let pinger = permanent(&g, One, "Prodigal Sorcerer");
    let lion = permanent(&g, Two, "Silvercoat Lion");
    cast(&mut g, One, "Barbed Bloodletter", Target::None);
    g.choose_attachment_trigger_targets(&[pinger]).unwrap();
    g.resolve_stack().unwrap();
    g.activate_damage(One, pinger.id, lion.target()).unwrap();
    g.resolve_stack().unwrap();
    let target = g
        .player(Two)
        .battlefield
        .iter()
        .find(|b| b.id == lion.id)
        .unwrap();
    assert_eq!((target.minus_one_counters, target.marked_damage()), (1, 0));
    println!(
        "TRACE attachment-trigger|bloodletter|damage|{}|{}",
        target.minus_one_counters,
        target.marked_damage()
    );
}

#[test]
fn heros_blade_transfer_is_optional_and_stays_with_one_battlefield_visit() {
    let mut game = fixture(&["Hero's Blade"], &[]);
    let blade = permanent(&game, One, "Hero's Blade");
    cast(&mut game, One, "Grizzly Bears", Target::None);
    assert_eq!(game.stack_size(), 0);
    trace(&game, "blade", "nonlegendary");

    cast(&mut game, One, "Isamaru, Hound of Konda", Target::None);
    let dog = permanent(&game, One, "Isamaru, Hound of Konda");
    assert_eq!(game.attachment_transfer_target(), None);
    assert_eq!(game.attachment_transfer_options(), Some(vec![blade]));
    trace(&game, "blade", "announced");
    let mut accepted = game.clone();
    accepted
        .resolve_attachment_transfer(Choice::Accept)
        .unwrap();
    assert_eq!(attached(&accepted, blade), Some(dog));
    trace(&accepted, "blade", "accepted");
    let mut declined = game.clone();
    declined
        .resolve_attachment_transfer(Choice::Decline)
        .unwrap();
    assert_eq!(attached(&declined, blade), None);
    trace(&declined, "blade", "declined");

    game.move_from_battlefield(One, dog.id, Destination::Hand)
        .unwrap();
    game.put_from_hand_onto_battlefield(One, 0).unwrap();
    assert_ne!(permanent(&game, One, "Isamaru, Hound of Konda"), dog);
    game.resolve_attachment_transfer(Choice::Decline).unwrap();
    assert_eq!(game.attachment_transfer_options(), Some(vec![]));
    game.resolve_attachment_transfer(Choice::Accept).unwrap();
    assert_eq!(attached(&game, blade), None);
    trace(&game, "blade", "returned");
}

#[test]
fn battlemaster_moves_equipment_from_both_players_at_resolution() {
    let mut game = fixture(&["Bonesplitter", "Mountain"], &["Vulshok Morningstar"]);
    let own = permanent(&game, One, "Bonesplitter");
    let foreign = permanent(&game, Two, "Vulshok Morningstar");
    cast(&mut game, One, "Vulshok Battlemaster", Target::None);
    let warrior = permanent(&game, One, "Vulshok Battlemaster");
    assert_eq!(game.attachment_transfer_options(), Some(vec![own, foreign]));
    assert!(game.resolve_attachment_transfer(Choice::Decline).is_err());
    trace(&game, "battlemaster", "announced");

    game.move_from_battlefield(One, own.id, Destination::Hand)
        .unwrap();
    game.add_card_to_zone(One, PlayerZone::Battlefield, card("Loxodon Warhammer"));
    let new = permanent(&game, One, "Loxodon Warhammer");
    assert_eq!(game.attachment_transfer_options(), Some(vec![new, foreign]));
    game.resolve_attachment_transfer(Choice::Accept).unwrap();
    assert_eq!(attached(&game, new), Some(warrior));
    assert_eq!(attached(&game, foreign), Some(warrior));
    trace(&game, "battlemaster", "resolved");
}

#[test]
fn ardenn_can_choose_some_controlled_attachments_for_its_combat_target() {
    let mut game = fixture(
        &[
            "Ardenn, Intrepid Archaeologist",
            "Bonesplitter",
            "Loxodon Warhammer",
            "Grizzly Bears",
            "Silvercoat Lion",
        ],
        &["Vulshok Morningstar", "Deadly Insect"],
    );
    let bear = permanent(&game, One, "Grizzly Bears");
    let shrouded = permanent(&game, Two, "Deadly Insect");
    let blade = permanent(&game, One, "Bonesplitter");
    let hammer = permanent(&game, One, "Loxodon Warhammer");
    let foreign = permanent(&game, Two, "Vulshok Morningstar");
    let lion = permanent(&game, One, "Silvercoat Lion");
    cast(&mut game, One, "Shielded by Faith", lion.target());
    let shield = permanent(&game, One, "Shielded by Faith");
    game.advance().unwrap();
    assert!(
        game.choose_attachment_transfer_target(shrouded.target())
            .is_err()
    );
    game.choose_attachment_transfer_target(Target::Player(Two))
        .unwrap();
    assert_eq!(game.attachment_transfer_options(), Some(vec![]));
    game.choose_attachment_transfer_target(bear.target())
        .unwrap();
    assert_eq!(
        game.attachment_transfer_options(),
        Some(vec![blade, hammer, shield])
    );
    assert!(
        game.resolve_attachment_transfer(Choice::Select(&[foreign]))
            .is_err()
    );
    trace(&game, "ardenn", "announced");
    game.resolve_attachment_transfer(Choice::Select(&[hammer, shield]))
        .unwrap();
    assert_eq!(attached(&game, hammer), Some(bear));
    assert_eq!(attached(&game, blade), None);
    assert_eq!(attached(&game, foreign), None);
    trace(&game, "ardenn", "resolved");
}

#[test]
fn ardenn_moves_only_legal_auras_to_a_player_and_skips_a_returned_permanent() {
    let mut game = fixture(
        &[
            "Ardenn, Intrepid Archaeologist",
            "Grizzly Bears",
            "Bonesplitter",
            "Swamp",
            "Swamp",
        ],
        &[],
    );
    cast(&mut game, One, "Cruel Reality", Target::Player(One));
    let curse = permanent(&game, One, "Cruel Reality");
    let bear = permanent(&game, One, "Grizzly Bears");
    game.advance().unwrap();

    let mut returned = game.clone();
    returned
        .choose_attachment_transfer_target(bear.target())
        .unwrap();
    returned
        .move_from_battlefield(One, bear.id, Destination::Hand)
        .unwrap();
    returned.put_from_hand_onto_battlefield(One, 0).unwrap();
    returned
        .resolve_attachment_transfer(Choice::Accept)
        .unwrap();
    trace(&returned, "ardenn-return", "resolved");

    game.choose_attachment_transfer_target(Target::Player(Two))
        .unwrap();
    assert_eq!(game.attachment_transfer_options(), Some(vec![curse]));
    trace(&game, "ardenn-player", "announced");
    game.resolve_attachment_transfer(Choice::Select(&[curse]))
        .unwrap();
    assert_eq!(
        game.player(One)
            .battlefield
            .iter()
            .find(|body| body.id == curse.id)
            .unwrap()
            .enchanted_player,
        Some(Two)
    );
    trace(&game, "ardenn-player", "resolved");
}

#[test]
fn dredging_claw_uses_the_graveyard_of_origin_even_under_another_controller() {
    let mut game = fixture(&["Dredging Claw"], &["Swamp"]);
    let claw = permanent(&game, One, "Dredging Claw");
    cast(&mut game, One, "Grizzly Bears", Target::None);
    assert_eq!(game.stack_size(), 0);
    trace(&game, "dredging-claw", "cast-from-hand");

    let bear = permanent(&game, One, "Grizzly Bears");
    game.move_from_battlefield(One, bear.id, Destination::Graveyard)
        .unwrap();
    let graveyard_id = game.player(One).graveyard[0].graveyard_id.unwrap();
    game.active = Two;
    cast(
        &mut game,
        Two,
        "Reanimate",
        Target::Graveyard {
            owner: One,
            first: graveyard_id,
            second: None,
        },
    );
    assert_eq!(game.attachment_transfer_target(), None);
    assert_eq!(game.attachment_transfer_options(), Some(vec![claw]));
    trace(&game, "dredging-claw", "announced");
    game.resolve_attachment_transfer(Choice::Accept).unwrap();
    assert_eq!(
        attached(&game, claw),
        Some(permanent(&game, Two, "Grizzly Bears"))
    );
    trace(&game, "dredging-claw", "resolved");
}

#[test]
fn shikari_enables_equip_in_response_without_enabling_fortify_or_spells() {
    let mut game = fixture(
        &[
            "Leonin Shikari",
            "Grizzly Bears",
            "Vulshok Morningstar",
            "Darksteel Garrison",
        ],
        &[],
    );
    let shikari = permanent(&game, One, "Leonin Shikari");
    let gear = permanent(&game, One, "Vulshok Morningstar");
    let bear = permanent(&game, One, "Grizzly Bears");
    let fort = permanent(&game, One, "Darksteel Garrison");
    let land = permanent(&game, One, "Mountain");
    let action = PriorityPlay::Equip {
        source: gear.id,
        target: bear.id,
    };
    game.active = Two;
    game.add_card_to_zone(One, PlayerZone::Hand, card("Bonesplitter"));
    assert!(
        game.cast_with_priority(One, CastFrom::Hand(0), Target::None, 0)
            .is_err()
    );
    assert!(
        game.play_priority_action(
            One,
            PriorityPlay::Equip {
                source: fort.id,
                target: land.id
            }
        )
        .is_err()
    );
    game.add_card_to_zone(Two, PlayerZone::Hand, card("Lightning Bolt"));
    game.cast_with_priority(Two, CastFrom::Hand(0), bear.target(), 0)
        .unwrap();
    let mut forbidden = game.clone();
    forbidden
        .move_from_battlefield(One, shikari.id, Destination::Hand)
        .unwrap();
    assert!(forbidden.play_priority_action(One, action.clone()).is_err());

    game.play_priority_action(One, action).unwrap();
    trace(&game, "shikari", "responded");
    game.move_from_battlefield(One, shikari.id, Destination::Hand)
        .unwrap();
    game.resolve_stack().unwrap();
    assert_eq!(attached(&game, gear), Some(bear));
    trace(&game, "shikari", "resolved");
}

fn tapped_lands(game: &Game, seat: Seat) -> usize {
    game.player(seat)
        .battlefield
        .iter()
        .filter(|body| body.tapped && body.card.is_land())
        .count()
}

#[test]
fn forge_anew_returns_selected_equipment_and_counts_all_equip_activations() {
    let mut game = fixture(&["Grizzly Bears", "Vulshok Morningstar"], &[]);
    let bear = permanent(&game, One, "Grizzly Bears");
    let morningstar = permanent(&game, One, "Vulshok Morningstar");
    game.add_card_to_zone(One, PlayerZone::Graveyard, card("Bonesplitter"));
    game.add_card_to_zone(One, PlayerZone::Graveyard, card("Loxodon Warhammer"));
    let buried = game.player(One).graveyard[0].graveyard_id.unwrap();
    cast(&mut game, One, "Forge Anew", Target::None);
    game.choose_entry_card_target(Target::Graveyard {
        owner: One,
        first: buried,
        second: None,
    })
    .unwrap();
    game.resolve_entry_return(true).unwrap();
    let recovered = permanent(&game, One, "Bonesplitter");
    trace(&game, "forge-anew", "recovered");
    game.advance().unwrap();

    let mut paid_first = game.clone();
    paid_first
        .equip_with_payment(One, recovered.id, bear.id, EquipPayment::Printed)
        .unwrap();
    assert_eq!(tapped_lands(&paid_first, One), 4);
    assert!(
        paid_first
            .equip_with_payment(One, morningstar.id, bear.id, EquipPayment::FreeFirst)
            .is_err()
    );

    let mut history = game.checkpoint_history();
    let checkpoint = history.capture(&game).unwrap();
    assert!(
        game.equip_with_payment(One, recovered.id, recovered.id, EquipPayment::FreeFirst)
            .is_err()
    );
    game.equip_with_payment(One, recovered.id, bear.id, EquipPayment::FreeFirst)
        .unwrap();
    assert!(history.restore(&mut game, &checkpoint));
    game.equip_with_payment(One, recovered.id, bear.id, EquipPayment::FreeFirst)
        .unwrap();
    assert!(
        game.equip_with_payment(One, morningstar.id, bear.id, EquipPayment::FreeFirst)
            .is_err()
    );
    game.resolve_top().unwrap();
    assert_eq!(attached(&game, recovered), Some(bear));
    assert_eq!(tapped_lands(&game, One), 3);
    trace(&game, "forge-anew", "first-free");
    game.equip_with_payment(One, morningstar.id, bear.id, EquipPayment::Printed)
        .unwrap();
    game.resolve_top().unwrap();
    assert_eq!(tapped_lands(&game, One), 5);
    trace(&game, "forge-anew", "second-paid");

    game.phase = Phase::End;
    game.advance().unwrap();
    assert_eq!(game.active, Two);
    assert!(
        game.equip_with_payment(One, recovered.id, bear.id, EquipPayment::FreeFirst)
            .is_err()
    );
    game.phase = Phase::End;
    game.advance().unwrap();
    assert_eq!(game.active, One);
    game.equip_with_payment(One, recovered.id, bear.id, EquipPayment::FreeFirst)
        .unwrap();
    game.resolve_top().unwrap();
    trace(&game, "forge-anew", "next-own-turn");
}
