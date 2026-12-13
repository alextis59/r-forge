use forge_native::{
    ai_timeout::Sessions,
    catalog::Catalog,
    duel::{AiPolicy, parse_card, play_ai_phase},
    game::{
        Card, CastFrom, Destination, Game, Phase, Player,
        Seat::{One, Two},
        Target,
    },
};
use std::sync::OnceLock;

fn card(name: &str) -> Card<'static> {
    static DB: OnceLock<Catalog> = OnceLock::new();
    parse_card(
        DB.get_or_init(|| Catalog::installed().unwrap())
            .get(name)
            .unwrap(),
    )
    .unwrap()
}
fn player(board: &[&str], hand: &[&str]) -> Player<'static> {
    let mut p = Player::default();
    for name in board {
        p.put_in_play(card(name));
    }
    p.hand = hand.iter().map(|n| card(n)).collect();
    p.library = vec![card("Forest"); 12];
    p
}
fn step(g: &mut Game) {
    play_ai_phase(g, &Sessions::default(), &[AiPolicy::default(); 2], 42).unwrap();
}
#[test]
fn vial_uses_last_counters_when_removed_and_does_not_cast_the_creature() {
    let mut p = player(
        &[
            "Aether Vial",
            "Karn's Bastion",
            "Wastes",
            "Wastes",
            "Wastes",
            "Wastes",
        ],
        &["Hill Giant", "Grizzly Bears"],
    );
    p.battlefield[0].charge_counters = 1;
    let id = p.battlefield[0].id;
    let mut g = Game::with_starting_player([p, player(&["Mountain"], &["Lightning Bolt"])], Two);
    g.phase = Phase::Main1;
    g.cast_with_priority(Two, CastFrom::Hand(0), Target::Player(One), 0)
        .unwrap();
    g.activate_hand_entry(One, id).unwrap();
    g.activate_proliferate(One, g.player(One).battlefield[1].id)
        .unwrap();
    g.resolve_proliferate_selection(&[forge_native::game::CounterRecipient::Permanent {
        controller: One,
        id,
    }])
    .unwrap();
    g.move_from_battlefield(One, id, Destination::Hand).unwrap();
    let stack = g.stack_size();
    assert!(g.resolve_hand_entry(Some(0)).is_err());
    assert_eq!(g.stack_size(), stack);
    g.resolve_hand_entry(Some(1)).unwrap();
    let bears = g.player(One).battlefield.last().unwrap();
    assert_eq!(bears.card.name, "Grizzly Bears");
    assert!(bears.summoning_sick);
    assert_eq!(g.storm_count(), 1);
    g.resolve_stack().unwrap();
    assert_eq!(g.player(One).life, 17);
}
#[test]
fn upkeep_charge_can_be_declined_replaced_or_countered() {
    let p = player(
        &[
            "Aether Vial",
            "Doubling Season",
            "Aether Vial",
            "Aether Vial",
        ],
        &[],
    );
    let mut g = Game::new([p, player(&["Island"], &["Stifle"])]);
    assert_eq!(g.stack_size(), 3);
    g.resolve_upkeep_charge(false).unwrap();
    let trigger = g.abilities_on_stack().last().unwrap();
    g.cast_with_priority(Two, CastFrom::Hand(0), Target::Ability(trigger.id), 0)
        .unwrap();
    g.resolve_top().unwrap();
    g.resolve_upkeep_charge(true).unwrap();
    assert_eq!(
        g.player(One)
            .battlefield
            .iter()
            .map(|b| b.charge_counters)
            .collect::<Vec<_>>(),
        [2, 0, 0, 0]
    );
}
#[test]
fn sneak_attack_tracks_one_object_and_waits_until_the_next_end_step() {
    let mut g = Game::new([
        player(&["Sneak Attack", "Mountain"], &["Grizzly Bears"]),
        player(&[], &[]),
    ]);
    g.phase = Phase::End;
    let source = g.player(One).battlefield[0].id;
    g.activate_hand_entry(One, source).unwrap();
    g.resolve_hand_entry(Some(0)).unwrap();
    assert!(g.player(One).battlefield.last().unwrap().has_haste());
    g.advance().unwrap();
    while g.phase != Phase::End {
        g.advance().unwrap();
    }
    assert_eq!(g.stack_size(), 1);
    let bear = g.player(One).battlefield.last().unwrap().id;
    g.move_from_battlefield(One, bear, Destination::Hand)
        .unwrap();
    g.put_from_hand_onto_battlefield(One, 0).unwrap();
    g.resolve_stack().unwrap();
    let new_bear = g.player(One).battlefield.last().unwrap();
    assert_ne!(new_bear.id, bear);
    assert!(!new_bear.has_haste());
}
#[test]
fn piper_pays_and_the_creature_it_puts_in_blocks_before_combat_damage() {
    let mut q = player(&["Elvish Piper", "Forest"], &["Hill Giant"]);
    q.life = 2;
    let mut g = Game::new([player(&["Grizzly Bears"], &[]), q]);
    g.phase = Phase::Combat;
    step(&mut g);
    assert_eq!(g.player(Two).life, 2);
    assert_eq!(g.player(One).graveyard[0].name, "Grizzly Bears");
    assert!(g.player(Two).battlefield[0].tapped);
    assert!(g.player(Two).battlefield[1].tapped);
    assert_eq!(g.player(Two).battlefield[2].marked_damage(), 2);
}
#[test]
fn flash_creature_held_in_main_can_be_cast_and_block_on_the_opponents_turn() {
    let mut q = player(&["Forest", "Forest"], &["Ambush Viper"]);
    q.life = 3;
    let mut g = Game::new([player(&["Hill Giant"], &[]), q]);
    g.phase = Phase::Combat;
    step(&mut g);
    assert_eq!(g.player(Two).life, 3);
    assert_eq!(g.player(Two).graveyard[0].name, "Ambush Viper");
    assert_eq!(g.player(One).graveyard[0].name, "Hill Giant");
}
#[test]
fn meek_attack_limits_stats_and_sacrifices_at_the_beginning_of_the_end_step() {
    let mut g = Game::new([
        player(
            &["Meek Attack", "Mountain", "Forest"],
            &["Hill Giant", "Grizzly Bears"],
        ),
        player(&[], &[]),
    ]);
    g.phase = Phase::Main2;
    let id = g.player(One).battlefield[0].id;
    g.activate_hand_entry(One, id).unwrap();
    assert!(g.resolve_hand_entry(Some(0)).is_err());
    g.resolve_hand_entry(Some(1)).unwrap();
    g.advance().unwrap();
    assert_eq!(g.stack_size(), 1);
    g.resolve_top().unwrap();
    assert_eq!(g.player(One).graveyard[0].name, "Grizzly Bears");
}
#[test]
fn domain_discounts_only_generic_and_binding_returns_a_new_object_with_entry_triggers() {
    let mut g = Game::new([
        player(
            &["Island", "Swamp", "Mountain", "Forest", "Plains"],
            &["Leyline Binding"],
        ),
        player(&["Lone Missionary", "Sol Ring"], &[]),
    ]);
    let target = g.player(Two).battlefield[0].id;
    g.cast_main(0, Target::None).unwrap();
    assert_eq!(
        g.player(One)
            .battlefield
            .iter()
            .filter(|b| b.tapped)
            .count(),
        1
    );
    assert_eq!(
        g.player(One)
            .battlefield
            .iter()
            .find(|b| b.tapped)
            .unwrap()
            .card
            .name,
        "Plains"
    );
    g.resolve_top().unwrap();
    g.choose_entry_exile_target(target).unwrap();
    g.resolve_top().unwrap();
    assert_eq!(g.player(Two).exile[0].name, "Lone Missionary");
    let binding = g.player(One).battlefield.last().unwrap().id;
    g.move_from_battlefield(One, binding, Destination::Exile)
        .unwrap();
    g.resolve_stack().unwrap();
    assert_eq!(g.player(Two).life, 24);
    assert_ne!(target, g.player(Two).battlefield.last().unwrap().id);
}
#[test]
fn binding_leaving_in_response_and_absent_targets_do_not_exile_anything() {
    for board in [vec!["Forest"], vec!["Hill Giant"]] {
        let mut g = Game::new([player(&[], &["Leyline Binding"]), player(&board, &[])]);
        g.cast_without_paying(One, 0, Target::None).unwrap();
        g.resolve_top().unwrap();
        assert_eq!(g.stack_size(), usize::from(board[0] == "Hill Giant"));
        let id = g.player(One).battlefield[0].id;
        g.move_from_battlefield(One, id, Destination::Hand).unwrap();
        g.resolve_stack().unwrap();
        assert!(g.player(Two).exile.is_empty());
        assert_eq!(g.player(Two).battlefield[0].card.name, board[0]);
    }
}

#[test]
fn using_vial_in_response_chooses_the_creature_that_counters_the_spell() {
    let mut p = player(&["Aether Vial"], &["Hill Giant", "Frilled Mystic"]);
    p.battlefield[0].charge_counters = 4;
    let mut g = Game::with_starting_player([p, player(&["Mountain"], &["Lightning Bolt"])], Two);
    g.phase = Phase::Main1;
    g.cast_main(0, Target::Player(One)).unwrap();
    g.resolve_with_responses().unwrap();
    assert_eq!(g.player(One).life, 20);
    assert_eq!(g.player(One).hand[0].name, "Hill Giant");
    assert_eq!(
        g.player(One).battlefield.last().unwrap().card.name,
        "Frilled Mystic"
    );
    assert_eq!(g.storm_count(), 1);
    assert_eq!(g.player(Two).graveyard[0].name, "Lightning Bolt");
}
#[test]
fn optional_and_mandatory_entry_counters_can_target_a_spell_the_controller_owns() {
    for (name, optional) in [("Frilled Mystic", true), ("Mystic Snake", false)] {
        let mut g = Game::new([
            player(&["Mountain"], &["Lightning Bolt", name]),
            player(&[], &[]),
        ]);
        g.phase = Phase::Main1;
        g.cast_main(0, Target::Player(Two)).unwrap();
        g.put_from_hand_onto_battlefield(One, 0).unwrap();
        assert_eq!(g.stack_size(), 2);
        if optional {
            g.resolve_entry_counter(false).unwrap();
        } else {
            assert!(g.resolve_entry_counter(false).is_err());
            g.resolve_entry_counter(true).unwrap();
        }
        g.resolve_stack().unwrap();
        assert_eq!(g.player(Two).life, if optional { 17 } else { 20 });
    }
}
#[test]
fn sister_of_silence_counters_activated_abilities_but_cannot_counter_a_creature_spell() {
    for activated in [true, false] {
        let mut g = Game::with_starting_player(
            [
                player(
                    &["Island", "Island", "Island", "Island", "Island"],
                    &["Sister of Silence"],
                ),
                player(
                    &["Wayfarer's Bauble", "Forest", "Forest"],
                    &["Grizzly Bears"],
                ),
            ],
            Two,
        );
        g.phase = Phase::Main1;
        if activated {
            g.activate_basic_land_search(Two, g.player(Two).battlefield[0].id)
                .unwrap();
        } else {
            g.cast_main(0, Target::None).unwrap();
        }
        g.resolve_with_responses().unwrap();
        assert_eq!(g.player(One).hand.is_empty(), activated);
        assert_eq!(
            g.player(Two).battlefield.len(),
            if activated { 2 } else { 4 }
        );
    }
}
#[test]
fn raider_cannot_be_offered_as_a_blocker_or_declared_as_one() {
    let mut g = Game::new([
        player(&["Hill Giant"], &[]),
        player(&["Elvish Piper", "Goblin Raider"], &["Goblin Raider"]),
    ]);
    g.phase = Phase::Combat;
    assert!(!g.entry_offered(Two, g.player(Two).battlefield[0].id, &[0]));
    assert!(g.combat(&[(0, Some(1))]).is_err());
    assert!(!g.player(One).battlefield[0].tapped);
}

#[test]
fn another_attacker_granted_flying_evades_a_ground_blocker_and_loses_flying_at_cleanup() {
    let mut g = Game::new([
        player(&["Pegasus Courser", "Hill Giant"], &[]),
        player(&["Grizzly Bears"], &[]),
    ]);
    g.phase = Phase::Combat;
    g.combat(&[(0, None), (1, Some(0))]).unwrap();
    assert_eq!(g.player(Two).life, 16);
    assert_eq!(g.player(Two).battlefield[0].marked_damage(), 0);
    while g.turn < 3 {
        g.advance().unwrap();
    }
    g.phase = Phase::Combat;
    g.combat(&[(1, Some(0))]).unwrap();
    assert_eq!(g.player(Two).life, 16);
    assert_eq!(g.player(Two).graveyard[0].name, "Grizzly Bears");
}

#[test]
fn portal_choice_applies_to_the_hand_and_survives_removal_of_the_source() {
    use forge_native::game::cast_restriction::EntryChoice;
    let mut p = player(
        &["Forest", "Forest", "Forest"],
        &["Belbe's Portal", "Grizzly Bears", "Air Elemental"],
    );
    p.library = vec![card("Air Elemental"); 5];
    let mut g = Game::new([p, player(&[], &[])]);
    g.phase = Phase::Main1;
    g.cast_without_paying(One, 0, Target::None).unwrap();
    let mut automatic = g.clone();
    automatic.resolve_top().unwrap();
    assert_eq!(
        automatic
            .player(One)
            .battlefield
            .last()
            .unwrap()
            .chosen_creature_type(),
        Some("Elemental")
    );
    assert!(
        g.with_entry_choices(&[(One, EntryChoice::CreatureType("Island"))], |g| g
            .resolve_top())
            .is_err()
    );
    g.with_entry_choices(&[(One, EntryChoice::CreatureType("Bear"))], |g| {
        g.resolve_top()
    })
    .unwrap();
    let portal = g.player(One).battlefield.last().unwrap().id;
    g.activate_hand_entry(One, portal).unwrap();
    g.move_from_battlefield(One, portal, Destination::Hand)
        .unwrap();
    assert!(g.resolve_hand_entry(Some(1)).is_err());
    assert_eq!(g.stack_size(), 1);
    g.resolve_hand_entry(Some(0)).unwrap();
    assert_eq!(
        g.player(One).battlefield.last().unwrap().card.name,
        "Grizzly Bears"
    );
}

#[test]
fn portal_ai_offers_a_matching_creature_at_the_opponents_end_step() {
    use forge_native::duel::{PriorityPlay, choose_priority_play};
    let p = player(
        &["Belbe's Portal", "Island", "Island", "Island"],
        &["Grizzly Bears"],
    );
    let mut g = Game::with_starting_player([p, player(&[], &[])], Two);
    g.phase = Phase::End;
    let source = &g.player(One).battlefield[0];
    assert_eq!(source.chosen_creature_type(), Some("Bear"));
    let activation = PriorityPlay::HandEntry(source.id);
    assert_eq!(
        choose_priority_play(&mut g, One, AiPolicy::default()),
        Some(activation)
    );
    step(&mut g);
    assert!(g.player(One).hand.is_empty());
    assert!(
        g.player(One)
            .battlefield
            .iter()
            .any(|b| b.card.name == "Grizzly Bears")
    );
}
