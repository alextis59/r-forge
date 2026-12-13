use forge_native::{
    catalog::Catalog,
    duel::{AiPolicy, main_phase_with_limit, parse_card},
    game::{
        Card, Destination, Game, Outcome, Phase, Player, Seat,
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
fn board(mine: &str, theirs: &str, life: i32) -> Game<'static> {
    let mut p = Player::default();
    p.hand.push(card("Reanimate"));
    p.put_in_play(card("Swamp"));
    p.life = life;
    p.graveyard.push(card(mine));
    let mut q = Player::default();
    q.graveyard.push(card(theirs));
    let mut g = Game::new([p, q]);
    g.phase = Phase::Main1;
    g
}
fn target(g: &Game, owner: Seat) -> Target {
    Target::Graveyard {
        owner,
        first: g.player(owner).graveyard[0].graveyard_id.unwrap(),
        second: None,
    }
}
#[test]
fn opposing_graveyards_can_use_the_same_id_without_changing_ownership() {
    let mut g = board("Typhoid Rats", "Serra Angel", 20);
    assert_eq!(
        g.player(One).graveyard[0].graveyard_id,
        g.player(Two).graveyard[0].graveyard_id
    );
    g.cast_main(0, target(&g, Two)).unwrap();
    g.resolve_top().unwrap();
    assert_eq!(g.player(One).life, 15);
    let b = g.player(One).battlefield.last().unwrap();
    assert_eq!(b.card.name, "Serra Angel");
    assert!(b.summoning_sick);
    let id = b.id;
    assert!(g.player(Two).graveyard.is_empty());
    g.move_from_battlefield(One, id, Destination::Hand).unwrap();
    assert_eq!(g.player(Two).hand[0].name, "Serra Angel");
    assert_eq!(g.player(One).graveyard[0].name, "Typhoid Rats");
}
#[test]
fn exiled_target_does_not_cost_life_and_cannot_be_replaced_by_a_different_card() {
    let mut g = board("Serra Angel", "Typhoid Rats", 20);
    g.cast_main(0, target(&g, One)).unwrap();
    g.exile_from_graveyard(One, 0).unwrap();
    g.resolve_top().unwrap();
    assert_eq!(g.player(One).life, 20);
    assert_eq!(g.player(One).battlefield.len(), 1);
    assert_eq!(g.player(One).graveyard.last().unwrap().name, "Reanimate");
}
#[test]
fn payment_is_life_loss_on_resolution_and_the_returned_creature_can_prevent_defeat() {
    let mut g = board("Platinum Angel", "Serra Angel", 1);
    g.cast_main(0, target(&g, One)).unwrap();
    assert_eq!(g.player(One).life, 1);
    g.resolve_top().unwrap();
    assert_eq!(g.player(One).life, -6);
    assert_eq!(g.outcome, Outcome::InProgress);
    let id = g.player(One).battlefield.last().unwrap().id;
    g.move_from_battlefield(One, id, Destination::Exile)
        .unwrap();
    assert_eq!(g.outcome, Outcome::Win(Two));
}
#[test]
fn normal_ai_selects_an_opposing_creature_when_it_can_survive_the_life_loss() {
    let mut g = board("Typhoid Rats", "Serra Angel", 20);
    main_phase_with_limit(&mut g, AiPolicy::default(), 2).unwrap();
    assert_eq!(
        g.player(One).battlefield.last().unwrap().card.name,
        "Serra Angel"
    );
    let mut low = board("Typhoid Rats", "Serra Angel", 2);
    main_phase_with_limit(&mut low, AiPolicy::default(), 2).unwrap();
    assert_eq!(
        low.player(One).battlefield.last().unwrap().card.name,
        "Typhoid Rats"
    );
    assert_eq!(low.player(One).life, 1);
}

#[test]
fn mirror_gallery_allows_both_controllers_to_keep_legends_and_removal_restores_the_rule() {
    let mut p = Player::default();
    let mut q = Player::default();
    for side in [&mut p, &mut q] {
        for _ in 0..2 {
            side.put_in_play(card("Griselbrand"));
        }
    }
    q.put_in_play(card("Mirror Gallery"));
    let mut g = Game::new([p, q]);
    assert_eq!(g.player(One).battlefield.len(), 2);
    assert_eq!(g.player(Two).battlefield.len(), 3);
    let gallery = g.player(Two).battlefield.last().unwrap().id;
    g.move_from_battlefield(Two, gallery, Destination::Exile)
        .unwrap();
    for side in [One, Two] {
        assert_eq!(g.player(side).battlefield.len(), 1);
        assert_eq!(g.player(side).graveyard[0].name, "Griselbrand");
    }
}

#[test]
fn thoughtseize_makes_the_casters_choice_after_responses_and_reveals_the_remaining_hand() {
    let mut p = Player::default();
    p.hand.push(card("Thoughtseize"));
    p.put_in_play(card("Swamp"));
    let mut q = Player::default();
    q.hand
        .extend(["Island", "Serra Angel", "Grizzly Bears"].map(card));
    let mut g = Game::new([p, q]);
    g.phase = Phase::Main1;
    g.cast_main(0, Two).unwrap();
    assert_eq!(g.player(One).life, 20);
    assert!(g.resolve_revealed_discard(Some(0)).is_err());
    assert!(g.resolve_revealed_discard(None).is_err());
    assert_eq!(g.stack_size(), 1);
    g.resolve_revealed_discard(Some(1)).unwrap();
    assert_eq!(g.player(One).life, 18);
    assert_eq!(g.player(Two).graveyard[0].name, "Serra Angel");
    assert!(
        g.player(Two)
            .hand
            .iter()
            .all(|c| c.seen_in_hand_by == Some((One, g.turn)))
    );
}
#[test]
fn empty_or_ineligible_hands_still_cost_thoughtseizes_caster_life() {
    let mut p = Player::default();
    p.hand.push(card("Thoughtseize"));
    p.put_in_play(card("Swamp"));
    let mut q = Player::default();
    q.hand.push(card("Forest"));
    let mut g = Game::new([p, q]);
    g.phase = Phase::Main1;
    g.cast_main(0, Two).unwrap();
    g.resolve_revealed_discard(None).unwrap();
    assert_eq!(g.player(One).life, 18);
    assert!(g.player(Two).graveyard.is_empty());
    assert_eq!(g.player(Two).hand[0].seen_in_hand_by, Some((One, g.turn)));
}
#[test]
fn duress_cannot_target_its_controller_and_inquisition_respects_printed_mana_value() {
    for (name, invalid, valid) in [
        ("Duress", 1, 2),
        ("Inquisition of Kozilek", 1, 2),
        ("Despise", 2, 1),
        ("Ostracize", 2, 1),
        ("Divest", 2, 1),
    ] {
        let mut p = Player::default();
        p.put_in_play(card("Swamp"));
        p.hand.push(card(name));
        let mut q = Player::default();
        q.hand.extend(["Forest", "Serra Angel", "Murder"].map(card));
        let mut g = Game::new([p, q]);
        g.phase = Phase::Main1;
        if matches!(name, "Duress" | "Despise" | "Ostracize") {
            assert!(g.cast_main(0, One).is_err());
            assert!(!g.player(One).battlefield[0].tapped);
        }
        g.cast_main(0, Two).unwrap();
        assert!(g.resolve_revealed_discard(Some(invalid)).is_err());
        g.resolve_revealed_discard(Some(valid)).unwrap();
        assert_eq!(g.player(Two).graveyard.len(), 1);
    }
}
#[test]
fn self_targeted_thoughtseize_can_set_up_and_resolve_reanimate_in_one_main_phase() {
    let mut p = Player::default();
    p.hand
        .extend(["Thoughtseize", "Griselbrand", "Reanimate"].map(card));
    p.put_in_play(card("Swamp"));
    p.put_in_play(card("Swamp"));
    p.library = vec![card("Reanimate"); 4];
    p.library.extend(vec![card("Griselbrand"); 4]);
    p.library.extend(vec![card("Faithless Looting"); 4]);
    p.deck_plan = forge_native::deck_plan::DeckPlan::read(
        p.library.iter().chain(&p.hand),
        forge_native::deck_plan::Setting::Auto,
    );
    let mut g = Game::new([p, Player::default()]);
    g.phase = Phase::Main1;
    main_phase_with_limit(&mut g, AiPolicy::default(), 5).unwrap();
    assert!(
        g.player(One)
            .battlefield
            .iter()
            .any(|b| b.card.name == "Griselbrand")
    );
    assert_eq!(g.player(One).life, 10);
}

#[test]
fn entomb_must_find_a_card_and_narcomoeba_triggers_when_searched_into_a_graveyard() {
    use forge_native::game::LibraryGraveyardAction;
    let mut p = Player::default();
    p.hand.push(card("Entomb"));
    p.put_in_play(card("Swamp"));
    p.library.extend(["Narcomoeba", "Swamp"].map(card));
    let mut g = Game::new([p, Player::default()]);
    g.phase = Phase::Main1;
    g.cast_main(0, Target::None).unwrap();
    assert!(g.resolve_graveyard_search(None).is_err());
    assert!(g.resolve_graveyard_search(Some(2)).is_err());
    g.resolve_graveyard_search(Some(1)).unwrap();
    assert_eq!(g.stack_size(), 1);
    assert_eq!(
        g.player(One).graveyard[0].library_graveyard_action,
        Some(LibraryGraveyardAction::Search)
    );
    g.resolve_top().unwrap();
    assert_eq!(
        g.player(One).battlefield.last().unwrap().card.name,
        "Narcomoeba"
    );
}
#[test]
fn exhume_chooses_only_at_resolution_even_if_creatures_were_exiled_in_response() {
    let mut p = Player::default();
    let mut q = Player::default();
    p.hand.push(card("Exhume"));
    for _ in 0..2 {
        p.put_in_play(card("Swamp"));
    }
    p.graveyard
        .extend(["Serra Angel", "Grizzly Bears"].map(card));
    q.graveyard
        .extend(["Grizzly Bears", "Lone Missionary"].map(card));
    let mut g = Game::new([p, q]);
    g.phase = Phase::Main1;
    g.cast_main(0, Target::None).unwrap();
    let old = g.player(One).graveyard[0].graveyard_id;
    let second = g.player(Two).graveyard[1].graveyard_id;
    g.exile_from_graveyard(One, 0).unwrap();
    assert!(g.resolve_exhume([old, second]).is_err());
    assert!(g.resolve_exhume([None, second]).is_err());
    g.resolve_exhume([g.player(One).graveyard[0].graveyard_id, second])
        .unwrap();
    assert_eq!(
        g.player(One).battlefield.last().unwrap().card.name,
        "Grizzly Bears"
    );
    assert_eq!(
        g.player(Two).battlefield.last().unwrap().card.name,
        "Lone Missionary"
    );
    assert_eq!(g.player(Two).life, 20);
    g.resolve_top().unwrap();
    assert_eq!(g.player(Two).life, 24);
}

#[test]
fn show_and_tell_accepts_optional_hidden_choices_and_omniscience_casts_from_hand() {
    use forge_native::game::SpellMana;
    let mut p = Player::default();
    let mut q = Player::default();
    for _ in 0..3 {
        p.put_in_play(card("Island"));
    }
    p.hand
        .extend(["Show and Tell", "Omniscience", "Serra Angel", "Living End"].map(card));
    q.hand.extend(["Forest", "Counterspell"].map(card));
    let mut g = Game::new([p, q]);
    g.phase = Phase::Main1;
    g.cast_main(0, Target::None).unwrap();
    assert!(g.resolve_show_and_tell([Some(0), Some(1)]).is_err());
    g.resolve_show_and_tell([Some(0), None]).unwrap();
    assert!(g.player(Two).battlefield.is_empty());
    assert!(
        g.cast_hand_with_mana(One, 0, Target::None, 0, SpellMana::Printed)
            .is_err()
    );
    g.cast_main(0, Target::None).unwrap();
    g.resolve_top().unwrap();
    assert_eq!(
        g.player(One).battlefield.last().unwrap().card.name,
        "Serra Angel"
    );
    g.cast_main(0, Target::None).unwrap();
    g.resolve_top().unwrap();
    assert_eq!(g.storm_count(), 3);
    assert!(
        g.player(One)
            .graveyard
            .iter()
            .any(|c| c.name == "Serra Angel")
    );
}
#[test]
fn omniscience_pays_additional_costs_and_distinguishes_paid_and_unpaid_spells_for_void_mirror() {
    use forge_native::game::SpellMana;
    let mut p = Player::default();
    let mut q = Player::default();
    p.put_in_play(card("Omniscience"));
    p.put_in_play(card("Mountain"));
    p.hand
        .extend(["Lightning Bolt", "Lightning Bolt", "Crop Rotation"].map(card));
    q.put_in_play(card("Void Mirror"));
    let mut g = Game::new([p, q]);
    g.phase = Phase::Main1;
    g.cast_hand_with_mana(One, 0, Two.into(), 0, SpellMana::WithoutMana)
        .unwrap();
    assert_eq!(g.stack_size(), 2);
    g.resolve_top().unwrap();
    assert_eq!(g.stack_size(), 0);
    g.cast_main(0, Two).unwrap();
    assert_eq!(g.stack_size(), 1);
    g.resolve_top().unwrap();
    assert_eq!(g.player(Two).life, 17);
    g.cast_main(0, Target::None).unwrap();
    assert!(!g.player(One).battlefield.iter().any(|b| b.card.is_land()));
    assert_eq!(g.stack_size(), 2);
}

#[test]
fn mass_returns_respect_ownership_card_types_and_tapped_entry() {
    let mut p = Player::default();
    let mut q = Player::default();
    p.hand.extend(
        [
            "Brilliant Restoration",
            "Open the Vaults",
            "Splendid Reclamation",
            "Rise of the Dark Realms",
        ]
        .map(card),
    );
    p.graveyard.extend(
        [
            "Solemnity",
            "Aether Vial",
            "Glacial Fortress",
            "Forest",
            "Grizzly Bears",
            "Shock",
        ]
        .map(card),
    );
    q.graveyard
        .extend(["Mirror Gallery", "Plains", "Serra Angel"].map(card));
    let mut g = Game::new([p, q]);
    g.phase = Phase::Main1;
    let resolve = |g: &mut Game| {
        g.cast_without_paying(One, 0, Target::None).unwrap();
        g.resolve_top().unwrap();
    };
    resolve(&mut g);
    assert_eq!(g.player(One).battlefield.len(), 2);
    assert!(g.player(Two).battlefield.is_empty());
    resolve(&mut g);
    assert_eq!(g.player(Two).battlefield[0].card.name, "Mirror Gallery");
    resolve(&mut g);
    assert!(
        g.player(One)
            .battlefield
            .iter()
            .filter(|b| b.card.is_land())
            .all(|b| b.tapped)
    );
    assert!(g.player(Two).graveyard.iter().any(|c| c.name == "Plains"));
    resolve(&mut g);
    let angel = g
        .player(One)
        .battlefield
        .iter()
        .find(|b| b.card.name == "Serra Angel")
        .unwrap();
    g.move_from_battlefield(One, angel.id, Destination::Hand)
        .unwrap();
    assert_eq!(g.player(Two).hand[0].name, "Serra Angel");
    assert_eq!(g.player(One).graveyard[0].name, "Shock");
}

#[test]
fn existing_solemnity_prevents_entry_poison_and_proliferation_but_allows_suspend() {
    let mut p = Player::default();
    let mut q = Player::default();
    for _ in 0..4 {
        p.put_in_play(card("Swamp"));
    }
    p.hand.extend(
        [
            "Living End",
            "Prologue to Phyresis",
            "Contentious Plan",
            "Dark Depths",
        ]
        .map(card),
    );
    p.library.extend(["Island", "Island"].map(card));
    p.energy = 1;
    q.put_in_play(card("Solemnity"));
    q.poison = 1;
    let mut g = Game::new([p, q]);
    g.phase = Phase::Main1;
    g.suspend(One, 0).unwrap();
    assert_eq!(g.player(One).exile[0].time_counters, 3);
    for _ in 0..2 {
        g.cast_without_paying(One, 0, Target::None).unwrap();
        g.resolve_stack().unwrap();
    }
    assert_eq!((g.player(One).energy, g.player(Two).poison), (1, 1));
    g.play_land(0).unwrap();
    assert_eq!(g.player(One).battlefield.last().unwrap().ice_counters, 0);
    assert_eq!(g.stack_size(), 1);
    g.resolve_stack().unwrap();
    assert_eq!(
        g.player(One).battlefield.last().unwrap().card.name,
        "Marit Lage"
    );
}

#[test]
fn check_land_sees_an_existing_plains_or_island_controlled_by_its_owner() {
    for (land, seat, tapped) in [
        ("Island", One, false),
        ("Plains", One, false),
        ("Forest", One, true),
        ("Island", Two, true),
    ] {
        let mut sides = [Player::default(), Player::default()];
        sides[seat as usize].put_in_play(card(land));
        sides[0].hand.push(card("Glacial Fortress"));
        let mut g = Game::new(sides);
        g.phase = Phase::Main1;
        g.play_land(0).unwrap();
        assert_eq!(g.player(One).battlefield.last().unwrap().tapped, tapped);
    }
}

#[test]
fn intuition_checks_both_players_choices_before_moving_physical_cards() {
    let mut p = Player::default();
    p.library
        .extend(["Narcomoeba", "Island", "Solemnity", "Replenish"].map(card));
    p.hand.push(card("Intuition"));
    let mut g = Game::new([p, Player::default()]);
    g.phase = Phase::Main1;
    assert!(g.cast_without_paying(One, 0, Target::Player(One)).is_err());
    g.cast_without_paying(One, 0, Target::Player(Two)).unwrap();
    for (pile, hand) in [
        (&[3, 3, 1][..], Some(0)),
        (&[0, 1][..], Some(0)),
        (&[0, 1, 2][..], None),
        (&[0, 1, 2][..], Some(3)),
        (&[0, 1, 4][..], Some(2)),
    ] {
        assert!(g.resolve_library_tutor(pile, hand).is_err());
        assert_eq!(g.player(One).library.len(), 4);
        assert_eq!(g.stack_size(), 1);
    }
    g.resolve_library_tutor(&[3, 0, 1], Some(1)).unwrap();
    assert_eq!(g.player(One).hand[0].name, "Replenish");
    assert_eq!(g.player(One).library[0].name, "Island");
    assert!(
        g.player(One)
            .graveyard
            .iter()
            .any(|c| c.name == "Solemnity")
    );
    assert_eq!(g.stack_size(), 1);
    g.resolve_top().unwrap();
    assert_eq!(g.player(One).battlefield[0].card.name, "Narcomoeba");
}

#[test]
fn tutors_search_to_hand_even_when_the_library_is_short() {
    for name in ["Intuition", "Diabolic Tutor", "Demonic Tutor"] {
        for count in 0..=2 {
            let mut p = Player::default();
            p.hand.push(card(name));
            p.library.extend(
                ["Forest", "Grizzly Bears"]
                    .into_iter()
                    .take(count)
                    .map(card),
            );
            let mut g = Game::new([p, Player::default()]);
            g.phase = Phase::Main1;
            g.cast_without_paying(
                One,
                0,
                if name == "Intuition" {
                    Target::Player(Two)
                } else {
                    Target::None
                },
            )
            .unwrap();
            g.resolve_stack().unwrap();
            assert_eq!(g.player(One).hand.len(), usize::from(count > 0));
            assert_eq!(
                g.player(One).library.len(),
                if name == "Intuition" {
                    0
                } else {
                    count.saturating_sub(1)
                }
            );
        }
    }
}
