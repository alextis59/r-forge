use forge_native::{
    catalog::Catalog,
    duel::parse_card,
    game::{Card, Game, Player, Seat::One, Target},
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
fn from_yard(yard: &[&str], library: &[&str]) -> Game<'static> {
    let mut p = Player::default();
    p.graveyard = yard.iter().map(|s| card(s)).collect();
    p.library = library.iter().map(|s| card(s)).collect();
    Game::new([p, Player::default()])
}

#[test]
fn a_dredge_is_optional_and_needs_the_entire_mill_before_the_draw_is_replaced() {
    let mut g = from_yard(&["Greater Mossdog", "Forest"], &["Island", "Mountain"]);
    let p = g.player(One);
    let mossdog = p.graveyard[0].graveyard_id;
    let forest = p.graveyard[1].graveyard_id;
    for choice in [mossdog, forest, Some(12345)] {
        assert!(g.draw_with_dredge(One, choice).is_err());
        assert_eq!(
            (
                g.player(One).library.len(),
                g.player(One).graveyard.len(),
                g.player(One).hand.len()
            ),
            (2, 2, 0)
        );
    }
    g.draw_with_dredge(One, None).unwrap();
    assert_eq!(g.player(One).hand[0].name, "Mountain");
    let mut g = from_yard(&["Dakmor Salvage"], &["Island", "Mountain"]);
    let id = g.player(One).graveyard[0].graveyard_id;
    g.draw_with_dredge(One, id).unwrap();
    let p = g.player(One);
    assert_eq!(p.hand[0].name, "Dakmor Salvage");
    assert_eq!(p.hand[0].graveyard_id, None);
    assert!(p.library.is_empty());
    assert_eq!(
        p.graveyard.iter().map(|c| c.name).collect::<Vec<_>>(),
        ["Mountain", "Island"]
    );
    assert_ne!(p.graveyard[0].graveyard_id, p.graveyard[1].graveyard_id);
}

#[test]
fn a_milled_replacement_can_be_used_for_the_next_draw_of_divination() {
    let mut p = Player::default();
    for _ in 0..3 {
        p.put_in_play(card("Island"));
    }
    p.hand.push(card("Divination"));
    p.graveyard.push(card("Dakmor Salvage"));
    p.library = vec![card("Forest"); 12];
    p.library.push(card("Greater Mossdog"));
    let mut g = Game::new([p, Player::default()]);
    g.advance().unwrap();
    g.cast_main(0, Target::None).unwrap();
    g.resolve_with_responses().unwrap();
    let p = g.player(One);
    assert_eq!(p.library.len(), 8);
    assert_eq!(
        p.hand.iter().map(|c| c.name).collect::<Vec<_>>(),
        ["Dakmor Salvage", "Greater Mossdog"]
    );
    assert_eq!(p.graveyard.iter().filter(|c| c.name == "Forest").count(), 4);
    assert!(p.graveyard.iter().any(|c| c.name == "Divination"));
}

#[test]
fn mill_triggers_offer_a_choice_and_track_the_specific_graveyard_object() {
    for action in ["accept", "decline", "exile"] {
        let mut g = from_yard(&["Narcomoeba", "Dakmor Salvage"], &["Forest", "Narcomoeba"]);
        let old = g.player(One).graveyard[0].graveyard_id;
        let id = g.player(One).graveyard[1].graveyard_id;
        g.draw_with_dredge(One, id).unwrap();
        assert_eq!(g.stack_size(), 1);
        assert!(g.player(One).battlefield.is_empty());
        if action == "exile" {
            let index = g
                .player(One)
                .graveyard
                .iter()
                .position(|c| c.name == "Narcomoeba" && c.graveyard_id != old)
                .unwrap();
            g.exile_from_graveyard(One, index).unwrap();
        }
        if action == "accept" {
            g.resolve_top().unwrap();
        } else {
            g.resolve_milled_return(action != "decline").unwrap();
        }
        let p = g.player(One);
        assert_eq!(
            p.battlefield
                .iter()
                .filter(|p| p.card.name == "Narcomoeba")
                .count(),
            usize::from(action == "accept")
        );
        assert_eq!(p.exile.len(), usize::from(action == "exile"));
        assert!(p.graveyard.iter().any(|c| c.graveyard_id == old));
        assert_eq!(
            p.graveyard
                .iter()
                .filter(|c| c.name == "Narcomoeba")
                .count(),
            if action == "decline" { 2 } else { 1 }
        );
    }
}

#[test]
fn a_dredge_plan_selects_its_draw_replacement_using_the_current_library_size() {
    for (count, choose, combo) in [
        (40, "Greater Mossdog", true),
        (14, "Dakmor Salvage", true),
        (40, "Dakmor Salvage", false),
        (8, "Forest", true),
    ] {
        let mut p = Player::default();
        p.library = vec![card("Forest"); count];
        p.graveyard = vec![card("Dakmor Salvage"), card("Greater Mossdog")];
        if combo {
            p.hand = vec![card("Greater Mossdog"); 3];
            p.hand.extend(vec![card("Desert Cerodon"); 4]);
            p.hand.push(card("Narcomoeba"));
        }
        let mut g = Game::new([p, Player::default()]);
        g.draw_cards(One, 1);
        assert_eq!(g.player(One).hand.last().unwrap().name, choose);
    }
}

#[test]
fn a_dredge_deck_casts_a_fuel_spell_first_and_discards_its_engine_at_cleanup() {
    use forge_native::{duel::choose_main_spell, game::Phase};
    let mut p = Player::default();
    p.library = vec![card("Forest"); 20];
    p.library.extend(vec![card("Greater Mossdog"); 4]);
    p.library.extend(vec![card("Desert Cerodon"); 4]);
    p.library.push(card("Narcomoeba"));
    p.hand = vec![
        card("Greater Mossdog"),
        card("Grizzly Bears"),
        card("Mental Note"),
    ];
    p.hand.extend(vec![card("Forest"); 5]);
    for name in ["Island", "Forest", "Forest", "Forest"] {
        p.put_in_play(card(name));
    }
    let mut g = Game::new([p, Player::default()]);
    g.advance().unwrap();
    assert_eq!(choose_main_spell(&g), Some(2));
    while g.phase != Phase::End {
        g.advance().unwrap();
    }
    g.advance().unwrap();
    assert_eq!(g.player(One).hand.len(), 7);
    assert_eq!(
        g.player(One)
            .graveyard
            .iter()
            .map(|c| c.name)
            .collect::<Vec<_>>(),
        ["Greater Mossdog"]
    );
}

#[test]
fn the_ai_gives_priority_to_a_mill_trigger_from_the_other_players_draw_step() {
    use forge_native::{
        ai_timeout::Sessions,
        duel::{AiPolicy, play_ai_phase},
        game::{Phase, Seat::Two},
    };
    let mut p = Player::default();
    p.graveyard.push(card("Dakmor Salvage"));
    p.library = vec![card("Forest"); 9];
    p.library.push(card("Narcomoeba"));
    let mut g = Game::new([Player::default(), p]);
    while g.active != Two {
        g.advance().unwrap();
    }
    assert_eq!(g.phase, Phase::Upkeep);
    let sessions = Sessions::default();
    let policies = [AiPolicy::default(); 2];
    play_ai_phase(&mut g, &sessions, &policies, 42).unwrap();
    assert_eq!(g.phase, Phase::Draw);
    assert_eq!(g.stack_size(), 0);
    assert!(
        g.player(Two)
            .battlefield
            .iter()
            .any(|b| b.card.name == "Narcomoeba")
    );
    play_ai_phase(&mut g, &sessions, &policies, 42).unwrap();
    assert_eq!(g.phase, Phase::Main1);
    play_ai_phase(&mut g, &sessions, &policies, 42).unwrap();
    assert_eq!(g.phase, Phase::Combat);
}

#[test]
fn a_diamond_cannot_pay_for_a_spell_in_hand_but_can_pay_for_flashback() {
    use forge_native::{
        game::{CastFrom, Phase, Seat::Two},
        mana::Color,
    };
    let mut p = Player::default();
    p.put_in_play(card("Lion's Eye Diamond"));
    let id = p.battlefield[0].id;
    p.hand = vec![card("Breakthrough"), card("Faithless Looting")];
    p.library = vec![card("Forest"); 4];
    let mut g = Game::new([p, Player::default()]);
    g.phase = Phase::Main1;
    assert!(g.cast_main(0, Target::None).is_err());
    assert!(g.cast_main(1, Target::None).is_err());
    assert!(g.activate_mana(Two, id, Color::Red, None).is_err());
    assert!(
        g.activate_hand_discard_mana(One, id, Color::Colorless)
            .is_err()
    );
    assert_eq!(g.player(One).hand.len(), 2);
    assert_eq!(g.player(One).battlefield.len(), 1);
    assert!(g.player(One).mana_pool.is_empty());
    g.activate_mana(One, id, Color::Red, None).unwrap();
    assert_eq!(g.player(One).mana_pool, [8; 3]);
    assert!(g.player(One).hand.is_empty());
    assert!(g.player(One).battlefield.is_empty());
    assert_eq!(g.stack_size(), 0);
    let index = g
        .player(One)
        .graveyard
        .iter()
        .position(|c| c.name == "Faithless Looting")
        .unwrap();
    g.cast_from(CastFrom::ManaFlashback(index), Target::None)
        .unwrap();
    assert!(g.player(One).mana_pool.is_empty());
    g.resolve_top_choosing_discards(|hand, count| {
        assert_eq!((hand.len(), count), (2, 2));
        vec![0, 1]
    })
    .unwrap();
    assert_eq!(g.player(One).exile[0].name, "Faithless Looting");
    assert_eq!(g.player(One).library.len(), 2);
}

#[test]
fn discard_choices_use_the_hand_after_drawing_and_roll_back_invalid_input() {
    use forge_native::game::{CastFrom, Phase};
    let mut p = Player::default();
    for _ in 0..3 {
        p.put_in_play(card("Island"));
    }
    p.hand = vec![card("Breakthrough"), card("Swamp"), card("Swamp")];
    p.library = ["Island", "Mountain", "Forest", "Plains"]
        .map(card)
        .to_vec();
    let mut g = Game::new([p, Player::default()]);
    g.phase = Phase::Main1;
    g.cast_from_x(CastFrom::Hand(0), Target::None, 2).unwrap();
    let mark = g.mark_for_rollback();
    for bad in [vec![0, 0, 3, 4], vec![0, 2, 5, 6], vec![2, 3]] {
        assert!(
            g.resolve_top_choosing_discards(|hand, count| {
                assert_eq!(
                    hand.iter().map(|c| c.name).collect::<Vec<_>>(),
                    ["Swamp", "Swamp", "Plains", "Forest", "Mountain", "Island"]
                );
                assert_eq!(count, 4);
                bad.clone()
            })
            .is_err()
        );
        assert_eq!(g.stack_size(), 1);
        assert_eq!(g.player(One).hand.len(), 2);
        assert_eq!(g.player(One).library.len(), 4);
        assert!(g.player(One).graveyard.is_empty());
    }
    g.resolve_top_choosing_discards(|_, _| vec![5, 0, 4, 3])
        .unwrap();
    assert_eq!(
        g.player(One)
            .hand
            .iter()
            .map(|c| c.name)
            .collect::<Vec<_>>(),
        ["Swamp", "Plains"]
    );
    assert_eq!(g.player(One).graveyard.len(), 5);
    assert!(g.rollback_to(mark));
    assert_eq!((g.stack_size(), g.player(One).library.len()), (1, 4));
}

#[test]
fn a_flashback_spell_uses_its_alternate_cost_timing_and_exile_replacement() {
    use forge_native::{
        duel::choose_main_cast,
        game::{CastFrom, Phase, Seat::Two},
    };
    for counter in [false, true] {
        let mut p = Player::default();
        for _ in 0..2 {
            p.put_in_play(card("Island"));
        }
        p.put_in_play(card("Forest"));
        p.graveyard = vec![
            card("Think Twice"),
            card("Island"),
            card("Faithless Looting"),
        ];
        p.library = vec![card("Mountain"); 6];
        let mut opp = Player::default();
        if counter {
            opp.put_in_play(card("Island"));
            opp.put_in_play(card("Island"));
            opp.hand.push(card("Counterspell"));
        }
        let mut g = Game::new([p, opp]);
        assert!(
            g.cast_with_priority(One, CastFrom::ManaFlashback(2), Target::None, 0)
                .is_err()
        );
        g.phase = Phase::Main1;
        assert!(
            g.cast_from(CastFrom::ManaFlashback(2), Target::None)
                .is_err()
        );
        assert!(
            g.cast_from(CastFrom::ManaFlashback(1), Target::None)
                .is_err()
        );
        assert_eq!(choose_main_cast(&g), None);
        g.phase = Phase::Main2;
        assert_eq!(choose_main_cast(&g), Some(CastFrom::ManaFlashback(0)));
        g.active = Two;
        g.phase = Phase::End;
        g.cast_with_priority(One, CastFrom::ManaFlashback(0), Target::None, 0)
            .unwrap();
        assert_eq!(
            g.player(One)
                .battlefield
                .iter()
                .filter(|b| b.tapped)
                .count(),
            3
        );
        g.resolve_with_responses().unwrap();
        assert_eq!(g.player(One).exile[0].name, "Think Twice");
        assert_eq!(g.player(One).hand.len(), usize::from(!counter));
        assert!(
            g.player(One)
                .graveyard
                .iter()
                .all(|c| c.name != "Think Twice")
        );
    }
}

#[test]
fn the_dredge_ai_uses_the_diamond_while_the_blue_refill_is_on_the_stack() {
    use forge_native::game::Phase;
    let mut p = Player::default();
    p.library = vec![card("Forest"); 24];
    for _ in 0..4 {
        p.library.push(card("Mental Note"));
        p.library.push(card("Greater Mossdog"));
    }
    p.library.push(card("Narcomoeba"));
    p.hand = vec![card("Golgari Grave-Troll"), card("Breakthrough")];
    p.put_in_play(card("Island"));
    p.put_in_play(card("Lion's Eye Diamond"));
    let mut g = Game::new([p, Player::default()]);
    g.phase = Phase::Main1;
    g.cast_main(1, Target::None).unwrap();
    g.resolve_with_responses().unwrap();
    let p = g.player(One);
    assert_eq!(p.mana_pool, [2; 3]);
    assert!(p.battlefield.iter().any(|b| b.card.name == "Narcomoeba"));
    assert!(p.graveyard.iter().any(|c| c.name == "Lion's Eye Diamond"));
    assert!(p.hand.is_empty());
}

#[test]
fn a_counterspell_in_the_graveyard_can_answer_an_opponents_spell() {
    use forge_native::game::{Phase, Seat::Two};
    let mut p = Player::default();
    p.put_in_play(card("Mountain"));
    p.hand.push(card("Lightning Bolt"));
    let mut q = Player::default();
    q.graveyard = vec![card("Fervent Denial")];
    for _ in 0..7 {
        q.put_in_play(card("Island"));
    }
    let mut g = Game::new([p, q]);
    g.phase = Phase::Main1;
    g.cast_main(0, Two).unwrap();
    g.resolve_with_responses().unwrap();
    assert_eq!(g.player(Two).life, 20);
    assert!(g.player(Two).graveyard.is_empty());
    assert_eq!(g.player(Two).exile[0].name, "Fervent Denial");
    assert_eq!(g.player(One).graveyard[0].name, "Lightning Bolt");
}

#[test]
fn cabal_therapy_remembers_only_cards_still_in_the_hand_revealed_this_turn() {
    use forge_native::game::{CastFrom, GameLogVerbosity, Phase, Seat::Two};
    let mut p = Player::default();
    p.hand = vec![card("Cabal Therapy"), card("Cabal Therapy")];
    p.put_in_play(card("Swamp"));
    let mut opp = Player::default();
    opp.library = vec![card("Counterspell"); 6];
    opp.hand = vec![
        card("Lightning Bolt"),
        card("Lightning Bolt"),
        card("Grizzly Bears"),
        card("Island"),
    ];
    let mut g = Game::new([p, opp]);
    g.phase = Phase::Main1;
    g.remember_revealed_in_hand(One, Two, 0).unwrap();
    g.cast_main(0, Two).unwrap();
    g.resolve_top().unwrap();
    let self_therapy = CastFrom::Hand(0);
    let name = |g: &Game| {
        g.named_discard_name(One, self_therapy.card(g.player(One)), Two.into())
            .map(str::to_owned)
    };
    assert_eq!(name(&g).as_deref(), Some("Grizzly Bears"));
    assert!(
        g.player(Two)
            .graveyard
            .iter()
            .all(|c| c.seen_in_hand_by.is_none())
    );
    assert_eq!(g.game_log(GameLogVerbosity::Low).count(), 0);
    assert_eq!(g.game_log(GameLogVerbosity::Medium).count(), 1);
    g.phase = Phase::End;
    g.advance().unwrap();
    assert_eq!(name(&g).as_deref(), Some("Counterspell"));
}

#[test]
fn cathartic_reunion_pays_both_discards_before_the_opponent_can_counter_it() {
    use forge_native::game::{CastFrom, Phase, Seat::Two};
    let mut p = Player::default();
    p.hand = ["Forest", "Cathartic Reunion", "Island", "Swamp"]
        .map(card)
        .to_vec();
    p.library = vec![card("Plains"); 6];
    p.put_in_play(card("Mountain"));
    p.put_in_play(card("Forest"));
    let mut q = Player::default();
    q.put_in_play(card("Island"));
    q.put_in_play(card("Island"));
    q.hand.push(card("Counterspell"));
    let mut g = Game::new([p, q]);
    g.phase = Phase::Main1;
    for choice in [vec![1, 2], vec![0, 0], vec![0, 4], vec![2]] {
        assert!(
            g.cast_discarding(One, CastFrom::Hand(1), Target::None, 0, &choice)
                .is_err()
        );
        assert_eq!(g.player(One).hand.len(), 4);
        assert_eq!(g.stack_size(), 0);
        assert!(g.player(One).graveyard.is_empty());
        assert!(g.player(One).battlefield.iter().all(|b| !b.tapped));
    }
    g.cast_discarding(One, CastFrom::Hand(1), Target::None, 0, &[2, 0])
        .unwrap();
    let p = g.player(One);
    assert_eq!(g.stack_size(), 1);
    assert_eq!(
        p.graveyard.iter().map(|c| c.name).collect::<Vec<_>>(),
        ["Forest", "Island"]
    );
    assert_eq!(p.hand[0].name, "Swamp");
    assert_eq!(p.library.len(), 6);
    g.resolve_with_responses().unwrap();
    assert_eq!(g.player(One).library.len(), 6);
    assert_eq!(
        g.player(One).graveyard.last().unwrap().name,
        "Cathartic Reunion"
    );
    assert_eq!(g.player(Two).graveyard[0].name, "Counterspell");
}

#[test]
fn discard_costs_need_another_card_and_enable_dredge_before_the_first_draw() {
    use forge_native::game::{CastFrom, Phase, Seat::Two};
    for (spell, required) in [
        ("Cathartic Reunion", 2),
        ("Tormenting Voice", 1),
        ("Thrill of Possibility", 1),
    ] {
        let mut p = Player::default();
        p.put_in_play(card("Mountain"));
        p.put_in_play(card("Mountain"));
        p.hand.push(card(spell));
        let mut g = Game::new([p.clone(), Player::default()]);
        g.phase = Phase::Main1;
        if required == 2 {
            p.hand.push(card("Swamp"));
            g = Game::new([p.clone(), Player::default()]);
            g.phase = Phase::Main1;
        }
        assert!(g.cast_main(0, Target::None).is_err());
        assert!(g.player(One).battlefield.iter().all(|b| !b.tapped));
        p.hand.push(card("Greater Mossdog"));
        p.library = vec![card("Forest"); 10];
        let mut g = Game::new([p, Player::default()]);
        g.phase = Phase::Main1;
        if spell == "Thrill of Possibility" {
            g.active = Two;
        }
        g.cast_with_priority(One, CastFrom::Hand(0), Target::None, 0)
            .unwrap();
        assert!(g.player(One).hand.is_empty());
        assert_eq!(g.player(One).graveyard.len(), required);
        g.resolve_top().unwrap();
        assert!(
            g.player(One)
                .hand
                .iter()
                .any(|c| c.name == "Greater Mossdog")
        );
        assert_eq!(g.player(One).hand.len(), required + 1);
        // The first draw milled exactly three. Every other draw took a single card.
        assert_eq!(g.player(One).library.len(), 10 - 3 - required);
    }
}

#[test]
fn each_bloodghast_landfall_trigger_tracks_one_graveyard_object() {
    use forge_native::game::{Phase, Seat::Two, card_identity::PlayerZone};
    let mut p = Player::default();
    p.graveyard = vec![card("Bloodghast"), card("Bloodghast")];
    p.hand.push(card("Swamp"));
    let mut q = Player::default();
    q.graveyard.push(card("Bloodghast"));
    let mut g = Game::new([p, q]);
    g.phase = Phase::Main1;
    g.play_land(0).unwrap();
    assert_eq!(g.stack_size(), 2);
    let mut declined = g.clone();
    declined.resolve_landfall_return(false).unwrap();
    declined.resolve_landfall_return(true).unwrap();
    assert_eq!(declined.player(One).graveyard.len(), 1);
    assert_eq!(declined.player(Two).graveyard.len(), 1);
    g.exile_from_graveyard(One, 1).unwrap();
    g.add_card_to_zone(One, PlayerZone::Graveyard, card("Bloodghast"));
    g.resolve_stack().unwrap();
    assert_eq!(g.player(One).graveyard.len(), 1);
    let returned = &g.player(One).battlefield[1];
    assert!(returned.summoning_sick);
    assert!(!returned.has_haste());
    g.set_life_total(Two, 10);
    assert!(g.player(One).battlefield[1].has_haste());
    g.set_life_total(Two, 11);
    assert!(!g.player(One).battlefield[1].has_haste());
}

fn body(
    g: &Game,
    seat: forge_native::game::Seat,
    name: &str,
) -> forge_native::game::depths::PermanentRef {
    forge_native::game::depths::PermanentRef {
        controller: seat,
        id: g
            .player(seat)
            .battlefield
            .iter()
            .find(|b| b.card.name == name)
            .unwrap()
            .id,
    }
}

#[test]
fn incarnations_grant_their_keyword_only_from_the_owners_graveyard_with_the_land_type() {
    use forge_native::game::{Seat::Two, card_identity::PlayerZone};
    for (name, land) in [
        ("Anger", "Volcanic Island"),
        ("Wonder", "Tundra"),
        ("Filth", "Underground Sea"),
        ("Brawn", "Taiga"),
        ("Valor", "Savannah"),
    ] {
        let grant = |g: &Game, who| {
            let b = &g.player(who).battlefield[0];
            let k = b.keywords();
            match name {
                "Anger" => b.has_haste(),
                "Wonder" => k.flying,
                "Filth" => k.landwalk != 0,
                "Brawn" => k.trample,
                "Valor" => k.first_strike,
                _ => unreachable!(),
            }
        };
        let mut p = Player::default();
        p.put_in_play(card("Grizzly Bears"));
        p.put_in_play(card(name));
        let mut q = Player::default();
        q.put_in_play(card("Grizzly Bears"));
        q.put_in_play(card(land));
        let mut g = Game::new([p, q]);
        g.add_card_to_zone(One, PlayerZone::Battlefield, card(land));
        assert!(!grant(&g, One), "{name} on the battlefield");
        g.destroy_permanent(body(&g, One, name), false).unwrap();
        assert!(grant(&g, One), "{name} in the graveyard");
        assert!(!grant(&g, Two));
        g.destroy_permanent(body(&g, One, land), false).unwrap();
        assert!(!grant(&g, One), "{name} without its land type");
        g.add_card_to_zone(One, PlayerZone::Battlefield, card(land));
        assert!(grant(&g, One));
        let mut copy = g.clone();
        copy.exile_from_graveyard(One, 0).unwrap();
        assert!(!grant(&copy, One));
        assert!(grant(&g, One));
    }
}

#[test]
fn anger_in_the_initial_graveyard_tracks_blood_moon_changing_the_mana_creatures_haste() {
    use forge_native::{game::card_identity::PlayerZone, mana::Color};
    let mut p = Player::default();
    p.graveyard.push(card("Anger"));
    p.put_in_play(card("Underground Sea"));
    let mut g = Game::new([p, Player::default()]);
    g.add_card_to_zone(One, PlayerZone::Hand, card("Llanowar Elves"));
    g.cast_without_paying(One, 0, Target::None).unwrap();
    g.resolve_top().unwrap();
    let id = body(&g, One, "Llanowar Elves").id;
    assert!(g.activate_mana(One, id, Color::Green, None).is_err());
    g.add_card_to_zone(One, PlayerZone::Battlefield, card("Blood Moon"));
    let mut removed = g.clone();
    removed
        .destroy_permanent(body(&removed, One, "Blood Moon"), false)
        .unwrap();
    assert!(removed.activate_mana(One, id, Color::Green, None).is_err());
    g.activate_mana(One, id, Color::Green, None).unwrap();
}

#[test]
fn rider_targets_on_entry_and_death_excluding_protection_and_rechecking_the_visit() {
    use forge_native::game::{CastFrom, Seat::Two, card_identity::PlayerZone};
    let mut p = Player::default();
    p.hand.push(card("Ashen Rider"));
    let mut q = Player::default();
    for n in ["White Knight", "Forest", "Island", "Island"] {
        q.put_in_play(card(n));
    }
    q.hand.push(card("Stifle"));
    let mut g = Game::new([p, q]);
    g.cast_without_paying(One, 0, Target::None).unwrap();
    g.resolve_top().unwrap();
    assert_eq!(g.stack_size(), 1);
    assert!(
        g.choose_triggered_exile_targets(&[body(&g, Two, "White Knight")])
            .is_err()
    );
    g.choose_triggered_exile_targets(&[body(&g, Two, "Forest")])
        .unwrap();
    let mut countered = g.clone();
    let id = countered.abilities_on_stack().last().unwrap().id;
    countered
        .cast_with_priority(Two, CastFrom::Hand(0), Target::Ability(id), 0)
        .unwrap();
    countered.resolve_top().unwrap();
    assert!(countered.player(Two).exile.is_empty());
    let mut changed = g.clone();
    changed
        .destroy_permanent(body(&changed, Two, "Forest"), false)
        .unwrap();
    changed.add_card_to_zone(Two, PlayerZone::Battlefield, card("Forest"));
    changed.resolve_top().unwrap();
    assert!(changed.player(Two).exile.is_empty());
    g.resolve_top().unwrap();
    assert_eq!(g.player(Two).exile[0].name, "Forest");
    let mut replaced = g.clone();
    replaced.add_card_to_zone(Two, PlayerZone::Battlefield, card("Leyline of the Void"));
    replaced
        .destroy_permanent(body(&replaced, One, "Ashen Rider"), false)
        .unwrap();
    assert_eq!(replaced.stack_size(), 0);
    assert_eq!(replaced.player(One).exile[0].name, "Ashen Rider");
    g.destroy_permanent(body(&g, One, "Ashen Rider"), false)
        .unwrap();
    assert_eq!(g.stack_size(), 1);
    g.choose_triggered_exile_targets(&[body(&g, Two, "Island")])
        .unwrap();
    g.resolve_top().unwrap();
    assert_eq!(g.player(Two).exile[1].name, "Island");
}

#[test]
fn rider_must_target_itself_if_it_is_the_only_legal_permanent() {
    let mut p = Player::default();
    p.hand.push(card("Ashen Rider"));
    let mut g = Game::new([p, Player::default()]);
    g.cast_without_paying(One, 0, Target::None).unwrap();
    g.resolve_top().unwrap();
    g.resolve_top().unwrap();
    assert_eq!(g.player(One).exile[0].name, "Ashen Rider");
    assert_eq!(g.stack_size(), 0);
}

#[test]
fn coliseum_requires_threshold_before_sacrifice_and_external_mana_and_loots_the_target() {
    use forge_native::game::{Seat::Two, card_identity::PlayerZone};
    let mut p = Player::default();
    p.put_in_play(card("Cephalid Coliseum"));
    p.graveyard = vec![card("Forest"); 6];
    let mut q = Player::default();
    q.library = vec![card("Mountain"), card("Island"), card("Forest")];
    q.hand.push(card("Grizzly Bears"));
    let mut g = Game::new([p, q]);
    let coliseum = body(&g, One, "Cephalid Coliseum").id;
    g.add_card_to_zone(One, PlayerZone::Battlefield, card("Island"));
    assert!(g.activate_draw_for(One, coliseum, Two).is_err());
    assert!(g.player(One).battlefield.iter().all(|b| !b.tapped));
    g.add_card_to_zone(One, PlayerZone::Graveyard, card("Forest"));
    let mut stranded = g.clone();
    stranded
        .destroy_permanent(body(&stranded, One, "Island"), false)
        .unwrap();
    assert!(stranded.activate_draw_for(One, coliseum, Two).is_err());
    g.activate_draw_for(One, coliseum, Two).unwrap();
    assert_eq!(
        g.player(One).graveyard.last().unwrap().name,
        "Cephalid Coliseum"
    );
    assert_eq!(g.player(Two).hand.len(), 1);
    assert!(
        g.resolve_top_choosing_discards(|_, _| vec![0, 0, 0])
            .is_err()
    );
    assert_eq!(g.stack_size(), 1);
    assert_eq!(g.player(Two).library.len(), 3);
    g.resolve_top_choosing_discards(|hand, n| {
        assert_eq!(n, 3);
        assert_eq!(
            hand.iter().map(|c| c.name).collect::<Vec<_>>(),
            ["Grizzly Bears", "Forest", "Island", "Mountain"]
        );
        vec![0, 1, 3]
    })
    .unwrap();
    assert_eq!(g.player(Two).hand[0].name, "Island");
    assert_eq!(g.player(Two).graveyard.len(), 3);
    assert!(g.player(One).hand.is_empty());
}

#[test]
fn pain_mana_resolves_immediately_for_explicit_activations_and_spell_payments() {
    use forge_native::{game::Seat::Two, mana::Color};
    for (land, color, damage, spell) in [
        ("Cephalid Coliseum", Color::Blue, 1, "Opt"),
        ("Ancient Tomb", Color::Colorless, 2, "Mind Stone"),
        ("Battlefield Forge", Color::Red, 1, "Shock"),
    ] {
        let mut p = Player::default();
        p.put_in_play(card(land));
        p.hand.push(card(spell));
        p.life = 1;
        p.library.push(card("Island"));
        let mut g = Game::new([p, Player::default()]);
        let mut direct = g.clone();
        direct
            .activate_mana(One, body(&g, One, land).id, color, None)
            .unwrap();
        assert_eq!(direct.player(One).life, 1 - damage, "{land}");
        assert_eq!(direct.stack_size(), 0);
        g.phase = forge_native::game::Phase::Main1;
        g.cast_main(
            0,
            if spell == "Shock" {
                Target::Player(Two)
            } else {
                Target::None
            },
        )
        .unwrap();
        assert_eq!(g.player(One).life, 1 - damage, "{land} during payment");
    }
}

#[test]
fn coliseum_mana_damage_uses_prevention_and_replacement_effects_during_payment() {
    use forge_native::mana::Color;
    for explicit in [false, true] {
        for shield in [false, true] {
            let mut p = Player::default();
            p.put_in_play(card("Cephalid Coliseum"));
            p.put_in_play(card(if shield {
                "Samite Healer"
            } else {
                "Furnace of Rath"
            }));
            p.hand.push(card("Opt"));
            let mut g = Game::new([p, Player::default()]);
            g.phase = forge_native::game::Phase::Main1;
            if shield {
                let healer = body(&g, One, "Samite Healer").id;
                g.activate_prevention(One, healer, Target::Player(One))
                    .unwrap();
                g.resolve_top().unwrap();
            }
            if explicit {
                g.activate_mana(
                    One,
                    body(&g, One, "Cephalid Coliseum").id,
                    Color::Blue,
                    None,
                )
                .unwrap();
            } else {
                g.cast_main(0, Target::None).unwrap();
            }
            assert_eq!(g.player(One).life, if shield { 20 } else { 18 });
        }
    }
    let mut p = Player::default();
    p.put_in_play(card("Battlefield Forge"));
    let mut g = Game::new([p, Player::default()]);
    g.activate_mana(
        One,
        body(&g, One, "Battlefield Forge").id,
        Color::Colorless,
        None,
    )
    .unwrap();
    assert_eq!(g.player(One).life, 20);
}

#[test]
fn protection_in_response_stops_a_targeted_coliseum_draw_after_the_cost_is_paid() {
    use forge_native::game::{CastFrom, Seat::Two};
    let mut p = Player::default();
    p.put_in_play(card("Cephalid Coliseum"));
    p.put_in_play(card("Island"));
    p.graveyard = vec![card("Forest"); 7];
    let mut q = Player::default();
    for _ in 0..3 {
        q.put_in_play(card("Plains"));
    }
    q.hand.push(card("Teferi's Protection"));
    q.library = vec![card("Plains"); 4];
    let mut g = Game::new([p, q]);
    g.activate_draw_for(One, body(&g, One, "Cephalid Coliseum").id, Two)
        .unwrap();
    g.cast_with_priority(Two, CastFrom::Hand(0), Target::None, 0)
        .unwrap();
    g.resolve_stack().unwrap();
    assert_eq!(g.player(Two).library.len(), 4);
    assert!(g.player(Two).hand.is_empty());
    assert_eq!(g.player(One).graveyard.len(), 8);
}
