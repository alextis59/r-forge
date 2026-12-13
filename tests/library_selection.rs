use forge_native::{
    catalog::Catalog,
    duel::{AiPolicy, PriorityPlay, choose_priority_play, parse_card},
    game::{
        Card, CastFrom, Game, LibraryChoice, Outcome, Phase, Player,
        Seat::{One, Two},
        Target,
        board_ability::{Play, Targets},
        depths::PermanentRef,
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
fn board(spell: Card<'static>, top: &[&str], lands: usize) -> Game<'static> {
    let mut p = Player::default();
    for _ in 0..lands {
        p.put_in_play(card("Island"));
    }
    p.hand.push(spell);
    p.library.extend(top.iter().rev().map(|n| card(n)));
    let mut g = Game::new([p, Player::default()]);
    g.phase = Phase::Main1;
    g
}
fn cast(g: &mut Game) {
    g.cast_from(CastFrom::Hand(0), Target::None).unwrap();
}
fn library<'a>(g: &Game<'a>) -> Vec<&'a str> {
    g.player(One).library.iter().rev().map(|c| c.name).collect()
}
fn hand<'a>(g: &Game<'a>) -> Vec<&'a str> {
    g.player(One).hand.iter().map(|c| c.name).collect()
}
fn order(keep: &[usize], rest: &[usize]) -> LibraryChoice {
    LibraryChoice {
        keep: keep.to_vec(),
        rest: rest.to_vec(),
    }
}

#[test]
fn costly_land_selection_is_legal_in_main_but_the_ai_waits_until_its_untap_is_next() {
    for (name, count, graveyard) in [
        ("Castle Vantress", 2, false),
        ("Tocasia's Dig Site", 1, true),
    ] {
        let mut p = Player::default();
        for n in [name, "Island", "Island", "Island", "Island"] {
            p.put_in_play(card(n));
        }
        p.library = ["Forest", "Swamp", "Mountain"].map(card).into();
        let mut g = Game::new([p.clone(), Player::default()]);
        g.phase = Phase::Main1;
        let play = Play {
            source: PermanentRef {
                controller: One,
                id: g.player(One).battlefield[0].id,
            },
            ability: 0,
            targets: Targets::All,
        };
        assert!(g.preferred_board_ability(One).is_none());
        g.activate_board_ability(play).unwrap();
        assert!(g.player(One).battlefield[0].tapped);
        assert_eq!(library(&g), ["Mountain", "Swamp", "Forest"]);
        assert!(
            g.resolve_top_with_library_choices(&[order(&[], &[1, 1])])
                .is_err()
        );
        assert_eq!(g.stack_size(), 1);
        let keep = if count == 2 { &[1][..] } else { &[] };
        g.resolve_top_with_library_choices(&[order(keep, &[0])])
            .unwrap();
        assert_eq!(g.player(One).surveil_this_turn, u32::from(graveyard));
        assert_eq!(g.player(One).scry_this_turn, u32::from(!graveyard));
        if graveyard {
            assert_eq!(g.player(One).graveyard[0].name, "Mountain");
            assert_eq!(library(&g), ["Swamp", "Forest"]);
        } else {
            assert_eq!(library(&g), ["Swamp", "Forest", "Mountain"]);
        }

        let mut end = Game::with_starting_player([p, Player::default()], Two);
        end.phase = Phase::End;
        assert_eq!(
            choose_priority_play(&mut end, One, AiPolicy::default()),
            Some(PriorityPlay::BoardAbility(play))
        );
    }
}

#[test]
fn frostpyre_sacrifices_as_a_cost_and_scries_before_damaging_each_creature() {
    use forge_native::game::Seat::Three;
    let mut p = Player::default();
    for name in [
        "Surtland Frostpyre",
        "Island",
        "Island",
        "Island",
        "Island",
        "Mountain",
        "Grizzly Bears",
    ] {
        p.put_in_play(card(name));
    }
    let mut opponent = Player::default();
    opponent.put_in_play(card("Grizzly Bears"));
    p.library = ["Forest", "Swamp", "Mountain"].map(card).into();
    let mut g =
        Game::before_table_play(vec![p, opponent.clone(), opponent], One, &[None; 3]).unwrap();
    let play = Play {
        source: PermanentRef {
            controller: One,
            id: g.player(One).battlefield[0].id,
        },
        ability: 0,
        targets: Targets::All,
    };
    g.phase = Phase::End;
    assert!(g.activate_board_ability(play).is_err());
    g.phase = Phase::Main2;
    g.activate_board_ability(play).unwrap();
    assert_eq!(g.player(One).graveyard[0].name, "Surtland Frostpyre");
    assert!(
        g.resolve_top_with_library_choices(&[order(&[], &[0])])
            .is_err()
    );
    assert!(g.player(Two).graveyard.is_empty());
    g.resolve_top_with_library_choices(&[order(&[1], &[0])])
        .unwrap();
    assert_eq!(library(&g), ["Swamp", "Forest", "Mountain"]);
    for seat in [One, Two, Three] {
        assert_eq!(
            g.player(seat).graveyard.last().unwrap().name,
            "Grizzly Bears"
        );
        assert_eq!(g.player(seat).life, 20);
    }
}

const TWICE: &str = "Name:Controlled selection\nManaCost:U\nTypes:Instant\nA:SP$ Scry | ScryNum$ 3 | SubAbility$ One\nSVar:One:DB$ Draw | SubAbility$ Two\nSVar:Two:DB$ Scry | ScryNum$ 2\n";
#[test]
fn later_choice_sees_the_cards_left_after_the_first_scry_and_draw() {
    let mut g = board(
        parse_card(TWICE).unwrap(),
        &["Island", "Plains", "Swamp", "Mountain", "Forest"],
        1,
    );
    cast(&mut g);
    g.resolve_top_with_library_choices(&[order(&[2, 0], &[1]), order(&[1], &[0])])
        .unwrap();
    assert_eq!(hand(&g), ["Swamp"]);
    assert_eq!(library(&g), ["Mountain", "Forest", "Plains", "Island"]);
    assert_eq!(g.player(One).scry_this_turn, 2);
    g.phase = Phase::End;
    g.advance().unwrap();
    assert_eq!(g.player(One).scry_this_turn, 0);
}
#[test]
fn invalid_later_choice_restores_the_entire_spell_and_all_previous_changes() {
    let mut g = board(
        parse_card(TWICE).unwrap(),
        &["Island", "Plains", "Swamp"],
        1,
    );
    cast(&mut g);
    for choices in [
        vec![],
        vec![order(&[2, 0], &[1]), order(&[1], &[1])],
        vec![order(&[2, 0], &[1]), order(&[2], &[0])],
    ] {
        assert!(g.resolve_top_with_library_choices(&choices).is_err());
        assert_eq!(g.stack_size(), 1);
        assert_eq!(library(&g), ["Island", "Plains", "Swamp"]);
        assert!(hand(&g).is_empty());
        assert_eq!(g.player(One).scry_this_turn, 0);
    }
    g.resolve_top_with_library_choices(&[order(&[1], &[0, 2]), order(&[], &[1, 0])])
        .unwrap();
    assert_eq!(library(&g), ["Swamp", "Island"]);
}
#[test]
fn dig_checks_exactly_the_available_count_and_orders_the_remainder() {
    let mut g = board(card("Impulse"), &["Island", "Plains", "Swamp"], 2);
    cast(&mut g);
    for bad in [
        order(&[], &[2, 1, 0]),
        order(&[0, 1], &[2]),
        order(&[0], &[1, 3]),
    ] {
        assert!(g.resolve_top_with_library_choices(&[bad]).is_err());
        assert_eq!(g.stack_size(), 1);
    }
    g.resolve_top_with_library_choices(&[order(&[1], &[2, 0])])
        .unwrap();
    assert_eq!(hand(&g), ["Plains"]);
    assert_eq!(library(&g), ["Swamp", "Island"]);
    let mut empty = board(card("Impulse"), &[], 2);
    cast(&mut empty);
    empty
        .resolve_top_with_library_choices(&[order(&[], &[])])
        .unwrap();
    assert_eq!(empty.outcome, Outcome::InProgress);
}
#[test]
fn surveil_and_dig_to_graveyard_trigger_narcomoeba_after_the_spell_finishes() {
    for spell in ["Consider", "Strategic Planning"] {
        let mut g = board(card(spell), &["Narcomoeba", "Forest", "Island"], 2);
        cast(&mut g);
        let choice = if spell == "Consider" {
            order(&[], &[0])
        } else {
            order(&[1], &[2, 0])
        };
        g.resolve_top_with_library_choices(&[choice]).unwrap();
        assert_eq!(hand(&g), ["Forest"]);
        assert_eq!(
            g.player(One).surveil_this_turn,
            u32::from(spell == "Consider")
        );
        assert_eq!(g.stack_size(), 1);
        use forge_native::game::LibraryGraveyardAction;
        let returned = g
            .player(One)
            .graveyard
            .iter()
            .find(|c| c.name == "Narcomoeba")
            .unwrap();
        let reason = if spell == "Consider" {
            LibraryGraveyardAction::Surveil
        } else {
            LibraryGraveyardAction::Dig
        };
        assert_eq!(returned.library_graveyard_action, Some(reason));
        g.resolve_top().unwrap();
        let returned = g
            .player(One)
            .battlefield
            .iter()
            .find(|b| b.card.name == "Narcomoeba")
            .unwrap();
        assert_eq!(returned.card.library_graveyard_action, None);
    }
}
#[test]
fn surveil_ai_keeps_a_short_library_and_uses_the_profile_at_the_boundary() {
    for (len, drawn) in [(10, "Air Elemental"), (11, "Forest")] {
        let mut top = vec!["Forest"; len];
        top[0] = "Air Elemental";
        let mut g = board(card("Consider"), &top, 1);
        cast(&mut g);
        g.resolve_top().unwrap();
        assert_eq!(hand(&g), [drawn]);
        assert_eq!(g.player(One).surveil_this_turn, 1);
    }
}
#[test]
fn mana_estimate_includes_tapped_lands_when_scrying_for_next_turn() {
    let mut g = board(card("Opt"), &["Hill Giant", "Island"], 4);
    cast(&mut g);
    assert!(!g.scry_to_bottom(One, &card("Hill Giant")));
    assert!(g.scry_to_bottom(One, &card("Air Elemental")));
    g.resolve_top().unwrap();
    assert_eq!(hand(&g), ["Hill Giant"]);
}
#[test]
fn selection_draws_can_lose_to_an_empty_library() {
    let mut g = board(card("Opt"), &[], 1);
    cast(&mut g);
    g.resolve_top().unwrap();
    assert_eq!(g.outcome, Outcome::Win(Two));
    assert_eq!(g.player(One).scry_this_turn, 1);
}
#[test]
fn brainstorm_uses_the_post_draw_hand_and_can_retry_a_failed_choice() {
    let mut g = board(
        card("Brainstorm"),
        &["Forest", "Island", "Mountain", "Swamp"],
        1,
    );
    cast(&mut g);
    assert!(
        g.resolve_top_choosing_returns(|hand, n| {
            assert_eq!((hand.len(), n), (3, 2));
            vec![0, 0]
        })
        .is_err()
    );
    assert_eq!(library(&g), ["Forest", "Island", "Mountain", "Swamp"]);
    assert_eq!(g.stack_size(), 1);
    g.resolve_top_choosing_returns(|hand, n| {
        assert_eq!((hand[2].name, n), ("Mountain", 2));
        vec![2, 0]
    })
    .unwrap();
    assert_eq!(library(&g), ["Mountain", "Forest", "Swamp"]);
    assert_eq!(hand(&g), ["Island"]);
}
#[test]
fn target_restrictions_and_unsupported_dig_modes_are_rejected() {
    for op in [
        "Dig | DigNum$ 3 | ChangeValid$ Creature",
        "Dig | DigNum$ 4 | ChangeNum$ Any",
        "Dig | DigNum$ 3 | Optional$ True",
        "Surveil | ValidTgts$ Player",
        "Scry | Defined$ Opponent",
        "ChangeZone | Origin$ Hand | Destination$ Library | Reorder$ True | ChangeNum$ 2",
    ] {
        assert!(
            parse_card(&format!(
                "Name:Restricted\nManaCost:U\nTypes:Instant\nA:SP$ {op}\n"
            ))
            .is_err(),
            "{op}"
        );
    }
}

#[test]
fn heuristic_waits_for_the_opponents_end_step_and_search_can_offer_opt_in_main_two() {
    use forge_native::duel::{AiPolicy, choose_main_spell, play_ai_phase, search_main_cast};
    let mut g = board(card("Opt"), &["Island", "Plains", "Island", "Forest"], 3);
    g.phase = Phase::Main2;
    assert_eq!(choose_main_spell(&g), None);
    assert_eq!(
        search_main_cast(&g, &Default::default(), 42)
            .unwrap()
            .action,
        Some((CastFrom::Hand(0), Target::None))
    );
    g.advance().unwrap();
    g.advance().unwrap();
    g.phase = Phase::End;
    play_ai_phase(&mut g, &Default::default(), &[AiPolicy::default(); 2], 42).unwrap();
    assert_eq!(g.player(One).graveyard[0].name, "Opt");
    assert_eq!(hand(&g), ["Island"]);
}
#[test]
fn dig_to_graveyard_preserves_the_last_draws_in_heuristics_and_search() {
    use forge_native::duel::{choose_main_spell, search_main_cast};
    let mut g = board(card("Strategic Planning"), &["Island"; 5], 2);
    g.phase = Phase::Main2;
    assert_eq!(choose_main_spell(&g), None);
    assert_eq!(
        search_main_cast(&g, &Default::default(), 42)
            .unwrap()
            .action,
        None
    );
}
#[test]
fn ramp_uses_dig_for_a_castable_mana_source_then_for_a_castable_payoff() {
    fn pick(lands: usize, held: &str, top: [&str; 4]) -> String {
        let mut p = Player::default();
        p.deck_plan = forge_native::deck_plan::DeckPlan::read(
            std::iter::empty(),
            forge_native::deck_plan::Setting::parse("ramp"),
        );
        for _ in 0..lands {
            p.put_in_play(card("Island"));
        }
        p.hand.extend([card("Impulse"), card(held)]);
        p.library = top.iter().rev().map(|n| card(n)).collect();
        let mut g = Game::new([p, Player::default()]);
        g.phase = Phase::Main2;
        cast(&mut g);
        g.resolve_top().unwrap();
        g.player(One).hand.last().unwrap().name.to_owned()
    }
    assert_eq!(
        pick(
            2,
            "Air Elemental",
            ["Forest", "Llanowar Elves", "Air Elemental", "Hill Giant"]
        ),
        "Llanowar Elves"
    );
    assert_eq!(
        pick(
            7,
            "Grizzly Bears",
            ["Forest", "Llanowar Elves", "Air Elemental", "Hill Giant"]
        ),
        "Air Elemental"
    );
}
#[test]
fn entry_selection_is_a_separate_trigger_with_an_ordered_choice() {
    let mut g = board(
        card("Augury Owl"),
        &["Plains", "Island", "Mountain", "Swamp"],
        2,
    );
    cast(&mut g);
    assert!(
        g.resolve_top_with_library_choices(&[order(&[0], &[1, 2])])
            .is_err()
    );
    g.resolve_top().unwrap();
    assert!(
        g.player(One)
            .battlefield
            .iter()
            .any(|b| b.card.name == "Augury Owl")
    );
    assert_eq!((g.stack_size(), g.player(One).scry_this_turn), (1, 0));
    assert!(
        g.resolve_top_with_library_choices(&[order(&[3], &[1, 2])])
            .is_err()
    );
    assert_eq!(g.stack_size(), 1);
    g.resolve_top_with_library_choices(&[order(&[2, 0], &[1])])
        .unwrap();
    assert_eq!(library(&g), ["Mountain", "Plains", "Swamp", "Island"]);
    assert_eq!(g.player(One).scry_this_turn, 1);
}
#[test]
fn countering_a_surveillance_trigger_leaves_its_creature_in_play() {
    let mut p = Player::default();
    for _ in 0..5 {
        p.put_in_play(card("Island"));
    }
    p.hand.push(card("Watcher in the Mist"));
    p.library.push(card("Forest"));
    let mut opp = Player::default();
    opp.put_in_play(card("Island"));
    opp.hand.push(card("Stifle"));
    let mut g = Game::new([p, opp]);
    g.phase = Phase::Main2;
    cast(&mut g);
    g.resolve_top().unwrap();
    let trigger = g.abilities_on_stack().next_back().unwrap().id;
    g.cast_with_priority(Two, CastFrom::Hand(0), Target::Ability(trigger), 0)
        .unwrap();
    g.resolve_stack().unwrap();
    assert_eq!(g.player(One).surveil_this_turn, 0);
    assert!(
        g.player(One)
            .battlefield
            .iter()
            .any(|b| b.card.name == "Watcher in the Mist")
    );
}

#[test]
fn transmute_only_at_sorcery_speed_and_validates_the_search_before_resolving() {
    let mut p = Player::default();
    for name in ["Island", "Swamp", "Island"] {
        p.put_in_play(card(name));
    }
    p.hand.push(card("Dimir Infiltrator"));
    p.library
        .extend([card("Grizzly Bears"), card("Hill Giant")]);
    let mut g = Game::new([p, Player::default()]);
    g.phase = Phase::End;
    assert!(g.activate_hand_search(One, 0, 0).is_err());
    assert_eq!(g.player(One).hand.len(), 1);
    g.phase = Phase::Main1;
    let tutor =
        forge_native::game::hand_search::TutorAbility::Hand(g.player(One).hand[0].hand_searches[0]);
    assert!(!g.tutor_has_use(One, 0, tutor));
    g.activate_hand_search(One, 0, 0).unwrap();
    assert!(g.resolve_hand_search(Some(0)).is_err());
    assert_eq!(g.stack_size(), 1);
    assert_eq!(g.player(One).library.len(), 2);
    let mut declined = g.clone();
    declined.resolve_hand_search(None).unwrap();
    assert_eq!(declined.player(One).library.len(), 2);
    assert!(declined.player(One).hand.is_empty());
    g.resolve_hand_search(Some(1)).unwrap();
    let found = &g.player(One).hand[0];
    assert_eq!(found.name, "Grizzly Bears");
    assert_eq!(found.seen_in_hand_by, Some((Two, g.turn)));
}

#[test]
fn two_typecycling_abilities_use_the_announced_filter_on_the_opponents_turn() {
    let mut p = Player::default();
    p.hand.push(parse_card("Name:Two options\nTypes:Creature Beast\nManaCost:5\nPT:4/4\nK:TypeCycling:Mountain:1\nK:TypeCycling:Forest:1").unwrap());
    p.put_in_play(card("Swamp"));
    p.library.extend([card("Forest"), card("Mountain")]);
    let mut g = Game::with_starting_player([p, Player::default()], Two);
    g.phase = Phase::End;
    let mut alternative = g.clone();
    alternative.activate_hand_search(One, 0, 0).unwrap();
    alternative.resolve_hand_search(Some(0)).unwrap();
    assert_eq!(alternative.player(One).hand[0].name, "Mountain");
    g.activate_hand_search(One, 0, 1).unwrap();
    assert!(g.resolve_hand_search(Some(0)).is_err());
    g.resolve_stack().unwrap();
    assert_eq!(g.player(One).hand[0].name, "Forest");
}

#[test]
fn twincast_can_keep_an_original_target_or_retarget_an_opposing_spell() {
    let mut p = Player::default();
    let mut q = Player::default();
    q.put_in_play(card("Hill Giant"));
    q.hand.push(card("Shock"));
    p.put_in_play(card("Island"));
    p.put_in_play(card("Island"));
    p.hand.push(card("Twincast"));
    let mut g = Game::new([p, q]);
    g.cast_without_paying(Two, 0, Target::Player(One)).unwrap();
    let original = g.top_spell_id().unwrap();
    g.cast_with_priority(One, CastFrom::Hand(0), Target::Spell(original), 0)
        .unwrap();
    let mut keep = g.clone();
    keep.resolve_copy_spell(Target::Player(One)).unwrap();
    keep.resolve_stack().unwrap();
    assert_eq!(keep.player(One).life, 16);
    assert!(g.resolve_copy_spell(Target::Spell(original)).is_err());
    assert_eq!(g.stack_size(), 2);
    g.resolve_copy_spell(Target::Player(Two)).unwrap();
    assert_eq!(g.stack_cards_of(One).next().unwrap().name, "Shock");
    g.resolve_stack().unwrap();
    assert_eq!((g.player(One).life, g.player(Two).life), (18, 18));
    assert_eq!(
        g.player(One)
            .graveyard
            .iter()
            .map(|c| c.name)
            .collect::<Vec<_>>(),
        ["Twincast"]
    );
    assert_eq!(
        g.player(Two)
            .graveyard
            .iter()
            .map(|c| c.name)
            .collect::<Vec<_>>(),
        ["Shock"]
    );
}

#[test]
fn heuristic_copies_a_lethal_shock_during_normal_priority() {
    let mut p = Player::default();
    for _ in 0..2 {
        p.put_in_play(card("Island"));
    }
    p.hand.extend([card("Shock"), card("Twincast")]);
    let mut q = Player::default();
    q.life = 4;
    let mut g = Game::new([p, q]);
    g.cast_without_paying(One, 0, Target::Player(Two)).unwrap();
    g.resolve_with_responses().unwrap();
    assert_eq!(g.outcome, Outcome::Win(One));
    assert!(g.player(One).hand.is_empty());
}

#[test]
fn attacking_guides_reveal_public_information_to_both_search_controllers() {
    let mut p = Player::default();
    for _ in 0..2 {
        p.put_in_play(card("Goblin Guide"));
    }
    let mut q = Player::default();
    q.library = ["Island", "Plains", "Shock", "Forest"].map(card).into();
    q.hand.push(card("Mountain"));
    let mut g = Game::new([p, q]);
    g.phase = Phase::Combat;
    g.declare_attackers(&[0, 1], |_| false).unwrap();
    g.resolve_stack().unwrap();
    let top = g.player(Two).public_library_top().unwrap().game_id;
    let land = g.player(Two).hand[1].game_id;
    assert_eq!(g.player(Two).hand[1].name, "Forest");
    assert_eq!(g.player(Two).public_library_top().unwrap().name, "Shock");
    for seed in 1..16 {
        for seat in [One, Two] {
            let view = g.sample_hidden_for(seat, seed);
            assert_eq!(view.player(Two).library.last().unwrap().game_id, top);
            assert!(view.player(Two).hand.iter().any(|c| c.game_id == land));
        }
    }
    let mut drawn = g.clone();
    drawn.draw_with_dredge(Two, None).unwrap();
    assert!(drawn.player(Two).public_library_top().is_none());
    for seed in 1..16 {
        assert!(
            drawn
                .sample_hidden_for(One, seed)
                .player(Two)
                .hand
                .iter()
                .any(|c| c.game_id == top)
        );
    }
    g.shuffle_library(Two);
    assert!(g.player(Two).public_library_top().is_none());
    assert!((1..16).any(|s| {
        g.sample_hidden_for(One, s)
            .player(Two)
            .hand
            .iter()
            .any(|c| c.game_id == top)
    }));
}

#[test]
fn ponder_preserves_the_chosen_order_and_private_knowledge_after_drawing() {
    let mut p = Player::default();
    p.hand.push(card("Ponder"));
    p.library = ["Mountain", "Forest", "Island", "Swamp", "Plains"]
        .map(card)
        .into();
    let mut g = Game::new([p, Player::default()]);
    g.cast_without_paying(One, 0, Target::None).unwrap();
    assert!(g.resolve_rearrange_top(&[0, 0, 2], false).is_err());
    assert_eq!(g.stack_size(), 1);
    let mut shuffled = g.clone();
    shuffled.resolve_rearrange_top(&[1, 2, 0], true).unwrap();
    assert_eq!(shuffled.player(One).hand.len(), 1);
    assert!(shuffled.known_library_top(One, One).is_none());
    g.resolve_rearrange_top(&[1, 2, 0], false).unwrap();
    assert_eq!(g.player(One).hand[0].name, "Swamp");
    assert_eq!(g.known_library_top(One, One).unwrap().name, "Island");
    assert!(g.known_library_top(One, Two).is_none());
    g.draw_cards(One, 1);
    assert_eq!(g.known_library_top(One, One).unwrap().name, "Plains");
    g.draw_cards(One, 1);
    assert!(g.known_library_top(One, One).is_none());
}

#[test]
fn a_mandatory_tutor_puts_a_private_choice_on_top_and_charges_life_even_when_empty() {
    let mut g = board(card("Vampiric Tutor"), &["Forest", "Squire", "Shock"], 0);
    g.cast_without_paying(One, 0, Target::None).unwrap();
    assert!(g.resolve_library_tutor(&[], None).is_err());
    assert!(g.resolve_library_tutor(&[1], Some(0)).is_err());
    assert_eq!(g.player(One).life, 20);
    assert_eq!(g.stack_size(), 1);
    g.resolve_library_tutor(&[1], None).unwrap();
    assert_eq!(g.player(One).life, 18);
    assert_eq!(g.known_library_top(One, One).unwrap().name, "Squire");
    assert!(g.known_library_top(One, Two).is_none());
    assert_eq!(g.player(One).library.len(), 3);
    let mut empty = board(card("Imperial Seal"), &[], 0);
    empty.cast_without_paying(One, 0, Target::None).unwrap();
    empty.resolve_library_tutor(&[], None).unwrap();
    assert_eq!(empty.player(One).life, 18);
}

#[test]
fn constrained_tutors_can_fail_to_find_and_reveal_only_a_legal_selection() {
    let mut g = board(card("Mystical Tutor"), &["Forest", "Squire", "Ponder"], 0);
    g.cast_without_paying(One, 0, Target::None).unwrap();
    assert!(g.resolve_library_tutor(&[1], None).is_err());
    let mut decline = g.clone();
    decline.resolve_library_tutor(&[], None).unwrap();
    assert!(decline.known_library_top(One, One).is_none());
    g.resolve_library_tutor(&[2], None).unwrap();
    assert_eq!(g.known_library_top(One, Two).unwrap().name, "Ponder");
    assert_eq!(g.player(One).life, 20);
    let mut pile = board(
        card("Congregation at Dawn"),
        &["Squire", "Grizzly Bears", "Mountain", "Storm Crow"],
        0,
    );
    pile.cast_without_paying(One, 0, Target::None).unwrap();
    assert!(pile.resolve_library_tutor(&[1, 1], None).is_err());
    pile.resolve_library_tutor(&[3, 0], None).unwrap();
    assert_eq!(pile.known_library_top(One, One).unwrap().name, "Storm Crow");
    assert!(pile.known_library_top(One, Two).is_none());
    pile.draw_cards(One, 1);
    assert_eq!(pile.known_library_top(One, One).unwrap().name, "Squire");
}

#[test]
fn instant_tutors_are_available_before_untap_with_a_nonland_they_can_find() {
    let mut p = Player::default();
    p.put_in_play(card("Swamp"));
    p.hand.push(card("Vampiric Tutor"));
    p.library = vec![card("Squire")];
    let mut g = Game::with_starting_player([p, Player::default()], Two);
    g.phase = Phase::End;
    assert!(g.accepts_end_step_selection(One, &g.player(One).hand[0]));
    assert_eq!(g.choose_end_step_selection(One), Some(0));
}

#[test]
fn bringers_tutor_is_optional_and_payment_and_the_private_choice_happen_on_resolution() {
    use forge_native::game::{CastFrom, Seat::Two};
    let mut p = Player::default();
    p.put_in_play(card("Bringer of the Black Dawn"));
    p.library.extend(["Mountain", "Island", "Forest"].map(card));
    p.life = 5;
    let mut q = Player::default();
    q.put_in_play(card("Island"));
    q.hand.push(card("Stifle"));
    let mut g = Game::new([p, q]);
    assert_eq!(g.stack_size(), 1);
    assert_eq!(g.player(One).life, 5);
    assert!(g.resolve_upkeep_life_tutor(true, Some(3)).is_err());
    assert_eq!(g.stack_size(), 1);
    let mut stifled = g.clone();
    let trigger = stifled.abilities_on_stack().last().unwrap().id;
    stifled
        .cast_with_priority(Two, CastFrom::Hand(0), Target::Ability(trigger), 0)
        .unwrap();
    stifled.resolve_top().unwrap();
    assert_eq!(stifled.stack_size(), 0);
    assert_eq!(stifled.player(One).life, 5);
    let mut declined = g.clone();
    declined.resolve_upkeep_life_tutor(false, None).unwrap();
    assert_eq!(declined.player(One).library.last().unwrap().name, "Forest");
    assert_eq!(declined.player(One).life, 5);
    g.resolve_upkeep_life_tutor(true, Some(2)).unwrap();
    assert_eq!(g.player(One).life, 3);
    assert_eq!(g.player(One).library.last().unwrap().name, "Mountain");
    assert!(g.player(One).public_library_top().is_none());
}

#[test]
fn black_bringer_can_pay_five_different_colors_instead_of_its_printed_cost() {
    use forge_native::game::CastFrom;
    let mut p = Player::default();
    for land in ["Plains", "Island", "Swamp", "Mountain", "Forest"] {
        p.put_in_play(card(land));
    }
    p.hand.push(card("Bringer of the Black Dawn"));
    let mut g = Game::new([p, Player::default()]);
    g.phase = Phase::Main2;
    g.cast_paying_alternative(One, CastFrom::Hand(0), Target::None, 0, 0, &[])
        .unwrap();
    assert!(g.player(One).battlefield.iter().all(|b| b.tapped));
    g.resolve_top().unwrap();
    assert_eq!(
        g.player(One).battlefield.last().unwrap().power_toughness(),
        Some((5, 5))
    );
    assert_eq!(g.stack_size(), 0);
}

#[test]
fn filtered_dig_can_decline_a_match_and_only_reveals_a_card_actually_chosen() {
    let top = [
        "Shock",
        "Sol Ring",
        "Island",
        "Grizzly Bears",
        "Forest",
        "Mountain",
    ];
    let mut g = board(card("Ancient Stirrings"), &top, 0);
    g.add_card_to_zone(
        One,
        forge_native::game::card_identity::PlayerZone::Battlefield,
        card("Forest"),
    );
    cast(&mut g);
    for pick in [0, 5] {
        assert!(
            g.resolve_top_with_library_choices(&[order(&[pick], &[1, 2, 3, 4])])
                .is_err()
        );
        assert_eq!(library(&g), top);
        assert_eq!(g.stack_size(), 1);
    }
    let mut declined = g.clone();
    declined
        .resolve_top_with_library_choices(&[order(&[], &[1, 2, 0, 3, 4])])
        .unwrap();
    assert!(hand(&declined).is_empty());
    assert_eq!(
        library(&declined),
        [
            "Mountain",
            "Sol Ring",
            "Island",
            "Shock",
            "Grizzly Bears",
            "Forest"
        ]
    );
    g.resolve_top_with_library_choices(&[order(&[2], &[0, 4, 1, 3])])
        .unwrap();
    assert_eq!(hand(&g), ["Island"]);
    assert_eq!(g.player(One).hand[0].seen_in_hand_by, Some((Two, g.turn)));
    assert_eq!(
        library(&g),
        ["Mountain", "Shock", "Forest", "Sol Ring", "Grizzly Bears"]
    );
}

#[test]
fn a_land_search_can_fail_and_reveals_the_selected_nonbasic_land() {
    let mut g = board(
        card("Sylvan Scrying"),
        &["Shock", "Urza's Mine", "Forest"],
        1,
    );
    g.add_card_to_zone(
        One,
        forge_native::game::card_identity::PlayerZone::Battlefield,
        card("Forest"),
    );
    cast(&mut g);
    assert!(g.resolve_library_tutor(&[0], Some(0)).is_err());
    let mut declined = g.clone();
    declined.resolve_library_tutor(&[], None).unwrap();
    assert_eq!(declined.player(One).library.len(), 3);
    assert!(hand(&declined).is_empty());
    g.resolve_library_tutor(&[1], Some(0)).unwrap();
    assert_eq!(hand(&g), ["Urza's Mine"]);
    assert_eq!(g.player(One).hand[0].seen_in_hand_by, Some((Two, g.turn)));
    assert_eq!(g.player(One).library.len(), 2);
}
