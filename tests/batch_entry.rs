use forge_native::{
    catalog::Catalog,
    duel::{AiPolicy, main_phase_with_limit, parse_card},
    game::{
        Card, CastFrom, Destination, EquipPayment, Game, GraveyardReturn, Phase, Player, Seat,
        Seat::{One, Two},
        Target,
        card_identity::PlayerZone,
        depths::PermanentRef,
    },
    mana::Color,
};
use std::sync::OnceLock;

fn card(n: &str) -> Card<'static> {
    static DB: OnceLock<Catalog> = OnceLock::new();
    parse_card(
        DB.get_or_init(|| Catalog::installed().unwrap())
            .get(n)
            .unwrap(),
    )
    .unwrap()
}
fn make_player(board: &[&str], hand: &[&str], yard: &[&str]) -> Player<'static> {
    let mut p = Player::default();
    for n in board {
        p.put_in_play(card(n));
    }
    p.hand = hand.iter().map(|n| card(n)).collect();
    p.graveyard = yard.iter().map(|n| card(n)).collect();
    p.library = vec![card("Forest"); 4];
    p
}
fn game(p: Player<'static>, q: Player<'static>) -> Game<'static> {
    let mut g = Game::with_starting_player([p, q], One);
    g.phase = Phase::Main1;
    g
}
fn return_all(g: &mut Game) {
    let rule = GraveyardReturn::from_script(
        "DB$ ChangeZoneAll | ChangeType$ Permanent.YouOwn | Origin$ Graveyard | Destination$ Battlefield",
    )
    .unwrap();
    g.return_from_graveyards(One, rule);
    g.check_state_effects();
}

fn trigger_player(board: &[&str]) -> Player<'static> {
    make_player(
        &[
            &[
                "Plains", "Plains", "Plains", "Plains", "Plains", "Plains", "Island", "Island",
                "Forest", "Forest", "Forest", "Swamp",
            ],
            board,
        ]
        .concat(),
        &[],
        &[],
    )
}

fn trigger_fixture(board: &[&str], other: &[&str]) -> Game<'static> {
    game(trigger_player(board), trigger_player(other))
}

fn cast_for_entry(g: &mut Game<'static>, seat: Seat, name: &str, target: Target) {
    let hand = g.player(seat).hand.len();
    g.add_card_to_zone(seat, PlayerZone::Hand, card(name));
    g.cast_with_priority(seat, CastFrom::Hand(hand), target, 0)
        .unwrap();
    g.resolve_top().unwrap();
}

fn enter(g: &mut Game<'static>, seat: Seat, name: &str) {
    let hand = g.player(seat).hand.len();
    g.add_card_to_zone(seat, PlayerZone::Hand, card(name));
    g.put_from_hand_onto_battlefield(seat, hand).unwrap();
}

fn reference(g: &Game, seat: Seat, name: &str) -> PermanentRef {
    let id = g
        .player(seat)
        .battlefield
        .iter()
        .find(|b| b.card.name == name)
        .unwrap()
        .id;
    PermanentRef {
        controller: seat,
        id,
    }
}

fn trace_entry(g: &Game, case: &str, step: &str) {
    let p = g.player(One);
    let observer = p
        .battlefield
        .iter()
        .find(|b| matches!(b.card.name, "Elvish Archivist" | "Cloakwood Swarmkeeper"));
    println!(
        "TRACE entry-limits|{case}|{step}|{}|{}|{}|{}|{}",
        g.stack_size(),
        p.hand.len(),
        g.player(Two).hand.len(),
        p.battlefield.iter().filter(|b| b.card.is_token).count(),
        observer.map_or(0, |b| b.plus_one_counters)
    );
}

#[test]
fn kili_counts_trigger_activations_before_resolution_and_resets_per_visit_and_turn() {
    const KILI: &str = "Kíli the Resourceful";
    let mut g = trigger_fixture(&[KILI, "Panharmonicon"], &[]);
    enter(&mut g, One, "Fellwar Stone");
    assert_eq!(g.stack_size(), 0);
    let mut history = g.checkpoint_history();
    let before = history.capture(&g).unwrap();
    enter(&mut g, One, "Bonesplitter");
    assert_eq!(g.stack_size(), 1);
    assert!(history.restore(&mut g, &before));
    enter(&mut g, One, "Bonesplitter");
    assert_eq!(g.stack_size(), 1);
    trace_entry(&g, "kili", "first");

    let mut after_story = g.clone();
    after_story.resolve_stack().unwrap();
    let blade = reference(&after_story, One, "Bonesplitter");
    let kili = reference(&after_story, One, KILI);
    after_story
        .equip_with_payment(One, blade.id, kili.id, EquipPayment::FreeFirst)
        .unwrap();
    after_story.resolve_stack().unwrap();
    assert!(
        after_story
            .equip_with_payment(One, blade.id, kili.id, EquipPayment::FreeFirst)
            .is_err()
    );

    let trigger = g.abilities_on_stack().next().unwrap();
    cast_for_entry(&mut g, Two, "Stifle", Target::Ability(trigger.id));
    assert_eq!(g.stack_size(), 0);
    enter(&mut g, One, "Vulshok Morningstar");
    assert_eq!(g.stack_size(), 0);
    trace_entry(&g, "kili", "countered-then-capped");

    g.phase = Phase::End;
    g.advance().unwrap();
    assert_eq!(g.active, Two);
    enter(&mut g, One, "Loxodon Warhammer");
    assert_eq!(g.stack_size(), 1);
    g.resolve_stack().unwrap();
    trace_entry(&g, "kili", "next-turn");

    g.move_from_battlefield(One, kili.id, Destination::Hand)
        .unwrap();
    let host = g
        .player(One)
        .hand
        .iter()
        .position(|c| c.name == KILI)
        .unwrap();
    g.put_from_hand_onto_battlefield(One, host).unwrap();
    assert_eq!(g.stack_size(), 0);
    enter(&mut g, One, "Accorder's Shield");
    assert_eq!(g.stack_size(), 1);
    g.resolve_stack().unwrap();
    trace_entry(&g, "kili", "new-visit");
}

#[test]
fn group_entry_triggers_count_a_whole_event_and_keep_independent_limits() {
    let mut g = trigger_fixture(
        &["Elvish Archivist", "Welcoming Vampire", "Panharmonicon"],
        &[],
    );
    cast_for_entry(&mut g, One, "Servo Exhibition", Target::None);
    assert_eq!(g.stack_size(), 2);
    trace_entry(&g, "group", "two-servos");
    g.resolve_stack().unwrap();
    trace_entry(&g, "group", "first-effects");

    cast_for_entry(&mut g, One, "Glorious Anthem", Target::None);
    assert_eq!(g.stack_size(), 1);
    g.resolve_stack().unwrap();
    trace_entry(&g, "group", "independent-enchantment");

    cast_for_entry(&mut g, One, "Servo Exhibition", Target::None);
    assert_eq!(g.stack_size(), 0);
    trace_entry(&g, "group", "second-pair-capped");

    let mut g = trigger_fixture(&["Welcoming Vampire", "Panharmonicon"], &["Torpor Orb"]);
    cast_for_entry(&mut g, One, "Servo Exhibition", Target::None);
    assert_eq!(g.stack_size(), 0);
    trace_entry(&g, "disabled", "first");
    let orb = reference(&g, Two, "Torpor Orb");
    g.move_from_battlefield(Two, orb.id, Destination::Graveyard)
        .unwrap();
    cast_for_entry(&mut g, One, "Raise the Alarm", Target::None);
    assert_eq!(g.stack_size(), 1);
    g.resolve_stack().unwrap();
    trace_entry(&g, "disabled", "after-orb");

    let mut g = trigger_fixture(&["Cloakwood Swarmkeeper", "Panharmonicon"], &[]);
    cast_for_entry(&mut g, One, "Servo Exhibition", Target::None);
    assert_eq!(g.stack_size(), 2);
    trace_entry(&g, "uncapped-group", "doubled-event");
    g.resolve_stack().unwrap();
    trace_entry(&g, "uncapped-group", "resolved");

    let mut g = trigger_fixture(&["Mechan Assembler", "Panharmonicon"], &[]);
    enter(&mut g, One, "Fellwar Stone");
    assert_eq!(g.stack_size(), 1);
    g.resolve_stack().unwrap();
    assert_eq!(
        g.player(One)
            .battlefield
            .iter()
            .filter(|b| b.card.is_token)
            .count(),
        1
    );
    trace_entry(&g, "assembler", "one-token");
}

#[test]
fn limited_entry_trigger_keeps_its_count_when_the_source_changes_controller() {
    let name = "Kíli the Resourceful";
    let mut g = trigger_fixture(&[name], &["Vedalken Orrery"]);
    enter(&mut g, One, "Bonesplitter");
    g.resolve_stack().unwrap();
    let host = reference(&g, One, name);
    cast_for_entry(&mut g, Two, "Control Magic", host.target());
    assert!(
        g.player(Two)
            .battlefield
            .iter()
            .any(|b| b.card.name == name)
    );
    enter(&mut g, Two, "Vulshok Morningstar");
    assert_eq!(g.stack_size(), 0);
    trace_entry(&g, "kili-control", "kept-count");
}

#[test]
fn entry_draws_use_the_appropriate_player_and_allow_declining() {
    let mut g = trigger_fixture(&["Kavu Lair", "Elemental Bond", "Soul of the Harvest"], &[]);
    enter(&mut g, Two, "Rumbling Baloth");
    assert_eq!(g.stack_size(), 1);
    g.resolve_stack().unwrap();
    trace_entry(&g, "draw", "opponent-enters");
    assert_eq!(g.player(One).hand.len(), 0);
    assert_eq!(g.player(Two).hand.len(), 1);

    cast_for_entry(&mut g, One, "Raise the Alarm", Target::None);
    assert_eq!(g.stack_size(), 0);
    enter(&mut g, One, "Grizzly Bears");
    g.resolve_optional_permanent_trigger(false).unwrap();
    trace_entry(&g, "draw", "declined");
    enter(&mut g, One, "Rumbling Baloth");
    assert_eq!(g.stack_size(), 3);
    g.resolve_stack().unwrap();
    assert_eq!(g.player(One).hand.len(), 3);
    trace_entry(&g, "draw", "accepted");
}

#[test]
fn entry_damage_to_each_opponent_excludes_controller_and_teammate() {
    let first = make_player(&["Reckless Fireweaver"], &[], &[]);
    let mut g = Game::before_table_play(
        vec![
            first,
            Player::default(),
            Player::default(),
            Player::default(),
        ],
        One,
        &[Some(0), Some(1), Some(0), Some(1)],
    )
    .unwrap();
    g.phase = Phase::Main1;

    enter(&mut g, One, "Fellwar Stone");
    assert_eq!(g.stack_size(), 1);
    g.resolve_stack().unwrap();
    assert_eq!(Seat::ALL.map(|seat| g.player(seat).life), [20, 19, 20, 19]);
}

fn trace_condition(g: &Game, scenario: &str, step: &str) {
    let p = g.player(One);
    let q = g.player(Two);
    let mut exile = q.exile.iter().map(|card| card.name).collect::<Vec<_>>();
    exile.sort_unstable();
    println!(
        "TRACE entry-conditions|{scenario}|{step}|{}|{}|{}|{}|{}",
        g.stack_size(),
        p.hand.len(),
        q.hand.len(),
        q.life,
        exile.join(",")
    );
}

#[test]
fn guardian_project_rechecks_names_on_resolution_and_uses_the_entrants_last_known_name() {
    let mut g = trigger_fixture(&["Guardian Project"], &["Grizzly Bears"]);
    enter(&mut g, One, "Grizzly Bears");
    assert_eq!(g.stack_size(), 1);
    trace_condition(&g, "project", "opposing-copy");
    g.add_card_to_zone(One, PlayerZone::Graveyard, card("Grizzly Bears"));
    g.resolve_top().unwrap();
    assert!(g.player(One).hand.is_empty());
    trace_condition(&g, "project", "same-name-moved-to-graveyard");

    enter(&mut g, One, "Grizzly Bears");
    assert_eq!(g.stack_size(), 0);
    enter(&mut g, One, "Silvercoat Lion");
    let lion = reference(&g, One, "Silvercoat Lion");
    g.move_from_battlefield(One, lion.id, Destination::Hand)
        .unwrap();
    g.resolve_stack().unwrap();
    assert_eq!(g.player(One).hand.len(), 2);
    trace_condition(&g, "project", "entrant-bounced");

    g.add_card_to_zone(One, PlayerZone::Hand, card("Battering Craghorn"));
    g.add_card_to_zone(One, PlayerZone::Graveyard, card("Battering Craghorn"));
    g.cast_morph(One, CastFrom::Hand(g.player(One).hand.len() - 1))
        .unwrap();
    g.resolve_top().unwrap();
    assert_eq!(g.stack_size(), 1);
    g.resolve_stack().unwrap();
    trace_condition(&g, "project", "face-down");
}

#[test]
fn conundrum_counts_lands_that_left_and_lets_the_entrant_controller_choose() {
    let mut g = trigger_fixture(&["Confounding Conundrum"], &[]);
    enter(&mut g, Two, "Mountain");
    assert_eq!(g.stack_size(), 0);
    trace_condition(&g, "conundrum", "first-land");
    let old = reference(&g, Two, "Mountain");
    g.move_from_battlefield(Two, old.id, Destination::Graveyard)
        .unwrap();
    enter(&mut g, Two, "Mountain");
    assert_eq!(g.stack_size(), 1);
    trace_condition(&g, "conundrum", "second-land");
    let own = reference(&g, One, "Plains");
    let their_pick = reference(&g, Two, "Island");
    assert!(g.resolve_return_land(Some(own)).is_err());
    g.resolve_return_land(Some(their_pick)).unwrap();
    assert_eq!(g.player(Two).hand[0].name, "Island");
    trace_condition(&g, "conundrum", "bounced");
}

#[test]
fn tunnel_ignus_counts_the_simultaneous_land_batch_and_resets_at_turn_end() {
    let mut g = trigger_fixture(&["Tunnel Ignus"], &[]);
    for name in ["Mountain", "Swamp"] {
        g.add_card_to_zone(Two, PlayerZone::Graveyard, card(name));
    }
    g.active = Two;
    cast_for_entry(&mut g, Two, "Splendid Reclamation", Target::None);
    trace_condition(&g, "tunnel", "simultaneous");
    g.resolve_stack().unwrap();
    trace_condition(&g, "tunnel", "resolved");
    assert_eq!(g.player(Two).life, 14);
    g.phase = Phase::End;
    g.advance().unwrap();
    enter(&mut g, Two, "Mountain");
    assert_eq!(g.stack_size(), 0);
    trace_condition(&g, "tunnel", "new-turn");
}

#[test]
fn sire_exiles_from_the_entrant_controllers_library_and_draws_for_its_controller() {
    let mut opponent = trigger_player(&[]);
    opponent.library = ["Island", "Plains", "Forest"].map(card).to_vec();
    let mut g = game(trigger_player(&["Sire of Stagnation"]), opponent);
    enter(&mut g, Two, "Mountain");
    trace_condition(&g, "sire", "announced");
    g.resolve_stack().unwrap();
    assert_eq!(g.player(Two).library.len(), 1);
    assert_eq!(g.player(One).hand.len(), 2);
    trace_condition(&g, "sire", "first-exile");
    enter(&mut g, Two, "Forest");
    g.resolve_stack().unwrap();
    assert_eq!(g.player(Two).exile.len(), 3);
    assert_eq!(g.player(One).hand.len(), 4);
    trace_condition(&g, "sire", "short-library");
}

#[test]
fn river_kelpie_observes_an_opponents_flashback_and_graveyard_entry() {
    let mut g = trigger_fixture(&["River Kelpie"], &[]);
    cast_for_entry(&mut g, Two, "Think Twice", Target::None);
    assert_eq!(g.stack_size(), 0);
    g.cast_with_priority(Two, CastFrom::ManaFlashback(0), Target::None, 0)
        .unwrap();
    assert_eq!(g.stack_size(), 2);
    trace_condition(&g, "kelpie", "flashback-announced");
    g.resolve_stack().unwrap();
    trace_condition(&g, "kelpie", "flashback-resolved");

    g.active = Two;
    g.add_card_to_zone(Two, PlayerZone::Graveyard, card("Grizzly Bears"));
    let id = g.player(Two).graveyard[0].graveyard_id.unwrap();
    cast_for_entry(
        &mut g,
        Two,
        "Reanimate",
        Target::Graveyard {
            owner: Two,
            first: id,
            second: None,
        },
    );
    assert_eq!(g.stack_size(), 1);
    g.resolve_stack().unwrap();
    trace_condition(&g, "kelpie", "another-entrant");

    let kelpie = reference(&g, One, "River Kelpie");
    g.add_card_to_zone(Two, PlayerZone::Battlefield, card("Mountain"));
    cast_for_entry(&mut g, Two, "Lightning Bolt", kelpie.target());
    trace_condition(&g, "kelpie", "persist-announced");
    g.resolve_stack().unwrap();
    assert_ne!(reference(&g, One, "River Kelpie"), kelpie);
    assert_eq!(g.player(One).hand.len(), 3);
    trace_condition(&g, "kelpie", "persisted");
}

fn trace_named_group(g: &Game, scenario: &str, step: &str) {
    let names = |r: Seat, zone| {
        let p = g.player(r);
        let mut names: Vec<_> = match zone {
            PlayerZone::Battlefield => p
                .battlefield
                .iter()
                .filter(|b| !b.card.is_land())
                .map(|b| (b.card.name, b.card.is_token))
                .collect(),
            PlayerZone::Exile => p.exile.iter().map(|c| (c.name, c.is_token)).collect(),
            _ => unreachable!(),
        };
        names.sort_unstable();
        names
            .into_iter()
            .map(|(name, token)| {
                if token {
                    format!("{name}*")
                } else {
                    name.to_owned()
                }
            })
            .collect::<Vec<_>>()
            .join(",")
    };
    println!(
        "TRACE named-groups|{scenario}|{step}|{}|{}|{}|{}|{}",
        g.stack_size(),
        names(One, PlayerZone::Battlefield),
        names(Two, PlayerZone::Battlefield),
        names(One, PlayerZone::Exile),
        names(Two, PlayerZone::Exile)
    );
}

#[test]
fn pulse_affects_untargetable_copies_and_needs_the_original_target_to_stay_legal() {
    let mut g = trigger_fixture(&["Grizzly Bears", "Lightning Greaves"], &["Grizzly Bears"]);
    let own_bear = reference(&g, One, "Grizzly Bears");
    let target = reference(&g, Two, "Grizzly Bears");
    g.attach_permanent(reference(&g, One, "Lightning Greaves"), own_bear)
        .unwrap();
    g.add_card_to_zone(One, PlayerZone::Hand, card("Maelstrom Pulse"));
    assert!(g.cast_main(0, own_bear.target()).is_err());
    g.cast_main(0, target.target()).unwrap();
    trace_named_group(&g, "pulse", "announced");

    let mut gone = g.clone();
    gone.move_from_battlefield(Two, target.id, Destination::Hand)
        .unwrap();
    gone.resolve_stack().unwrap();
    assert!(
        gone.player(One)
            .graveyard
            .iter()
            .all(|c| c.name != "Grizzly Bears")
    );
    trace_named_group(&gone, "pulse", "illegal-target");

    enter(&mut g, Two, "Grizzly Bears");
    g.resolve_stack().unwrap();
    assert_eq!(
        g.player(One)
            .graveyard
            .iter()
            .filter(|c| c.name == "Grizzly Bears")
            .count(),
        1
    );
    assert_eq!(
        g.player(Two)
            .graveyard
            .iter()
            .filter(|c| c.name == "Grizzly Bears")
            .count(),
        2
    );
    trace_named_group(&g, "pulse", "resolved");
}

#[test]
fn echoing_truth_returns_every_named_token_and_ashes_limits_the_other_exiles() {
    let mut g = trigger_fixture(&[], &[]);
    cast_for_entry(&mut g, One, "Raise the Alarm", Target::None);
    cast_for_entry(&mut g, Two, "Raise the Alarm", Target::None);
    let id = g
        .player(Two)
        .battlefield
        .iter()
        .find(|b| b.card.is_token)
        .unwrap()
        .id;
    cast_for_entry(
        &mut g,
        One,
        "Echoing Truth",
        Target::Creature {
            controller: Two,
            id,
        },
    );
    assert!(
        g.seats()
            .iter()
            .all(|&seat| g.player(seat).battlefield.iter().all(|b| !b.card.is_token))
    );
    trace_named_group(&g, "truth", "tokens-returned");

    let mut g = trigger_fixture(&["Grizzly Bears"], &["Grizzly Bears", "Grizzly Bears"]);
    for seat in [One, Two] {
        let mut token = card("Grizzly Bears");
        token.is_token = true;
        g.add_card_to_zone(seat, PlayerZone::Battlefield, token);
    }
    let target = reference(&g, Two, "Grizzly Bears");
    cast_for_entry(&mut g, One, "Legions to Ashes", target.target());
    assert_eq!(
        g.player(Two)
            .exile
            .iter()
            .filter(|c| c.name == "Grizzly Bears")
            .count(),
        1
    );
    assert_eq!(
        g.player(One)
            .battlefield
            .iter()
            .filter(|b| b.card.name == "Grizzly Bears")
            .count(),
        2
    );
    assert_eq!(
        g.player(Two)
            .battlefield
            .iter()
            .filter(|b| b.card.name == "Grizzly Bears")
            .count(),
        1
    );
    trace_named_group(&g, "ashes", "only-the-opponents-tokens");
}

#[test]
fn pulse_ai_compares_all_affected_permanents_before_it_casts() {
    let mut g = trigger_fixture(
        &["Grizzly Bears", "Grizzly Bears"],
        &["Grizzly Bears", "Silvercoat Lion"],
    );
    g.add_card_to_zone(One, PlayerZone::Hand, card("Maelstrom Pulse"));
    main_phase_with_limit(&mut g, AiPolicy::default(), 1).unwrap();
    assert_eq!(g.player(Two).graveyard.len(), 1);
    assert_eq!(g.player(Two).graveyard[0].name, "Silvercoat Lion");
}

fn trace_named_followup(g: &Game, scenario: &str, step: &str) {
    let names = |cards: &[Card]| {
        let mut names: Vec<_> = cards.iter().map(|c| c.name).collect();
        names.sort_unstable();
        names.join(",")
    };
    let p = g.player(One);
    let q = g.player(Two);
    println!(
        "TRACE named-groups|{scenario}|{step}|{}|{}|{}|{}|{}|{}",
        names(&p.hand),
        names(&q.hand),
        names(&p.graveyard),
        names(&q.graveyard),
        q.battlefield
            .iter()
            .filter(|b| b.card.is_token && b.card.has_type("Clue"))
            .count(),
        g.stack_size(),
    );
}

#[test]
fn echoing_pumps_change_current_copies_and_decay_uses_state_based_actions() {
    let mut g = trigger_fixture(&["Grizzly Bears", "Lightning Greaves"], &["Grizzly Bears"]);
    let own_bear = reference(&g, One, "Grizzly Bears");
    let target = reference(&g, Two, "Grizzly Bears");
    g.attach_permanent(reference(&g, One, "Lightning Greaves"), own_bear)
        .unwrap();
    g.add_card_to_zone(One, PlayerZone::Hand, card("Echoing Courage"));
    g.cast_main(0, target.target()).unwrap();
    enter(&mut g, Two, "Grizzly Bears");
    g.resolve_stack().unwrap();
    let bears: Vec<_> = [One, Two]
        .into_iter()
        .flat_map(|seat| &g.player(seat).battlefield)
        .filter(|b| b.card.name == "Grizzly Bears")
        .map(|b| b.power_toughness().unwrap())
        .collect();
    assert_eq!(bears, [(4, 4); 3]);
    println!(
        "TRACE named-groups|courage|buffed|{}",
        bears
            .iter()
            .map(|(p, t)| format!("{p}/{t}"))
            .collect::<Vec<_>>()
            .join(",")
    );

    let mut g = trigger_fixture(
        &["Grizzly Bears", "Lightning Greaves", "Darksteel Plate"],
        &["Grizzly Bears", "Silvercoat Lion"],
    );
    let own_bear = reference(&g, One, "Grizzly Bears");
    let target = reference(&g, Two, "Grizzly Bears");
    g.attach_permanent(reference(&g, One, "Darksteel Plate"), own_bear)
        .unwrap();
    g.attach_permanent(reference(&g, One, "Lightning Greaves"), own_bear)
        .unwrap();
    cast_for_entry(&mut g, One, "Echoing Decay", target.target());
    trace_named_group(&g, "decay", "only-the-bears-die");
    trace_named_followup(&g, "decay", "graveyards");
    assert!(
        g.player(One)
            .graveyard
            .iter()
            .any(|c| c.name == "Grizzly Bears")
    );
    assert_eq!(g.player(Two).graveyard[0].name, "Grizzly Bears");
}

#[test]
fn winnow_draws_with_a_legal_target_even_if_its_name_is_unique() {
    for (other, step) in [(&[][..], "unique"), (&["Grizzly Bears"][..], "shared")] {
        let mut g = trigger_fixture(other, &["Grizzly Bears"]);
        let target = reference(&g, Two, "Grizzly Bears");
        cast_for_entry(&mut g, One, "Winnow", target.target());
        assert_eq!(g.player(One).hand[0].name, "Forest");
        assert_eq!(g.player(Two).graveyard.len(), other.len());
        trace_named_followup(&g, "winnow", step);
    }
    let mut g = trigger_fixture(&["Grizzly Bears"], &["Grizzly Bears"]);
    let target = reference(&g, Two, "Grizzly Bears");
    g.add_card_to_zone(One, PlayerZone::Hand, card("Winnow"));
    g.cast_main(0, target.target()).unwrap();
    g.move_from_battlefield(Two, target.id, Destination::Hand)
        .unwrap();
    g.resolve_stack().unwrap();
    assert!(g.player(One).hand.is_empty());
    trace_named_followup(&g, "winnow", "illegal-target");
}

#[test]
fn declaration_exiles_a_controllers_copies_and_investigates_for_nontokens_in_sequence() {
    let mut g = trigger_fixture(
        &["Grizzly Bears"],
        &[
            "Grizzly Bears",
            "Grizzly Bears",
            "Cloakwood Swarmkeeper",
            "Doubling Season",
        ],
    );
    let target = reference(&g, Two, "Grizzly Bears");
    let mut token = card("Grizzly Bears");
    token.is_token = true;
    g.add_card_to_zone(Two, PlayerZone::Battlefield, token);
    cast_for_entry(&mut g, One, "Declaration in Stone", target.target());
    assert_eq!(g.stack_size(), 2);
    assert_eq!(
        g.player(Two)
            .exile
            .iter()
            .map(|c| c.name)
            .collect::<Vec<_>>(),
        ["Grizzly Bears"; 2]
    );
    assert!(
        g.player(One)
            .battlefield
            .iter()
            .any(|b| b.card.name == "Grizzly Bears")
    );
    trace_named_followup(&g, "declaration", "two-investigations-with-doubling");
    trace_named_group(&g, "declaration", "exiled");
    g.resolve_stack().unwrap();
    let watcher = reference(&g, Two, "Cloakwood Swarmkeeper");
    assert_eq!(
        g.player(Two)
            .battlefield
            .iter()
            .find(|b| b.id == watcher.id)
            .unwrap()
            .plus_one_counters,
        4
    );
    g.activate_board_ability(forge_native::game::board_ability::Play {
        source: reference(&g, Two, "Clue Token"),
        ability: 0,
        targets: forge_native::game::board_ability::Targets::All,
    })
    .unwrap();
    assert_eq!(
        g.player(Two)
            .battlefield
            .iter()
            .filter(|b| b.card.has_type("Clue"))
            .count(),
        3
    );
    assert!(g.player(Two).hand.is_empty());
    g.resolve_stack().unwrap();
    assert_eq!(g.player(Two).hand[0].name, "Forest");
    trace_named_followup(&g, "declaration", "clue-paid-and-resolved");
}

#[test]
fn legions_end_exiles_by_current_name_in_the_affected_players_zones() {
    let mut g = trigger_fixture(
        &["Grizzly Bears"],
        &["Grizzly Bears", "Grizzly Bears", "Rumbling Baloth"],
    );
    for seat in [One, Two] {
        for zone in [PlayerZone::Hand, PlayerZone::Graveyard] {
            for name in ["Grizzly Bears", "Silvercoat Lion"] {
                g.add_card_to_zone(seat, zone, card(name));
            }
        }
    }
    g.add_card_to_zone(One, PlayerZone::Hand, card("Legion's End"));
    for invalid in [
        reference(&g, One, "Grizzly Bears"),
        reference(&g, Two, "Rumbling Baloth"),
    ] {
        assert!(g.cast_main(2, invalid.target()).is_err());
    }
    g.cast_main(2, reference(&g, Two, "Grizzly Bears").target())
        .unwrap();
    g.resolve_stack().unwrap();
    assert_eq!(
        g.player(Two)
            .exile
            .iter()
            .map(|c| c.name)
            .collect::<Vec<_>>(),
        ["Grizzly Bears"; 4]
    );
    assert_eq!(g.player(Two).hand[0].seen_in_hand_by, Some((One, g.turn)));
    trace_named_group(&g, "legions-end", "exiled");
    trace_named_followup(&g, "legions-end", "remaining-zones");
}

#[test]
fn investigation_runs_after_countering_or_attempted_destruction() {
    let mut g = trigger_fixture(&[], &["Jace Beleren", "Darksteel Myr"]);
    for (name, step) in [
        ("Jace Beleren", "walker-destroyed"),
        ("Darksteel Myr", "indestructible"),
    ] {
        let target = reference(&g, Two, name);
        cast_for_entry(&mut g, One, "Fateful Absence", target.target());
        trace_named_followup(&g, "absence", step);
    }
    assert_eq!(g.player(Two).graveyard[0].name, "Jace Beleren");
    assert_eq!(
        g.player(Two)
            .battlefield
            .iter()
            .filter(|b| b.card.has_type("Clue"))
            .count(),
        2
    );
    assert!(
        g.player(Two)
            .battlefield
            .iter()
            .any(|b| b.card.name == "Darksteel Myr")
    );

    let mut g = trigger_fixture(&["Cloakwood Swarmkeeper"], &[]);
    g.add_card_to_zone(One, PlayerZone::Hand, card("Confirm Suspicions"));
    g.add_card_to_zone(Two, PlayerZone::Hand, card("Raise the Alarm"));
    g.cast_with_priority(Two, CastFrom::Hand(0), Target::None, 0)
        .unwrap();
    let (_, spell) = g.stack_targets().next_back().unwrap();
    g.cast_with_priority(One, CastFrom::Hand(0), spell, 0)
        .unwrap();
    g.resolve_top().unwrap();
    assert_eq!(g.stack_size(), 3);
    assert_eq!(g.player(Two).graveyard[0].name, "Raise the Alarm");
    assert_eq!(
        g.player(One)
            .battlefield
            .iter()
            .filter(|b| b.card.has_type("Clue"))
            .count(),
        3
    );
    trace_named_group(&g, "suspicions", "three-investigations");
    trace_named_followup(&g, "suspicions", "countered-spell");
}

#[test]
fn check_slow_and_fast_lands_see_only_lands_already_in_play_before_a_batch() {
    for (board, tapped) in [
        (vec![], [true, true, false]),
        (vec!["Island"], [false, true, false]),
        (vec!["Island"; 2], [false, false, false]),
        (vec!["Island"; 3], [false, false, true]),
    ] {
        let lands = ["Drowned Catacomb", "Shipwreck Marsh", "Blackcleave Cliffs"];
        for mut yard in [
            vec!["Island", lands[0], lands[1], lands[2]],
            vec![lands[2], lands[1], lands[0], "Island"],
        ] {
            yard.push("Plains");
            let mut g = game(make_player(&board, &[], &yard), Player::default());
            return_all(&mut g);
            for (land, want_tapped) in lands.into_iter().zip(tapped) {
                let body = g
                    .player(One)
                    .battlefield
                    .iter()
                    .find(|b| b.card.name == land)
                    .unwrap();
                assert_eq!(
                    body.tapped, want_tapped,
                    "{land}, preexisting lands: {board:?}, graveyard: {yard:?}"
                );
            }
        }
    }
}

#[test]
fn mox_stays_on_the_stack_after_an_invalid_discard_choice_and_can_be_declined() {
    let mut g = game(
        make_player(&[], &["Mox Diamond", "Grizzly Bears", "Forest"], &[]),
        Player::default(),
    );
    g.cast_from(CastFrom::Hand(0), Target::None).unwrap();
    assert!(g.resolve_land_discard_entry(Some(0)).is_err());
    assert_eq!(g.stack_size(), 1);
    assert_eq!(g.player(One).hand.len(), 2);
    g.resolve_land_discard_entry(None).unwrap();
    assert_eq!(g.player(One).graveyard[0].name, "Mox Diamond");
    assert!(g.player(One).battlefield.is_empty());
}
#[test]
fn choosing_one_mox_discard_does_not_reuse_it_for_another_and_keeps_failed_yard_visit() {
    let mut g = game(
        make_player(&[], &["Mox Diamond", "Plains", "Island"], &["Mox Diamond"]),
        Player::default(),
    );
    g.cast_from(CastFrom::Hand(0), Target::None).unwrap();
    g.resolve_land_discard_entry(Some(0)).unwrap();
    assert_eq!(g.player(One).hand[0].name, "Island");
    let mut second = game(
        make_player(
            &[],
            &["Forest"],
            &["Mox Diamond", "Mox Diamond", "Kodama of the East Tree"],
        ),
        Player::default(),
    );
    let id = second.player(One).graveyard[1].graveyard_id;
    return_all(&mut second);
    assert_eq!(second.stack_size(), 1);
    assert_eq!(
        second
            .player(One)
            .battlefield
            .iter()
            .filter(|b| b.card.name == "Mox Diamond")
            .count(),
        1
    );
    assert_eq!(
        second
            .player(One)
            .graveyard
            .iter()
            .find(|c| c.name == "Mox Diamond")
            .unwrap()
            .graveyard_id,
        id
    );
}
#[test]
fn the_heuristic_plays_mox_before_its_only_land_and_holds_it_without_fodder() {
    let mut g = game(
        make_player(&[], &["Mox Diamond", "Forest"], &[]),
        Player::default(),
    );
    main_phase_with_limit(&mut g, AiPolicy::default(), 1).unwrap();
    assert_eq!(g.player(One).battlefield[0].card.name, "Mox Diamond");
    assert_eq!(g.player(One).graveyard[0].name, "Forest");
    g.activate_mana(One, g.player(One).battlefield[0].id, Color::Blue, None)
        .unwrap();
    let mut g = game(make_player(&[], &["Mox Diamond"], &[]), Player::default());
    main_phase_with_limit(&mut g, AiPolicy::default(), 2).unwrap();
    assert!(g.player(One).battlefield.is_empty());
    assert_eq!(g.player(One).hand[0].name, "Mox Diamond");
}

#[test]
fn kodama_checks_mana_value_and_can_decline_after_the_trigger_source_leaves() {
    let mut g = game(
        make_player(
            &["Kodama of the East Tree"],
            &[
                "Colossal Dreadmaw",
                "Lightning Bolt",
                "Runeclaw Bear",
                "Forest",
            ],
            &["Grizzly Bears"],
        ),
        Player::default(),
    );
    let root = g.player(One).battlefield[0].id;
    return_all(&mut g);
    g.move_from_battlefield(One, root, Destination::Hand)
        .unwrap();
    assert!(g.resolve_hand_permanent_up_to_value(Some(0)).is_err());
    assert!(g.resolve_hand_permanent_up_to_value(Some(1)).is_err());
    assert_eq!(g.stack_size(), 1);
    let mut declining = g.clone();
    declining.resolve_hand_permanent_up_to_value(None).unwrap();
    assert_eq!(declining.player(One).battlefield.len(), 1);
    g.resolve_hand_permanent_up_to_value(Some(2)).unwrap();
    assert_eq!(g.player(One).battlefield[1].card.name, "Runeclaw Bear");
    assert_eq!(g.stack_size(), 0);
}
#[test]
fn kodamas_suppress_only_the_entry_their_own_ability_caused() {
    let p = make_player(
        &[
            "Mirror Gallery",
            "Kodama of the East Tree",
            "Kodama of the East Tree",
        ],
        &["Runeclaw Bear", "Forest"],
        &["Grizzly Bears"],
    );
    let mut g = game(p, Player::default());
    return_all(&mut g);
    assert_eq!(g.stack_size(), 2);
    let first = g.top_entry_trigger_source().unwrap();
    g.resolve_hand_permanent_up_to_value(Some(0)).unwrap();
    assert_eq!(g.stack_size(), 2);
    assert_ne!(g.top_entry_trigger_source().unwrap(), first);
    g.resolve_hand_permanent_up_to_value(Some(0)).unwrap();
    assert_eq!(g.stack_size(), 2);
    assert_eq!(g.top_entry_trigger_source().unwrap(), first);
    g.resolve_stack().unwrap();
}
#[test]
fn a_forest_entry_checks_other_forests_again_and_only_pumps_a_legal_target() {
    let mut p = make_player(
        &["Roiling Canopy", "Grizzly Bears", "Runeclaw Bear"],
        &[],
        &["Wastes", "Yavimaya, Cradle of Growth"],
    );
    for _ in 0..3 {
        p.put_in_play(card("Forest"));
    }
    let mut g = game(p, Player::default());
    return_all(&mut g);
    let rune = g
        .player(One)
        .battlefield
        .iter()
        .find(|b| b.card.name == "Runeclaw Bear")
        .unwrap()
        .id;
    let wastes = g
        .player(One)
        .battlefield
        .iter()
        .find(|b| b.card.name == "Wastes")
        .unwrap()
        .id;
    assert!(g.choose_forest_pump_target(wastes).is_err());
    g.choose_forest_pump_target(rune).unwrap();
    g.move_from_battlefield(One, wastes, Destination::Hand)
        .unwrap();
    g.resolve_top().unwrap();
    g.choose_forest_pump_target(rune).unwrap();
    g.resolve_top().unwrap();
    assert_eq!(
        g.player(One)
            .battlefield
            .iter()
            .find(|b| b.id == rune)
            .unwrap()
            .power_toughness(),
        Some((5, 5))
    );
    g.phase = Phase::End;
    g.advance().unwrap();
    assert_eq!(
        g.player(One)
            .battlefield
            .iter()
            .find(|b| b.id == rune)
            .unwrap()
            .power_toughness(),
        Some((2, 2))
    );
}

#[test]
fn added_land_types_grant_both_players_mana_and_end_when_moon_suppresses_the_source() {
    let p = make_player(
        &["Yavimaya, Cradle of Growth", "Urborg, Tomb of Yawgmoth"],
        &[],
        &[],
    );
    let q = make_player(&["Wastes"], &[], &[]);
    let mut g = game(p, q);
    let id = g.player(Two).battlefield[0].id;
    for color in [Color::Green, Color::Black, Color::Colorless] {
        g.clone().activate_mana(Two, id, color, None).unwrap();
    }
    g.add_card_to_zone(One, PlayerZone::Battlefield, card("Blood Moon"));
    let moon = g.player(One).battlefield.last().unwrap().id;
    assert!(!g.player(Two).battlefield[0].card.has_type("Forest"));
    assert!(!g.player(Two).battlefield[0].card.has_type("Swamp"));
    assert!(g.activate_mana(Two, id, Color::Green, None).is_err());
    g.move_from_battlefield(One, moon, Destination::Graveyard)
        .unwrap();
    g.activate_mana(Two, id, Color::Green, None).unwrap();
}

#[test]
fn rampant_growth_resolves_a_chosen_basic_tapped_triggers_landfall_and_can_fail_to_find() {
    let mut p = make_player(
        &[
            "Roiling Canopy",
            "Forest",
            "Forest",
            "Forest",
            "Forest",
            "Forest",
            "Grizzly Bears",
        ],
        &["Rampant Growth"],
        &[],
    );
    p.library = ["Island", "Wastes", "Yavimaya, Cradle of Growth", "Forest"]
        .map(card)
        .to_vec();
    let mut g = game(p, Player::default());
    g.cast_main(0, Target::None).unwrap();
    assert!(g.resolve_basic_land_search(Some(1)).is_err());
    assert_eq!(g.stack_size(), 1);
    let mut decline = g.clone();
    decline.resolve_basic_land_search(None).unwrap();
    assert_eq!(decline.player(One).library.len(), 4);
    assert_eq!(decline.stack_size(), 0);
    g.resolve_basic_land_search(Some(0)).unwrap();
    let forest = g.player(One).battlefield.last().unwrap();
    assert!(forest.tapped && forest.card.name == "Forest");
    assert_eq!(g.player(One).library.len(), 3);
    assert_eq!(g.stack_size(), 1);
    g.resolve_stack().unwrap();
    assert_eq!(
        g.player(One)
            .battlefield
            .iter()
            .find(|b| b.card.name == "Grizzly Bears")
            .unwrap()
            .power_toughness(),
        Some((5, 5))
    );
}

#[test]
fn shock_land_choices_pay_once_or_enter_tapped_and_keep_both_mana_abilities() {
    use forge_native::game::cast_restriction::EntryChoice::PayLife;
    let g = game(make_player(&[], &["Breeding Pool"], &[]), Player::default());
    for pay in [false, true] {
        let mut trial = g.clone();
        trial
            .with_entry_choices(&[(One, PayLife(pay))], |g| g.play_land(0))
            .unwrap();
        let land = &trial.player(One).battlefield[0];
        assert_eq!(land.tapped, !pay);
        assert_eq!(trial.player(One).life, if pay { 18 } else { 20 });
        for color in [Color::Blue, Color::Green] {
            assert_eq!(
                trial
                    .clone()
                    .activate_mana(One, land.id, color, None)
                    .is_ok(),
                pay
            );
        }
    }
}

#[test]
fn simultaneous_shock_lands_spend_available_life_in_order_and_reject_an_impossible_choice() {
    use forge_native::game::{Outcome, cast_restriction::EntryChoice::PayLife};
    let mut p = make_player(&[], &[], &["Breeding Pool", "Stomping Ground"]);
    p.life = 3;
    let mut g = game(p, Player::default());
    assert!(
        g.with_entry_choices(&[(One, PayLife(true)), (One, PayLife(true))], |g| {
            return_all(g);
            Ok(())
        })
        .is_err()
    );
    assert!(g.player(One).battlefield.is_empty());
    assert_eq!(g.player(One).life, 3);
    g.with_entry_choices(&[(One, PayLife(true)), (One, PayLife(false))], |g| {
        return_all(g);
        Ok(())
    })
    .unwrap();
    assert_eq!(g.player(One).life, 1);
    assert!(!g.player(One).battlefield[0].tapped);
    assert!(g.player(One).battlefield[1].tapped);
    let mut p = make_player(&[], &["Breeding Pool"], &[]);
    p.life = 2;
    let mut g = game(p, Player::default());
    g.with_entry_choices(&[(One, PayLife(true))], |g| g.play_land(0))
        .unwrap();
    assert_eq!(g.outcome, Outcome::Win(Two));
}

#[test]
fn moon_suppresses_a_shock_land_choice_and_kismet_still_taps_a_paid_land() {
    use forge_native::game::cast_restriction::EntryChoice::PayLife;
    let mut moon = game(
        make_player(&[], &["Breeding Pool"], &[]),
        make_player(&["Blood Moon"], &[], &[]),
    );
    assert!(
        moon.with_entry_choices(&[(One, PayLife(true))], |g| g.play_land(0))
            .is_err()
    );
    moon.play_land(0).unwrap();
    assert!(!moon.player(One).battlefield[0].tapped);
    assert_eq!(moon.player(One).life, 20);
    let mut kismet = game(
        make_player(&[], &["Breeding Pool"], &[]),
        make_player(&["Kismet"], &[], &[]),
    );
    kismet
        .with_entry_choices(&[(One, PayLife(true))], |g| g.play_land(0))
        .unwrap();
    assert!(kismet.player(One).battlefield[0].tapped);
    assert_eq!(kismet.player(One).life, 18);
}

#[test]
fn stinger_targets_another_controlled_creature_and_the_grant_expires_at_cleanup() {
    use forge_native::game::{Target, depths::PermanentRef};
    let mut g = game(
        make_player(&["Grizzly Bears"], &["Blooming Stinger"], &[]),
        make_player(&["Hill Giant"], &[], &[]),
    );
    let bear = PermanentRef {
        controller: One,
        id: g.player(One).battlefield[0].id,
    };
    let opponent = PermanentRef {
        controller: forge_native::game::Seat::Two,
        id: g.player(forge_native::game::Seat::Two).battlefield[0].id,
    };
    g.cast_without_paying(One, 0, Target::None).unwrap();
    g.resolve_top().unwrap();
    let source = PermanentRef {
        controller: One,
        id: g.player(One).battlefield[1].id,
    };
    assert!(g.choose_entry_pump_target(source).is_err());
    assert!(g.choose_entry_pump_target(opponent).is_err());
    g.choose_entry_pump_target(bear).unwrap();
    g.destroy_permanent(source, false).unwrap();
    g.resolve_top().unwrap();
    assert!(g.player(One).battlefield[0].has_deathtouch());
    while g.active == One {
        g.advance().unwrap();
    }
    assert!(!g.player(One).battlefield[0].has_deathtouch());
    assert_eq!(g.player(One).battlefield[0].power_toughness(), Some((2, 2)));

    let mut empty = game(
        make_player(&[], &["Blooming Stinger"], &[]),
        make_player(&["Hill Giant"], &[], &[]),
    );
    empty.cast_without_paying(One, 0, Target::None).unwrap();
    empty.resolve_top().unwrap();
    assert_eq!(empty.stack_size(), 0);
    assert!(empty.player(One).battlefield[0].has_deathtouch());
}

#[test]
fn optional_entry_reveal_uses_physical_card_identity_and_can_be_declined() {
    use forge_native::game::cast_restriction::EntryChoice::Reveal;
    let base = game(
        make_player(&[], &["Swamp", "Choked Estuary", "Swamp", "Forest"], &[]),
        make_player(&[], &["Swamp"], &[]),
    );
    let second = base.player(One).hand[2].game_id;
    for choice in [second, None] {
        let mut g = base.clone();
        g.with_entry_choices(&[(One, Reveal(choice))], |g| g.play_land(1))
            .unwrap();
        let p = g.player(One);
        assert_eq!(p.battlefield[0].tapped, choice.is_none());
        let shown: Vec<_> = p
            .hand
            .iter()
            .filter(|c| c.seen_in_hand_by == Some((Two, g.turn)))
            .map(|c| c.game_id)
            .collect();
        assert_eq!(shown, choice.into_iter().map(Some).collect::<Vec<_>>());
        assert_eq!(p.hand.len(), 3);
        assert_eq!(p.remaining_land_plays(), 0);
        assert_eq!(g.stack_size(), 0);
    }
    for bad in [
        base.player(One).hand[3].game_id,
        base.player(Two).hand[0].game_id,
        base.player(One).library[0].game_id,
        base.player(One).hand[1].game_id,
    ] {
        let mut g = base.clone();
        assert!(
            g.with_entry_choices(&[(One, Reveal(bad))], |g| g.play_land(1))
                .is_err()
        );
        assert_eq!(g.player(One).hand.len(), 4);
        assert!(g.player(One).battlefield.is_empty());
        assert_eq!(g.player(One).remaining_land_plays(), 1);
        assert!(
            g.player(One)
                .hand
                .iter()
                .all(|c| c.seen_in_hand_by.is_none())
        );
    }
}

#[test]
fn graveyard_land_with_a_reveal_cost_checks_its_controllers_hand_on_every_entry() {
    use forge_native::game::cast_restriction::EntryChoice::Reveal;
    let mut g = game(
        make_player(
            &["Crucible of Worlds"],
            &["Hill Giant"],
            &["Ancient Amphitheater"],
        ),
        Player::default(),
    );
    let id = g.player(One).graveyard[0].graveyard_id.unwrap();
    let before = g
        .simulate_play(true, |g| g.play_graveyard_land(id))
        .unwrap();
    assert!(g.player(One).hand[0].seen_in_hand_by.is_none());
    assert_eq!(
        before.player(One).hand[0].seen_in_hand_by,
        Some((Two, g.turn))
    );
    g.with_entry_choices(&[(One, Reveal(None))], |g| g.play_graveyard_land(id))
        .unwrap();
    let land = g.player(One).battlefield.last().unwrap();
    assert!(land.tapped);
    let id = land.id;
    g.move_from_battlefield(One, id, Destination::Hand).unwrap();
    let shown = g.player(One).hand[0].game_id;
    g.with_entry_choices(&[(One, Reveal(shown))], |g| {
        g.put_from_hand_onto_battlefield(One, 1)
    })
    .unwrap();
    assert!(!g.player(One).battlefield.last().unwrap().tapped);
    assert_eq!(g.player(One).hand[0].seen_in_hand_by, Some((Two, g.turn)));
}

#[test]
fn pathway_land_play_and_put_effect_use_the_chosen_and_front_faces_respectively() {
    use forge_native::game::{CardFace, LandOrigin};
    let mut g = game(
        make_player(&[], &["Barkchannel Pathway", "Forest"], &[]),
        Player::default(),
    );
    let id = g.player(One).hand[0].game_id.unwrap();
    let budget = g.player(One).remaining_land_plays();
    assert!(
        g.play_land_face(LandOrigin::Hand(1), CardFace::Back)
            .is_err()
    );
    assert_eq!(g.player(One).remaining_land_plays(), budget);
    g.phase = Phase::End;
    assert!(
        g.play_land_face(LandOrigin::Hand(0), CardFace::Back)
            .is_err()
    );
    g.phase = Phase::Main1;
    g.set_undo_enabled(true);
    let mark = g.mark_for_rollback().unwrap();
    g.play_land_face(LandOrigin::Hand(0), CardFace::Back)
        .unwrap();
    let body = &g.player(One).battlefield[0];
    assert_eq!(body.card.game_id, Some(id));
    let permanent = body.id;
    assert!(g.activate_mana(One, permanent, Color::Green, None).is_err());
    assert!(!g.player(One).battlefield[0].tapped);
    g.activate_mana(One, permanent, Color::Blue, None).unwrap();
    assert!(g.play_land(0).is_err());
    assert!(mark.restore(&mut g));
    assert_eq!(g.player(One).hand[0].game_id, Some(id));
    assert_eq!(g.player(One).hand[0].displayed_face(), CardFace::Front);
    assert_eq!(g.player(One).remaining_land_plays(), budget);
    g.put_from_hand_onto_battlefield(One, 0).unwrap();
    assert_eq!(
        g.player(One).battlefield[0].card.name,
        "Barkchannel Pathway"
    );
    assert_eq!(g.player(One).remaining_land_plays(), budget);
}

#[test]
fn a_graveyard_land_play_tracks_its_permission_and_zone_visit() {
    use forge_native::{
        duel::simulation_candidates,
        game::{CardFace, LandOrigin},
    };
    let mut g = game(
        make_player(
            &["Crucible of Worlds", "Ramunap Excavator"],
            &[],
            &["Barkchannel Pathway"],
        ),
        make_player(&[], &[], &[]),
    );
    let id = g.player(One).graveyard[0].game_id.unwrap();
    let crucible = &g.player(One).battlefield[0];
    let grant = crucible.card.game_id;
    let host = crucible.id;
    let choices = simulation_candidates(&g, One)
        .into_iter()
        .filter(|a| a.card == id)
        .filter_map(|a| a.action.land_play())
        .filter(|(_, f)| *f == CardFace::Back)
        .collect::<Vec<_>>();
    assert_eq!(choices.len(), 6);
    let own = choices
        .iter()
        .copied()
        .find(|(o, _)| matches!(o, LandOrigin::Graveyard { grant: who, .. } if *who == grant))
        .unwrap();
    let other = choices
        .iter()
        .copied()
        .find(|(o, _)| matches!(o, LandOrigin::Graveyard { grant: who, .. } if *who != grant))
        .unwrap();
    g.move_from_battlefield(One, host, Destination::Hand)
        .unwrap();
    assert!(g.play_land_face(own.0, own.1).is_err());
    assert_eq!(g.player(One).remaining_land_plays(), 1);
    g.play_land_face(other.0, other.1).unwrap();
    let permanent = g.player(One).battlefield.last().unwrap().id;
    g.move_from_battlefield(One, permanent, Destination::Graveyard)
        .unwrap();
    while g.active == One {
        g.advance().unwrap();
    }
    while g.active != One || g.phase != Phase::Main1 {
        g.advance().unwrap();
    }
    assert!(g.play_land_face(other.0, other.1).is_err());
    let returned = g
        .player(One)
        .graveyard
        .iter()
        .find(|c| c.game_id == Some(id))
        .unwrap();
    assert_eq!(returned.name, "Barkchannel Pathway");
    g.play_graveyard_land(returned.graveyard_id.unwrap())
        .unwrap();
    assert_eq!(
        g.player(One).battlefield.last().unwrap().card.name,
        "Barkchannel Pathway"
    );
}

#[test]
fn a_spell_land_pays_the_cost_on_its_chosen_face_and_returns_as_its_spell() {
    use forge_native::game::{CardFace, LandOrigin, cast_restriction::EntryChoice::PayLife};
    let base = game(
        make_player(&[], &["Fell the Profane"], &[]),
        Player::default(),
    );
    let card_id = base.player(One).hand[0].game_id;
    for pay in [false, true] {
        let mut g = base.clone();
        let card = &g.player(One).hand[0];
        assert!(!card.is_land());
        assert_eq!(card.printed_mana_value(), 4);
        assert!(
            g.play_land_face(LandOrigin::Hand(0), CardFace::Front)
                .is_err()
        );
        assert_eq!(g.player(One).remaining_land_plays(), 1);
        g.with_entry_choices(&[(One, PayLife(pay))], |g| g.play_land(0))
            .unwrap();
        let land = &g.player(One).battlefield[0];
        assert_eq!(land.card.name, "Fell Mire");
        assert_eq!(land.card.printed_mana_value(), 0);
        assert_eq!(land.card.game_id, card_id);
        assert!(!land.can_transform());
        assert_eq!(land.tapped, !pay);
        assert_eq!(g.player(One).life, if pay { 17 } else { 20 });
        g.move_from_battlefield(One, land.id, Destination::Hand)
            .unwrap();
        let returned = &g.player(One).hand[0];
        assert_eq!(returned.name, "Fell the Profane");
        assert_eq!(returned.game_id, card_id);
        assert_eq!(returned.printed_mana_value(), 4);
        assert_eq!(g.player(One).remaining_land_plays(), 0);
    }
    let mut player = make_player(&[], &["Fell the Profane"], &[]);
    player.life = 2;
    let mut low = game(player, Player::default());
    let low_id = low.player(One).hand[0].game_id;
    assert!(
        low.with_entry_choices(&[(One, PayLife(true))], |g| g.play_land(0))
            .is_err()
    );
    assert_eq!(low.player(One).hand[0].game_id, low_id);
    assert_eq!(low.player(One).remaining_land_plays(), 1);
    low.play_land(0).unwrap();
    assert!(low.player(One).battlefield[0].tapped);
    assert_eq!(low.player(One).life, 2);
}

#[test]
fn a_library_search_for_a_land_uses_only_the_front_face() {
    let mut p = make_player(&["Forest", "Swamp"], &["Crop Rotation"], &[]);
    p.library = vec![card("Barkchannel Pathway"), card("Kazandu Mammoth")];
    let mut g = game(p, Player::default());
    let swamp = g.player(One).battlefield[1].id;
    g.cast_sacrificing_land(One, 0, swamp).unwrap();
    assert!(g.resolve_land_tutor(Some(0)).is_err());
    assert_eq!(g.stack_size(), 1);
    assert_eq!(g.player(One).library.len(), 2);
    g.resolve_land_tutor(Some(1)).unwrap();
    let land = g.player(One).battlefield.last().unwrap();
    assert_eq!(land.card.name, "Barkchannel Pathway");
    assert_eq!(g.player(One).library[0].name, "Kazandu Mammoth");
    assert_eq!(g.player(One).remaining_land_plays(), 1);
}

#[test]
fn a_mandatory_fight_requires_two_legal_targets_and_an_optional_fight_can_pump_alone() {
    let p = make_player(
        &["Forest", "Forest", "Forest", "Grizzly Bears"],
        &["Khalni Ambush", "Bridgeworks Battle"],
        &[],
    );
    let mut g = game(p, Player::default());
    let own = Target::Creature {
        controller: One,
        id: g.player(One).battlefield[3].id,
    };
    assert!(
        g.cast_target_clauses(One, CastFrom::Hand(0), &[&[own], &[]])
            .is_err()
    );
    assert!(
        g.cast_target_clauses(One, CastFrom::Hand(1), &[&[own], &[own]])
            .is_err()
    );
    assert!(g.player(One).battlefield.iter().all(|p| !p.tapped));
    assert_eq!(g.player(One).hand.len(), 2);
    g.cast_target_clauses(One, CastFrom::Hand(1), &[&[own], &[]])
        .unwrap();
    g.resolve_stack().unwrap();
    assert_eq!(g.player(One).battlefield[3].power_toughness(), Some((4, 4)));
    while g.active == One {
        g.advance().unwrap();
    }
    assert_eq!(g.player(One).battlefield[3].power_toughness(), Some((2, 2)));
}

#[test]
fn one_card_in_hand_offers_both_a_spell_and_a_land_during_its_controllers_main_phase() {
    use forge_native::{
        duel::{PriorityPlay, simulation_candidates},
        game::{CardFace, LandOrigin},
    };
    let mut g = game(
        make_player(&["Plains", "Plains"], &["Skyclave Cleric"], &[]),
        Player::default(),
    );
    let card = g.player(One).hand[0].game_id.unwrap();
    let choices: Vec<_> = simulation_candidates(&g, One)
        .into_iter()
        .filter(|a| a.card == card)
        .collect();
    assert_eq!(choices.len(), 2);
    assert!(matches!(
        choices[0].action,
        PriorityPlay::Cast(CastFrom::Hand(0), Target::None)
    ));
    assert_eq!(
        choices[1].action.land_play(),
        Some((LandOrigin::Hand(0), CardFace::Back))
    );
    assert!(choices[1].simulate(&g, Two).is_err());
    g.cast_main(0, Target::None).unwrap();
    assert!(
        g.play_land_face(LandOrigin::Hand(0), CardFace::Back)
            .is_err()
    );
    assert_eq!(g.player(One).remaining_land_plays(), 1);
    g.resolve_stack().unwrap();
    let body = g.player(One).battlefield.last().unwrap();
    assert_eq!(body.card.game_id, Some(card));
    assert_eq!(body.card.name, "Skyclave Cleric");
    assert_eq!(g.player(One).life, 22);
}
