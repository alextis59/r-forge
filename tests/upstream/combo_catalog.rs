use super::*;
use forge_native::combo_catalog::Catalog;
use forge_native::game::{CastFrom, Effect, Target};
fn view(hand: &[&str], opposing: &[&str]) -> Game<'static> {
    let mut ai = player();
    let mut opp = player();
    ai.hand = hand.iter().map(|n| evaluation_card(n)).collect();
    for n in opposing {
        opp.put_in_play(evaluation_card(n));
    }
    Game::new([ai, opp])
}
#[test]
fn everyComboIsRecognisedFromItsCardsAndNotWithoutOne() {
    let cat = Catalog::bundled();
    assert!(cat.entries.len() >= 50 && cat.problems.is_empty());
    for e in &cat.entries {
        let mut names: Vec<_> = e
            .specs
            .iter()
            .map(|s| s.split(" / ").next().unwrap())
            .collect();
        assert!(
            cat.in_names(names.iter().copied())
                .iter()
                .any(|c| c.number == e.number),
            "{}",
            e.name
        );
        names.pop();
        assert!(
            cat.in_names(names.iter().copied())
                .iter()
                .all(|c| c.number != e.number),
            "{}",
            e.name
        );
    }
}
#[test]
fn anAssembledOpponentComboIsAThreatAndHalfOfItIsNot() {
    let cat = Catalog::bundled();
    let half = cat.threat(&view(&[], &["Painter's Servant"]), One);
    let whole = view(&[], &["Painter's Servant", "Grindstone"]);
    assert!(cat.threat(&whole, One) >= half + cat.visible_threat(&whole, One));
    assert_eq!(cat.visible_combos(&whole, One).len(), 1);
}
#[test]
fn aLockInViewIsAThreatSmallerThanAWin() {
    assert_eq!(
        Catalog::bundled().visible_threat(
            &view(&[], &["Counterbalance", "Sensei's Divining Top"]),
            One
        ),
        90
    );
}
#[test]
fn theCompletingCardIsRankedAboveALonePiece() {
    let cat = Catalog::bundled();
    let g = view(&[], &["Painter's Servant", "Worship"]);
    let lone = cat.target_rank(&g, One, Two, &g.player(Two).battlefield[1].card);
    assert!(lone > 0);
    let g = view(&[], &["Painter's Servant", "Worship", "Grindstone"]);
    let opp = &g.player(Two).battlefield;
    for i in [0, 2] {
        assert!(cat.target_rank(&g, One, Two, &opp[i].card) > lone);
    }
    assert_eq!(cat.target_rank(&g, Two, Two, &opp[2].card), 0);
}
#[test]
fn theAisOwnAssembledComboIsWorthPoints() {
    let cat = Catalog::bundled();
    assert_eq!(cat.term(&view(&[], &[]), One), 0);
    let one = cat.term(&view(&["Time Vault"], &[]), One);
    let both = cat.term(&view(&["Time Vault", "Manifold Key"], &[]), One);
    assert!(both > one && both >= 160);
}
#[test]
fn aSpellOfTheComboInTheHandIsNotWorthHolding() {
    let cat = Catalog::bundled();
    assert_eq!(
        cat.term(&view(&["Thassa's Oracle"], &[]), One),
        cat.term(&view(&["Thassa's Oracle", "Doomsday"], &[]), One)
    );
}

#[test]
fn yawgmothsWillIsCastForATimeWalkInTheGraveyard() {
    use forge_native::game::CastFrom;
    let mut ai = player();
    for _ in 0..5 {
        ai.put_in_play(installed_card("Swamp"));
    }
    ai.graveyard.push(installed_card("Time Walk"));
    ai.hand.push(installed_card("Yawgmoth's Will"));
    let mut g = Game::new([ai, player()]);
    g.phase = Phase::Main1;
    assert_eq!(
        g.sure_will_replay(One, [CastFrom::Hand(0)]),
        Some(CastFrom::Hand(0))
    );
}

#[test]
fn everyComboOfTheFileIsSeenAsAThreatAndWorthPointsOnTheOwnSide() {
    use forge_native::combo_catalog::Kind;
    let cat = Catalog::bundled();
    for e in &cat.entries {
        let mut ai = player();
        let mut opp = player();
        let mut all_permanents = true;
        for slot in &e.specs {
            let card = evaluation_card(slot.split(" / ").next().unwrap());
            all_permanents &= !card.has_type("Instant") && !card.has_type("Sorcery");
            opp.put_in_play(card.clone());
            ai.put_in_play(card);
        }
        let g = Game::new([ai, opp]);
        assert!(
            cat.visible_combos(&g, One)
                .iter()
                .any(|x| x.number == e.number),
            "{}",
            e.name
        );
        assert!(
            cat.threat(&g, One) >= if e.kind == Kind::Win { 140 } else { 90 },
            "{}",
            e.name
        );
        for b in &g.player(Two).battlefield {
            assert!(cat.target_rank(&g, One, Two, &b.card) > 0, "{}", e.name);
        }
        if all_permanents {
            assert!(
                cat.term(&g, One) >= if e.kind == Kind::Win { 160 } else { 0 },
                "{}",
                e.name
            );
        }
    }
}
#[test]
fn chaliceTakesTheXThatDoesNotHitTheOwnSpells() {
    let g = super::FlatMonteCarloXChoiceTest::chalice(&["Runeclaw Bear"; 3]);
    assert_eq!(
        super::FlatMonteCarloXChoiceTest::x(&g, "Chalice of the Void", 4),
        1
    );
    assert_eq!(
        super::FlatMonteCarloXChoiceTest::x(&g, "Chalice of the Void", 0),
        0
    );
}
#[test]
fn xDamageIsNotPaidBeyondLethal() {
    let g = super::FlatMonteCarloXChoiceTest::board(20, 5);
    assert_eq!(super::FlatMonteCarloXChoiceTest::x(&g, "Fireball", 9), 5);
    assert_eq!(super::FlatMonteCarloXChoiceTest::x(&g, "Fireball", 3), 3);
}

#[test]
fn aManlandIsNotAnimatedWithoutAReason() {
    use forge_native::game::{Phase, depths::PermanentRef};
    for (sick, phase, wasted) in [
        (true, Phase::Main1, true),
        (false, Phase::Main1, false),
        (false, Phase::Main2, true),
    ] {
        let mut p = player();
        p.put_in_play(super::installed_card("Mutavault"));
        p.battlefield[0].summoning_sick = sick;
        let id = p.battlefield[0].id;
        let mut g = Game::new([p, player()]);
        g.phase = phase;
        assert!(g.player(One).battlefield[0].card.self_animation.is_some());
        assert_eq!(
            g.animation_problem(
                One,
                PermanentRef {
                    controller: One,
                    id
                }
            ),
            wasted.then_some("manland-wasted")
        );
    }
}

fn channel_effect() -> Card<'static> {
    let mut c = installed_card("Channel");
    let [Effect::GrantChannelMana(floor)] = c.spell.as_ref() else {
        panic!("missing command-zone mana ability")
    };
    c.player_effect = Some(forge_native::game::player_effect::PlayerEffect::ChannelMana(*floor));
    c
}

#[test]
fn channelIsDiscoverableAndItsGrantedManaAbilityCanBeRepeated() {
    use forge_native::{duel::main_cast_candidates, monte_carlo::Config};
    let mut p = player();
    p.hand.push(installed_card("Channel"));
    for _ in 0..2 {
        p.put_in_play(installed_card("Forest"));
    }
    let mut choices = Game::new([p, player()]);
    choices.phase = Phase::Main1;
    assert!(
        main_cast_candidates(&choices, &Config::default())
            .contains(&(CastFrom::Hand(0), Target::None))
    );

    let mut p = player();
    p.command_zone.push(channel_effect());
    p.put_in_play(installed_card("Mountain"));
    p.hand.push(installed_card("Banefire"));
    let mut g = Game::new([p, player()]);
    g.phase = Phase::Main1;
    let p = g.player(One);
    assert!(
        p.command_mana_sources()
            .any(|c| c.game_id == p.command_zone[0].game_id)
    );
    assert_eq!(p.available_mana_estimate(), 16);
    assert!(g.can_pay_ai_spell(One, CastFrom::Hand(0), Target::Player(Two), 15));
    assert_eq!(g.player(One).life, 20);
    assert!(!g.can_pay_ai_spell(One, CastFrom::Hand(0), Target::Player(Two), 16));
    assert_eq!(g.player(One).life, 20);
}

#[test]
fn channelManaOnlyPaysForCataloguedWinComboPayoffs() {
    let mut p = player();
    p.command_zone.push(channel_effect());
    p.hand.extend(
        [
            "Banefire",
            "Fireball",
            "Ulamog, the Ceaseless Hunger",
            "Expedition Map",
        ]
        .map(installed_card),
    );
    let mut g = Game::new([p, player()]);
    g.phase = Phase::Main1;
    let p = g.player(One);
    for payoff in &p.hand[..3] {
        assert!(Catalog::bundled().can_use_command_mana_for(&g, One, &p.command_zone[0], payoff));
    }
    assert!(!g.can_pay_ai_spell(One, CastFrom::Hand(3), Target::None, 0));
}

#[test]
fn channelDoesNotPayForADuplicateUlamog() {
    let mut p = player();
    p.command_zone.push(channel_effect());
    p.put_in_play(installed_card("Ulamog, the Ceaseless Hunger"));
    p.hand.push(installed_card("Ulamog, the Ceaseless Hunger"));
    let mut g = Game::new([p, player()]);
    g.phase = Phase::Main1;
    let p = g.player(One);
    assert!(g.duplicates_working_legend(One, &p.hand[0]));
    assert!(!Catalog::bundled().can_use_command_mana_for(&g, One, &p.command_zone[0], &p.hand[0]));
    assert!(!g.can_pay_ai_spell(One, CastFrom::Hand(0), Target::None, 0));
}
