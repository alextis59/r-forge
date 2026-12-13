use forge_native::{
    catalog::Catalog,
    duel::parse_card,
    game::{
        Card, CastFrom, Game, Phase, Player, Seat,
        Seat::{One, Two},
        Target,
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

fn player(board: &[&str], hand: &[&str]) -> Player<'static> {
    let mut p = Player::default();
    for name in board {
        p.put_in_play(card(name));
    }
    p.hand = hand.iter().map(|name| card(name)).collect();
    p
}

fn game(p: Player<'static>, q: Player<'static>) -> Game<'static> {
    let mut g = Game::new([p, q]);
    g.phase = Phase::Main1;
    g
}

fn creature(g: &Game, seat: Seat, i: usize) -> Target {
    Target::Creature {
        controller: seat,
        id: g.player(seat).battlefield[i].id,
    }
}

fn names<'a>(cards: &[Card<'a>]) -> Vec<&'a str> {
    cards.iter().map(|c| c.name).collect()
}

#[test]
fn bitter_triumph_offers_both_payments_for_a_planeswalker_and_commits_only_one() {
    use forge_native::game::SpellMana;
    let g = game(
        player(&["Swamp", "Swamp"], &["Forest", "Bitter Triumph"]),
        player(&["Ajani, Mentor of Heroes", "Sol Ring"], &[]),
    );
    let from = CastFrom::Hand(1);
    let walker = creature(&g, Two, 0);
    for (option, indices, target) in [
        (0, Some(&[0][..]), walker),
        (1, Some(&[1][..]), walker),
        (1, Some(&[][..]), walker),
        (2, None, walker),
        (0, None, creature(&g, Two, 1)),
    ] {
        let mut branch = g.clone();
        assert!(
            branch
                .cast_with_additional_cost(One, from, target, SpellMana::Printed, option, indices)
                .is_err()
        );
        assert_eq!(
            names(&branch.player(One).hand),
            ["Forest", "Bitter Triumph"]
        );
        assert_eq!(branch.player(One).life, 20);
        assert!(branch.player(One).battlefield.iter().all(|b| !b.tapped));
        assert_eq!(branch.stack_size(), 0);
    }
    for option in [0, 1] {
        let mut branch = g.clone();
        branch
            .cast_with_additional_cost(One, from, walker, SpellMana::Printed, option, None)
            .unwrap();
        assert_eq!(branch.player(One).life, if option == 0 { 17 } else { 20 });
        assert_eq!(branch.player(One).hand.len(), usize::from(option == 0));
        branch.resolve_stack().unwrap();
        assert_eq!(
            names(&branch.player(Two).graveyard),
            ["Ajani, Mentor of Heroes"]
        );
    }
}

#[test]
fn life_is_reserved_across_mana_activations_and_free_casts_still_require_a_payment() {
    use forge_native::game::SpellMana;
    let mut p = player(
        &["Forest", "Mana Confluence"],
        &["Bitter Triumph", "Island"],
    );
    p.life = 3;
    let mut g = game(p, player(&["Grizzly Bears"], &[]));
    let target = creature(&g, Two, 0);
    assert!(
        g.cast_with_additional_cost(One, CastFrom::Hand(0), target, SpellMana::Printed, 0, None)
            .is_err()
    );
    assert!(g.player(One).battlefield.iter().all(|b| !b.tapped));
    g.try_ai_cast(CastFrom::Hand(0), |_| target).unwrap();
    assert_eq!(g.player(One).life, 2);
    assert_eq!(names(&g.player(One).graveyard), ["Island"]);

    let mut free = game(
        player(&["Omniscience", "Platinum Emperion"], &["Bitter Triumph"]),
        player(&["Grizzly Bears"], &[]),
    );
    let target = creature(&free, Two, 0);
    assert!(free.cast_from(CastFrom::Hand(0), target).is_err());
    assert!(free.cast_without_paying(One, 0, target).is_err());
    free.add_card_to_zone(
        One,
        forge_native::game::card_identity::PlayerZone::Hand,
        card("Mountain"),
    );
    free.cast_from_with_mana(One, CastFrom::Hand(0), target, 0, SpellMana::WithoutMana)
        .unwrap();
    assert_eq!(names(&free.player(One).graveyard), ["Mountain"]);
    assert_eq!(free.player(One).life, 20);
}

#[test]
fn lightning_axe_can_pay_five_extra_mana_or_discard_and_its_copy_pays_neither() {
    use forge_native::game::SpellMana;
    let g = game(
        player(&["Mountain"; 6], &["Lightning Axe", "Forest"]),
        player(
            &["Island", "Island", "Air Elemental", "Hill Giant"],
            &["Twincast"],
        ),
    );
    for option in [0, 1] {
        let mut branch = g.clone();
        let original = creature(&branch, Two, 2);
        let second = creature(&branch, Two, 3);
        branch
            .cast_with_additional_cost(
                One,
                CastFrom::Hand(0),
                original,
                SpellMana::Auto,
                option,
                None,
            )
            .unwrap();
        assert_eq!(
            branch
                .player(One)
                .battlefield
                .iter()
                .filter(|b| b.tapped)
                .count(),
            if option == 0 { 1 } else { 6 }
        );
        assert_eq!(branch.player(One).hand.len(), option);
        branch
            .cast_with_priority(
                Two,
                CastFrom::Hand(0),
                Target::Spell(branch.top_spell_id().unwrap()),
                0,
            )
            .unwrap();
        branch.resolve_copy_spell(second).unwrap();
        branch.resolve_stack().unwrap();
        assert!(
            branch
                .player(Two)
                .battlefield
                .iter()
                .all(|b| b.card.is_land())
        );
    }
}

#[test]
fn bitter_triumph_ai_preserves_four_life_and_the_player_can_spend_their_last_three() {
    use forge_native::game::{Outcome, SpellMana};
    for (life, expected) in [(6, 6), (7, 4)] {
        let mut p = player(&["Swamp"; 2], &["Bitter Triumph", "Forest"]);
        p.life = life;
        let mut g = game(p, player(&["Hill Giant"], &[]));
        let target = creature(&g, Two, 0);
        g.try_ai_cast(CastFrom::Hand(0), |_| target).unwrap();
        assert_eq!(g.player(One).life, expected);
        assert_eq!(g.player(One).hand.is_empty(), life == 6);
    }
    let mut p = player(&["Swamp"; 2], &["Bitter Triumph"]);
    p.life = 3;
    let mut g = game(p, player(&["Hill Giant"], &[]));
    g.cast_with_additional_cost(
        One,
        CastFrom::Hand(0),
        creature(&g, Two, 0),
        SpellMana::Printed,
        0,
        None,
    )
    .unwrap();
    assert_eq!(g.outcome, Outcome::Win(Two));
    assert_eq!(g.player(Two).battlefield[0].card.name, "Hill Giant");
}

#[test]
fn betrayal_requires_an_opposing_creature_and_can_exile_one_with_shroud() {
    let p = player(
        &["Swamp", "Swamp", "Grizzly Bears"],
        &["Strategic Betrayal"],
    );
    let mut q = player(&["Wall of Denial", "Island", "Air Elemental"], &[]);
    q.graveyard.push(card("Plains"));
    let mut g = game(p, q);
    g.cast_from(CastFrom::Hand(0), Target::Player(Two)).unwrap();
    let shrouded = g.player(Two).battlefield[0].id;
    assert!(g.player(Two).battlefield[0].keywords().shroud);
    for invalid in [
        None,
        Some(PermanentRef {
            controller: One,
            id: g.player(One).battlefield[2].id,
        }),
        Some(PermanentRef {
            controller: Two,
            id: g.player(Two).battlefield[1].id,
        }),
    ] {
        assert!(g.resolve_exiling_creature_and_graveyard(invalid).is_err());
        assert_eq!(g.stack_size(), 1);
        assert_eq!(names(&g.player(Two).graveyard), ["Plains"]);
        assert!(g.player(Two).exile.is_empty());
    }
    g.resolve_exiling_creature_and_graveyard(Some(PermanentRef {
        controller: Two,
        id: shrouded,
    }))
    .unwrap();
    let mut exiled = names(&g.player(Two).exile);
    exiled.sort();
    assert_eq!(exiled, ["Plains", "Wall of Denial"]);
    assert!(
        g.player(Two)
            .battlefield
            .iter()
            .any(|b| b.card.name == "Air Elemental")
    );
}

#[test]
fn blight_reserves_its_creature_against_sacrifice_for_mana() {
    let mut g = game(
        player(&["Blood Pet"], &["Requiting Hex"]),
        player(&["Grizzly Bears"], &[]),
    );
    let pet = g.player(One).battlefield[0].id;
    let target = creature(&g, Two, 0);
    assert!(
        g.cast_blighting(One, CastFrom::Hand(0), target, pet)
            .is_err()
    );
    assert_eq!(g.stack_size(), 0);
    assert_eq!(g.player(One).battlefield[0].minus_one_counters, 0);
    assert_eq!(names(&g.player(One).hand), ["Requiting Hex"]);
    g.cast_from(CastFrom::Hand(0), target).unwrap();
    g.resolve_stack().unwrap();
    assert!(g.player(One).battlefield.is_empty());
    assert_eq!(g.player(One).life, 20);
}

#[test]
fn twincast_copies_the_blight_payment_and_gives_life_to_the_copys_controller() {
    let p = player(&["Swamp", "Grizzly Bears"], &["Requiting Hex"]);
    let q = player(
        &["Island", "Island", "Runeclaw Bear", "Grizzly Bears"],
        &["Twincast"],
    );
    let mut g = game(p, q);
    let body = g.player(One).battlefield[1].id;
    let original = creature(&g, Two, 2);
    let other = creature(&g, Two, 3);
    g.cast_blighting(One, CastFrom::Hand(0), original, body)
        .unwrap();
    g.cast_with_priority(
        Two,
        CastFrom::Hand(0),
        Target::Spell(g.top_spell_id().unwrap()),
        0,
    )
    .unwrap();
    g.resolve_copy_spell(other).unwrap();
    g.resolve_stack().unwrap();
    assert_eq!((g.player(One).life, g.player(Two).life), (22, 22));
    assert_eq!(g.player(One).battlefield[1].minus_one_counters, 1);
    assert_eq!(names(&g.player(One).graveyard), ["Requiting Hex"]);
    let mut yard = names(&g.player(Two).graveyard);
    yard.sort();
    assert_eq!(yard, ["Grizzly Bears", "Runeclaw Bear", "Twincast"]);
}

#[test]
fn winternight_allows_either_discard_payment_and_invalid_choices_roll_back_the_draws() {
    let mut p = player(&["Island"; 3], &["Winternight Stories"]);
    p.library = vec![card("Island"), card("Forest"), card("Grizzly Bears")];
    let mut g = game(p, Player::default());
    g.cast_from(CastFrom::Hand(0), Target::None).unwrap();
    for bad in [vec![], vec![1], vec![3], vec![0, 0], vec![0, 1, 2]] {
        assert!(g.resolve_top_choosing_discards(|_, _| bad.clone()).is_err());
        assert!(g.player(One).hand.is_empty());
        assert_eq!(g.player(One).library.len(), 3);
        assert_eq!(g.stack_size(), 1);
    }
    for (chosen, kept) in [
        (vec![0], vec!["Forest", "Island"]),
        (vec![1, 2], vec!["Grizzly Bears"]),
        (vec![0, 2], vec!["Forest"]),
    ] {
        let mut branch = g.clone();
        branch
            .resolve_top_choosing_discards(|hand, n| {
                assert_eq!(names(hand), ["Grizzly Bears", "Forest", "Island"]);
                assert_eq!(n, 2);
                chosen.clone()
            })
            .unwrap();
        assert_eq!(names(&branch.player(One).hand), kept);
    }
}

#[test]
fn harmonized_winternight_exiles_itself_and_ai_discards_the_cheapest_creature() {
    let mut p = player(&["Island", "Air Elemental"], &[]);
    p.graveyard.push(card("Winternight Stories"));
    p.library = vec![card("Forest"), card("Hill Giant"), card("Grizzly Bears")];
    let mut g = game(p, Player::default());
    let id = g.player(One).graveyard[0].graveyard_id.unwrap();
    let creature = g.player(One).battlefield[1].id;
    let source = g.graveyard_casts_for(One,One,id)
        .find(|s| matches!(s,CastFrom::CreatureGraveyard {cost,..} if cost.creature()==Some(creature))).unwrap();
    g.cast_from(source, Target::None).unwrap();
    assert!(g.player(One).battlefield.iter().all(|b| b.tapped));
    g.resolve_stack().unwrap();
    assert_eq!(names(&g.player(One).graveyard), ["Grizzly Bears"]);
    assert_eq!(names(&g.player(One).hand), ["Hill Giant", "Forest"]);
    assert_eq!(names(&g.player(One).exile), ["Winternight Stories"]);
}

#[test]
fn deceit_checks_the_actual_blue_and_black_mana_for_printed_and_evoke_costs() {
    use forge_native::{game::SpellMana, mana::Color};

    for (blue, black, other, evoke) in [
        (2, 0, 0, true),
        (0, 2, 0, true),
        (1, 1, 0, true),
        (2, 0, 4, false),
        (0, 2, 4, false),
        (1, 1, 4, false),
        (2, 2, 2, false),
        (3, 3, 0, false),
    ] {
        let lands: Vec<_> = [("Island", blue), ("Swamp", black), ("Wastes", other)]
            .into_iter()
            .flat_map(|(name, n)| std::iter::repeat_n(name, n))
            .collect();
        let mut g = game(
            player(&lands, &["Deceit"]),
            player(&["Grizzly Bears"], &["Forest", "Air Elemental"]),
        );
        let payment = if evoke {
            SpellMana::Evoke(None)
        } else {
            SpellMana::Printed
        };
        g.cast_hand_with_mana(One, 0, Target::None, 0, payment)
            .unwrap();
        g.resolve_top().unwrap();
        let permanent = g.player(One).battlefield.last().unwrap();
        assert_eq!(permanent.card.name, "Deceit");
        let paid = permanent.card.cast_mana;
        assert_eq!(
            (
                paid.count(Color::Blue),
                paid.count(Color::Black),
                paid.count(Color::Colorless)
            ),
            (blue as u32, black as u32, other as u32)
        );
        assert_eq!(
            g.stack_size(),
            usize::from(evoke) + usize::from(blue >= 2) + usize::from(black >= 2)
        );
        g.resolve_stack().unwrap();
        assert_eq!(g.player(Two).battlefield.is_empty(), blue >= 2);
        assert_eq!(g.player(Two).graveyard.len(), usize::from(black >= 2));
        assert!(g.player(Two).hand.iter().any(|c| c.name == "Forest"));
        assert_eq!(g.player(One).graveyard.len(), usize::from(evoke));
    }
}

#[test]
fn deceit_cast_free_or_put_onto_the_battlefield_has_no_paid_mana() {
    let mut g = game(
        player(&[], &["Deceit"]),
        player(&["Grizzly Bears"], &["Air Elemental"]),
    );
    g.cast_without_paying(One, 0, Target::None).unwrap();
    g.resolve_top().unwrap();
    assert_eq!(g.stack_size(), 0);

    let mut g = game(
        player(&["Island", "Island"], &["Deceit", "Reanimate"]),
        player(&["Grizzly Bears"], &["Air Elemental"]),
    );
    g.cast_hand_with_mana(
        One,
        0,
        Target::None,
        0,
        forge_native::game::SpellMana::Evoke(None),
    )
    .unwrap();
    g.resolve_stack().unwrap();
    let former = &g.player(One).graveyard[0];
    assert_eq!(former.name, "Deceit");
    assert_eq!(former.cast_mana.count(forge_native::mana::Color::Blue), 0);
    let target = Target::Graveyard {
        owner: One,
        first: former.graveyard_id.unwrap(),
        second: None,
    };
    g.cast_without_paying(One, 0, target).unwrap();
    g.resolve_top().unwrap();
    assert_eq!(g.stack_size(), 0);
    assert_eq!(
        g.player(One).battlefield.last().unwrap().card.name,
        "Deceit"
    );
}

#[test]
fn deceit_counts_filter_outputs_and_floated_snow_mana() {
    use forge_native::{game::SpellMana, mana::Color};

    for filter in [true, false] {
        let board = if filter {
            ["Dimir Signet", "Island"]
        } else {
            ["Snow-Covered Island"; 2]
        };
        let mut g = game(player(&board, &["Deceit"]), player(&["Grizzly Bears"], &[]));
        if !filter {
            for i in 0..2 {
                let id = g.player(One).battlefield[i].id;
                g.activate_mana(One, id, Color::Blue, None).unwrap();
            }
        }
        g.cast_hand_with_mana(One, 0, Target::None, 0, SpellMana::Evoke(None))
            .unwrap();
        g.resolve_top().unwrap();
        let paid = g.player(One).battlefield.last().unwrap().card.cast_mana;
        assert_eq!(
            (paid.count(Color::Blue), paid.count(Color::Black)),
            if filter { (1, 1) } else { (2, 0) }
        );
        assert_eq!(g.stack_size(), if filter { 1 } else { 2 });
    }
}

#[test]
fn clone_entering_as_deceit_uses_the_mana_paid_for_clone() {
    use forge_native::game::SpellMana;

    for (islands, free, bounce) in [(1, false, false), (2, false, true), (4, true, false)] {
        let mut lands = vec!["Island"; islands];
        lands.resize(4, "Wastes");
        let mut g = game(player(&lands, &["Clone"]), player(&["Deceit"], &[]));
        let source = PermanentRef {
            controller: Two,
            id: g.player(Two).battlefield[0].id,
        };
        if free {
            g.cast_without_paying(One, 0, Target::None).unwrap();
        } else {
            g.cast_hand_with_mana(One, 0, Target::None, 0, SpellMana::Printed)
                .unwrap();
        }
        g.resolve_clone(Some(source)).unwrap();
        assert_eq!(
            g.player(One).battlefield.last().unwrap().card.name,
            "Deceit"
        );
        assert_eq!(g.stack_size(), usize::from(bounce));
        g.resolve_stack().unwrap();
        assert_eq!(g.player(Two).battlefield.is_empty(), bounce);
    }
}
