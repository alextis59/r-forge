use super::*;
use forge_native::{
    game::{Destination, Phase, cast_restriction::EntryChoice},
    mana::Color,
};

fn tribal(land: &str, ty: &str, board: &[&str], cards: &[&str]) -> Game<'static> {
    let mut hand = vec![land];
    hand.extend_from_slice(cards);
    let mut g = Game::new([player(board, &hand), player(&[], &["Counterspell"])]);
    g.phase = Phase::Main1;
    g.with_entry_choices(&[(One, EntryChoice::CreatureType(ty))], |g| g.play_land(0))
        .unwrap();
    assert_eq!(
        g.player(One)
            .battlefield
            .last()
            .unwrap()
            .chosen_creature_type(),
        Some(ty)
    );
    g
}

#[test]
fn cavern_and_territory_apply_their_own_creature_type_and_counter_rules() {
    for (land, ty, basic, casts, protected) in [
        ("Cavern of Souls", "Bear", "Mountain", true, true),
        ("Cavern of Souls", "Bear", "Forest", true, true),
        ("Cavern of Souls", "Elf", "Mountain", false, false),
        ("Cavern of Souls", "Elf", "Forest", true, false),
        ("Unclaimed Territory", "Bear", "Mountain", true, false),
        ("Unclaimed Territory", "Elf", "Mountain", false, false),
    ] {
        let mut g = tribal(land, ty, &[basic], &["Grizzly Bears"]);
        assert_eq!(
            g.cast_main(0, Target::None).is_ok(),
            casts,
            "{land} {ty} {basic}"
        );
        if !casts {
            assert!(g.player(One).battlefield.iter().all(|b| !b.tapped));
            continue;
        }
        let spell = g.top_spell_id().unwrap();
        assert_eq!(
            g.spell_on_stack(spell).unwrap().0.can_be_countered(),
            !protected
        );
        g.cast_without_paying(Two, 0, Target::Spell(spell)).unwrap();
        g.resolve_stack().unwrap();
        assert_eq!(
            g.player(One)
                .battlefield
                .iter()
                .any(|b| b.card.name == "Grizzly Bears"),
            protected
        );
        assert_eq!(
            g.player(One)
                .graveyard
                .iter()
                .any(|c| c.name == "Grizzly Bears"),
            !protected
        );
    }
}

#[test]
fn floating_cavern_mana_remembers_its_choice_when_the_land_leaves() {
    let mut g = tribal(
        "Cavern of Souls",
        "Bear",
        &["Wastes"],
        &["Shock", "Grizzly Bears"],
    );
    let cavern = g.player(One).battlefield.last().unwrap().id;
    g.activate_mana(One, cavern, Color::Green, None).unwrap();
    g.move_from_battlefield(One, cavern, Destination::Hand)
        .unwrap();
    assert_eq!(g.player(One).restricted_mana_pool.len(), 1);
    assert!(g.cast_main(0, Two).is_err());
    g.cast_main(1, Target::None).unwrap();
    assert!(g.player(One).restricted_mana_pool.is_empty());
    assert!(!g.stack_cards().next().unwrap().can_be_countered());
    g.resolve_stack().unwrap();
    let bear = g.player(One).battlefield.last().unwrap().id;
    g.move_from_battlefield(One, bear, Destination::Hand)
        .unwrap();
    g.cast_without_paying(One, g.player(One).hand.len() - 1, Target::None)
        .unwrap();
    assert!(g.stack_cards().next().unwrap().can_be_countered());
}

#[test]
fn cavern_colorless_mana_is_unrestricted_and_does_not_protect_the_spell() {
    let mut g = tribal("Cavern of Souls", "Bear", &["Forest"], &["Grizzly Bears"]);
    let cavern = g.player(One).battlefield.last().unwrap().id;
    g.activate_mana(One, cavern, Color::Colorless, None)
        .unwrap();
    g.cast_main(0, Target::None).unwrap();
    let bear = g.stack_cards().next().unwrap();
    assert_eq!(bear.cast_mana.count(Color::Colorless), 1);
    assert!(bear.can_be_countered());
}

#[test]
fn secluded_courtyard_funds_the_chosen_creature_type_on_and_off_the_battlefield() {
    for (ty, succeeds) in [("Dragon", true), ("Elf", false)] {
        let mut g = tribal("Secluded Courtyard", ty, &["Shivan Dragon"], &[]);
        let dragon = g.player(One).battlefield[0].id;
        assert_eq!(g.activate_self_pump(One, dragon).is_ok(), succeeds);
        assert_eq!(g.player(One).battlefield[1].tapped, succeeds);
        g.resolve_stack().unwrap();
        assert_eq!(
            g.player(One).battlefield[0].power_toughness(),
            Some((5 + u16::from(succeeds), 5))
        );
    }

    for (ty, succeeds) in [("Serpent", true), ("Elf", false)] {
        let mut g = tribal("Secluded Courtyard", ty, &[], &["Striped Riverwinder"]);
        let land = g.player(One).battlefield[0].id;
        g.activate_mana(One, land, Color::Blue, None).unwrap();
        g.move_from_battlefield(One, land, Destination::Hand)
            .unwrap();
        assert_eq!(g.willing_to_cycle(One, 0), succeeds);
        assert_eq!(
            g.actionable_hand(One, std::time::Duration::from_secs(1))
                .contains(&0),
            succeeds
        );
        assert_eq!(g.cycle(One, 0).is_ok(), succeeds);
        g.resolve_stack().unwrap();
        assert_eq!(g.player(One).restricted_mana_pool.is_empty(), succeeds);
        assert_eq!(
            g.player(One).hand.iter().any(|c| c.name == "Plains"),
            succeeds
        );
        assert_eq!(
            g.player(One)
                .graveyard
                .iter()
                .any(|c| c.name == "Striped Riverwinder"),
            succeeds
        );
    }
}

#[test]
fn eldrazi_temple_distinguishes_colorless_eldrazi_from_other_spells() {
    let mut g = game(
        player(
            &["Island", "Eldrazi Temple"],
            &["Eldrazi Skyspawner", "Darksteel Myr"],
        ),
        Player::default(),
    );
    assert!(g.cast_main(1, Target::None).is_err());
    assert!(g.player(One).battlefield.iter().all(|b| !b.tapped));
    g.cast_main(0, Target::None).unwrap();
    let skyspawner = g.stack_cards().next().unwrap();
    assert_eq!(skyspawner.colors, 0);
    assert_eq!(skyspawner.cast_mana.count(Color::Colorless), 2);
    assert_eq!(skyspawner.cast_mana.count(Color::Blue), 1);
}

#[test]
fn eldrazi_temple_restricted_mana_pays_for_a_colorless_eldrazi_permanents_ability() {
    for (cost, ty, succeeds) in [
        ("2", "Eldrazi", true),
        ("2 W", "Eldrazi", false),
        ("2", "Bear", false),
    ] {
        let script = format!(
            "Name:Mana test creature\nManaCost:{cost}\nTypes:Creature {ty}\nPT:1/1\n\
             A:AB$ Pump | Cost$ C C | Defined$ Self | NumAtt$ 1 | SpellDescription$ CARDNAME gets +1/+0 until end of turn."
        );
        let mut p = Player::default();
        p.put_in_play(card("Eldrazi Temple"));
        p.put_in_play(parse_card(&script).unwrap());
        let mut g = Game::new([p, Player::default()]);
        g.phase = Phase::Main1;
        let creature = g.player(One).battlefield[1].id;
        assert_eq!(g.activate_self_pump(One, creature).is_ok(), succeeds);
        assert_eq!(g.player(One).battlefield[0].tapped, succeeds);
        g.resolve_stack().unwrap();
        assert_eq!(
            g.player(One).battlefield[1].power_toughness(),
            Some((1 + u16::from(succeeds), 1))
        );
    }
}

#[test]
fn restricted_mana_cannot_fund_a_filter_and_empties_at_the_phase_boundary() {
    for floated in [false, true] {
        let mut g = game(
            player(
                &["Ancient Ziggurat", "Azorius Signet"],
                &["Silvercoat Lion", "Ponder"],
            ),
            Player::default(),
        );
        let land = g.player(One).battlefield[0].id;
        let signet = g.player(One).battlefield[1].id;
        if floated {
            g.activate_mana(One, land, Color::Blue, None).unwrap();
        }
        assert!(
            g.activate_mana_filter(One, signet, 0, &[Color::White, Color::Blue])
                .is_err()
        );
        assert!(g.cast_main(0, Target::None).is_err());
        assert!(g.cast_main(1, Target::None).is_err());
        assert_eq!(g.player(One).battlefield[0].tapped, floated);
        assert!(!g.player(One).battlefield[1].tapped);
        assert_eq!(
            g.player(One).restricted_mana_pool.len(),
            usize::from(floated)
        );
        g.advance().unwrap();
        assert!(g.player(One).restricted_mana_pool.is_empty());
    }
}

#[test]
fn a_rainbow_restriction_allows_a_changeling_and_an_evoke_hybrid_payment() {
    let mut g = tribal("Cavern of Souls", "Sliver", &[], &["Changeling Outcast"]);
    g.cast_main(0, Target::None).unwrap();
    assert_eq!(
        g.stack_cards()
            .next()
            .unwrap()
            .cast_mana
            .count(Color::Black),
        1
    );
    assert!(!g.stack_cards().next().unwrap().can_be_countered());

    let mut g = tribal("Cavern of Souls", "Elemental", &["Island"], &["Deceit"]);
    g.cast_hand_with_mana(
        One,
        0,
        Target::None,
        0,
        forge_native::game::SpellMana::Evoke(None),
    )
    .unwrap();
    let deceit = g.stack_cards().next().unwrap();
    assert!(!deceit.can_be_countered());
    assert_eq!(
        deceit.cast_mana.count(Color::Blue) + deceit.cast_mana.count(Color::Black),
        2
    );
}

#[test]
fn tribal_mana_pays_a_matching_filter_activation_and_preserves_its_restriction_on_cancel() {
    // The pair of colorless and restricted abilities on Primal Beyond makes an ordinary
    // generic filter fee insufficient to tell which source actually paid. Require red.
    let elemental = parse_card("Name:Elemental filter\nManaCost:1\nTypes:Artifact Creature Elemental\nPT:1/1\nA:AB$ Mana | Cost$ R T | Produced$ U | SpellDescription$ Add {U}.").unwrap();
    let mut p = Player::default();
    p.put_in_play(card("Primal Beyond"));
    p.put_in_play(elemental);
    p.hand.push(card("Flying Men"));
    let mut g = game(p, Player::default());
    let beyond = g.player(One).battlefield[0].id;
    let filter = g.player(One).battlefield[1].id;
    let mut automatic = g.clone();
    automatic.cast_main(0, Target::None).unwrap();
    assert!(
        automatic
            .player(One)
            .battlefield
            .iter()
            .all(|body| body.tapped)
    );
    assert!(automatic.player(One).restricted_mana_pool.is_empty());
    let mut prefloated = g.clone();
    prefloated
        .activate_mana(One, beyond, Color::Red, None)
        .unwrap();
    for commit in [false, true] {
        let mut trial = prefloated.clone();
        let mut payment = trial.begin_spell_payment(One, 0).unwrap();
        let blue = payment
            .activate_filter(One, filter, 0, &[Color::Blue])
            .unwrap();
        assert_eq!(blue.len(), 1);
        assert_eq!(payment.floating(One).count(), 1);
        payment.pay(&blue).unwrap();
        if commit {
            payment.cast(Target::None, 0).unwrap();
            assert!(trial.player(One).restricted_mana_pool.is_empty());
        } else {
            payment.cancel();
            assert!(!trial.player(One).battlefield[1].tapped);
            assert_eq!(
                trial.player(One).restricted_mana_pool,
                prefloated.player(One).restricted_mana_pool
            );
        }
    }
    // A non-Elemental filter with the same activation cost cannot spend the red mana.
    let untyped = parse_card("Name:Ordinary filter\nManaCost:1\nTypes:Artifact\nA:AB$ Mana | Cost$ R T | Produced$ U | SpellDescription$ Add {U}.").unwrap();
    let mut p = Player::default();
    p.put_in_play(card("Primal Beyond"));
    p.put_in_play(untyped);
    p.hand.push(card("Flying Men"));
    g = game(p, Player::default());
    assert!(g.cast_main(0, Target::None).is_err());
    assert!(g.player(One).battlefield.iter().all(|b| !b.tapped));
}

fn powerstones() -> Game<'static> {
    use forge_native::game::card_identity::PlayerZone;
    let mut g = Game::new([Player::default(), Player::default()]);
    g.phase = Phase::Main1;
    for _ in 0..2 {
        let token = g.token_prototype("c_a_powerstone", "BRO", One).unwrap();
        g.add_card_to_zone(One, PlayerZone::Battlefield, token);
    }
    g
}
#[test]
fn powerstones_pay_for_artifacts_and_nonspell_costs_including_when_floated() {
    for floated in [false, true] {
        use forge_native::game::card_identity::PlayerZone;
        let mut base = powerstones();
        if floated {
            for id in 0..2 {
                base.activate_mana(One, id, Color::Colorless, None).unwrap();
            }
        }
        let mut artifact = base.clone();
        artifact.add_card_to_zone(One, PlayerZone::Hand, card("Mind Stone"));
        artifact.cast_from(CastFrom::Hand(0), Target::None).unwrap();
        artifact.resolve_stack().unwrap();
        assert!(
            artifact
                .player(One)
                .battlefield
                .iter()
                .any(|b| b.card.name == "Mind Stone")
        );
        let mut other = base.clone();
        other.add_card_to_zone(One, PlayerZone::Battlefield, card("Forest"));
        other.add_card_to_zone(One, PlayerZone::Hand, card("Centaur Courser"));
        assert!(other.cast_from(CastFrom::Hand(0), Target::None).is_err());
        assert_eq!(
            other.player(One).restricted_mana_pool.len(),
            usize::from(floated) * 2
        );
        let mut ability = base;
        for _ in 0..2 {
            ability.add_card_to_zone(One, PlayerZone::Battlefield, card("Plains"));
        }
        ability.add_card_to_zone(One, PlayerZone::Battlefield, card("Jayemdae Tome"));
        ability.add_card_to_zone(One, PlayerZone::Library, card("Island"));
        ability.activate_draw(One, 4).unwrap();
        ability.resolve_stack().unwrap();
        assert_eq!(ability.player(One).hand[0].name, "Island");
        assert_eq!(ability.player(Two).life, 20);
    }
}
