use super::{installed_card, player};
use forge_native::{
    ai_timeout::Sessions,
    duel::{AiPolicy, play_ai_phase, search_main_cast},
    game::{
        Game, Phase, Player,
        Seat::{One, Two},
    },
    monte_carlo::{Config, Strength},
};
fn fill(p: &mut Player<'static>, names: &[&str]) {
    for _ in 0..10 {
        p.library.extend(names.iter().map(|n| installed_card(n)));
    }
}
fn board(
    land: &str,
    n: usize,
    hand: &[&str],
    library: &[&str],
    opponent_library: &[&str],
    phase: Phase,
    opponent_setup: impl FnOnce(&mut Player),
) -> Game<'static> {
    let mut ai = player();
    let mut opp = player();
    for _ in 0..n {
        ai.put_in_play(installed_card(land));
    }
    ai.hand.extend(hand.iter().map(|n| installed_card(n)));
    fill(&mut ai, library);
    fill(&mut opp, opponent_library);
    opponent_setup(&mut opp);
    let mut g = Game::with_starting_player([opp, ai], if phase == Phase::End { One } else { Two });
    g.phase = phase;
    g
}
fn main_play<'a>(g: &Game<'a>) -> Option<&'a str> {
    search_main_cast(g, &Config::default(), 42)
        .unwrap()
        .action
        .and_then(|(src, _)| src.card(g.player(Two)))
        .map(|c| c.name)
}
#[test]
fn cantripIsCastWithSpareMana() {
    let g = board(
        "Island",
        3,
        &["Opt"],
        &["Island", "Grizzly Bears", "Air Elemental"],
        &["Mountain"],
        Phase::Main2,
        |_| {},
    );
    assert_eq!(main_play(&g), Some("Opt"));
}
fn end_accepts(name: &str) {
    let mut g = board(
        "Island",
        2,
        &[name],
        &["Island", "Grizzly Bears"],
        &[],
        Phase::End,
        |_| {},
    );
    for seed in [0, 1, u64::MAX] {
        g.set_random_seed(seed);
        assert!(g.accepts_end_step_selection(Two, &g.player(Two).hand[0]));
    }
}
#[test]
fn instantScryIsAcceptedAtOpponentsEndStepWithoutRandomChance() {
    end_accepts("Opt");
}
#[test]
fn instantSurveilIsAcceptedAtOpponentsEndStepWithoutRandomChance() {
    end_accepts("Consider");
}
fn end_play(g: &mut Game, seed: u64, maximum: bool) {
    g.set_random_seed(seed);
    let policy = AiPolicy {
        spell_search: Some(Config::default()),
        strength: Strength {
            maximum,
            ..Default::default()
        },
        ..Default::default()
    };
    play_ai_phase(
        g,
        &Sessions::default(),
        &[AiPolicy::default(), policy],
        seed,
    )
    .unwrap();
}
#[test]
fn drawsACardAtTheOpponentsEndStep() {
    let mut g = board(
        "Island",
        3,
        &["Opt"],
        &["Island", "Grizzly Bears", "Air Elemental"],
        &["Mountain"],
        Phase::End,
        |_| {},
    );
    end_play(&mut g, 42, true);
    assert_eq!(g.player(Two).graveyard.first().map(|c| c.name), Some("Opt"));
    assert_eq!(g.player(Two).hand.len(), 1);
    assert!(g.player(Two).monte_carlo.total_rollouts() > 0);
}
#[test]
fn impulseIsCastAtTheOpponentsEndStep() {
    let mut g = board(
        "Island",
        3,
        &["Impulse"],
        &["Island", "Grizzly Bears", "Air Elemental"],
        &["Mountain"],
        Phase::End,
        |_| {},
    );
    end_play(&mut g, 0x494D50554C53454C, true);
    assert_eq!(
        g.player(Two).graveyard.first().map(|c| c.name),
        Some("Impulse")
    );
    assert_eq!(g.player(Two).hand.len(), 1);
    assert!(g.player(Two).monte_carlo.total_rollouts() > 0);
}
#[test]
fn doesNotWasteTheCounterspellOnItsOwnEndStepDraw() {
    let mut g = board(
        "Island",
        3,
        &["Counterspell"],
        &["Island"],
        &["Mountain"],
        Phase::End,
        |_| {},
    );
    end_play(&mut g, 42, false);
    assert!(g.player(Two).graveyard.is_empty());
    assert_eq!(g.player(Two).hand[0].name, "Counterspell");
}
#[test]
fn spendsSpareManaOnACantripButKeepsTheCounterspellMana() {
    let g = board(
        "Island",
        3,
        &["Counterspell", "Opt"],
        &["Island", "Grizzly Bears"],
        &["Mountain"],
        Phase::Main2,
        |p| p.hand = vec![installed_card("Serra Angel"); 5],
    );
    assert_eq!(main_play(&g), Some("Opt"));
}
#[test]
fn tapsOutWhenTheOpponentHasNoCardsToCounter() {
    let g = board(
        "Island",
        2,
        &["Counterspell", "Merfolk of the Pearl Trident"],
        &["Island"],
        &["Mountain"],
        Phase::Main2,
        |_| {},
    );
    assert_eq!(main_play(&g), Some("Merfolk of the Pearl Trident"));
}
#[test]
fn killsTheThreatInsteadOfAddingAWeakBody() {
    let g = board(
        "Swamp",
        4,
        &["Doom Blade", "Runeclaw Bear"],
        &["Swamp"],
        &["Plains"],
        Phase::Main1,
        |p| p.put_in_play(installed_card("Serra Angel")),
    );
    assert_eq!(main_play(&g), Some("Doom Blade"));
}

#[test]
fn answersLethalAttackWithRemoval() {
    use forge_native::duel::{PriorityPlay, choose_priority_play};
    use forge_native::game::{CastFrom, Target};
    let mut ai = player();
    ai.life = 3;
    for _ in 0..2 {
        ai.put_in_play(installed_card("Swamp"));
    }
    ai.hand.push(installed_card("Doom Blade"));
    fill(&mut ai, &["Swamp"]);
    let mut opponent = player();
    opponent.put_in_play(installed_card("Hill Giant"));
    opponent.battlefield[0].summoning_sick = false;
    fill(&mut opponent, &["Mountain"]);
    let mut g = Game::with_starting_player([opponent, ai], One);
    g.phase = Phase::Combat;
    let ids = g.declare_attackers(&[0], |_| true).unwrap();
    let policy = AiPolicy {
        spell_search: Some(Config::default()),
        ..Default::default()
    };
    assert_eq!(
        choose_priority_play(&mut g, Two, policy),
        Some(PriorityPlay::Cast(
            CastFrom::Hand(0),
            Target::Creature {
                controller: One,
                id: ids[0]
            }
        ))
    );
}

#[test]
fn takesLethalDamageOverEverythingElse() {
    use forge_native::duel::{PriorityPlay, choose_priority_play};
    use forge_native::game::{CastFrom, Outcome, Target};
    let mut g = board(
        "Mountain",
        3,
        &["Lightning Bolt", "Divination", "Hill Giant"],
        &["Mountain"],
        &["Plains"],
        Phase::Main1,
        |opponent| opponent.life = 3,
    );
    let policy = AiPolicy {
        spell_search: Some(Config::default()),
        ..Default::default()
    };
    let play = choose_priority_play(&mut g, Two, policy);
    assert_eq!(
        play,
        Some(PriorityPlay::Cast(CastFrom::Hand(0), Target::Player(One)))
    );
    g.cast_with_priority(Two, CastFrom::Hand(0), Target::Player(One), 0)
        .unwrap();
    g.resolve_with_responses().unwrap();
    assert_eq!(g.outcome, Outcome::Win(Two));
}

#[test]
fn drawSpellIsPreferredOverPassingWithManaToSpare() {
    let mut g = board(
        "Island",
        4,
        &["Brainstorm"],
        &["Island", "Air Elemental"],
        &["Mountain"],
        Phase::End,
        |_| {},
    );
    end_play(&mut g, 42, false);
    assert_eq!(
        g.player(Two).graveyard.first().map(|c| c.name),
        Some("Brainstorm")
    );
    assert_eq!(g.player(Two).hand.len(), 1);
}

fn incoming_angel(lands: usize, held: &str, library: &[&str]) -> Game<'static> {
    let mut g = board(
        "Island",
        lands,
        &[held],
        library,
        &["Plains"],
        Phase::End,
        |p| {
            for _ in 0..5 {
                p.put_in_play(installed_card("Plains"));
            }
            p.hand.push(installed_card("Serra Angel"));
        },
    );
    g.phase = Phase::Main1;
    g.cast_from(
        forge_native::game::CastFrom::Hand(0),
        forge_native::game::Target::None,
    )
    .unwrap();
    assert_eq!(g.stack_size(), 1);
    g.set_rollout_override(Two, Some(true));
    g
}
#[test]
fn countersABigSpell() {
    let mut g = incoming_angel(3, "Counterspell", &["Island"]);
    g.resolve_with_responses().unwrap();
    assert_eq!(
        g.player(Two).graveyard.first().map(|c| c.name),
        Some("Counterspell")
    );
    assert_eq!(
        g.player(One).graveyard.first().map(|c| c.name),
        Some("Serra Angel")
    );
}
#[test]
fn drawsIntoTheCounterspellInResponseToAThreat() {
    let mut g = incoming_angel(5, "Brainstorm", &["Counterspell", "Counterspell", "Island"]);
    let (seat, index) = g.choose_stack_draw().unwrap();
    assert_eq!((seat, g.player(seat).hand[index].name), (Two, "Brainstorm"));
    g.resolve_with_responses().unwrap();
    assert_eq!(
        g.player(One).graveyard.first().map(|c| c.name),
        Some("Serra Angel")
    );
}

#[test]
fn bouncesABlockerAtTheEndStepToAttackIntoAnOpenBoard() {
    use forge_native::duel::{PriorityPlay, choose_priority_play};
    use forge_native::game::{CastFrom, Target};
    let (mut ai, mut opp) = (player(), player());
    for _ in 0..3 {
        ai.put_in_play(installed_card("Island"));
    }
    ai.put_in_play(installed_card("Air Elemental"));
    ai.battlefield.last_mut().unwrap().summoning_sick = false;
    ai.hand
        .extend(["Unsummon", "Wind Drake"].map(installed_card));
    fill(&mut ai, &["Giant Growth"]);
    opp.put_in_play(installed_card("Serra Angel"));
    opp.battlefield[0].summoning_sick = false;
    fill(&mut opp, &["Plains"]);
    let target = Target::Creature {
        controller: One,
        id: opp.battlefield[0].id,
    };
    let mut g = Game::with_starting_player([opp, ai], One);
    g.phase = Phase::End;
    let policy = AiPolicy {
        spell_search: Some(Config::default()),
        strength: Strength {
            maximum: true,
            ..Default::default()
        },
        ..Default::default()
    };
    assert_eq!(
        choose_priority_play(&mut g, Two, policy),
        Some(PriorityPlay::Cast(CastFrom::Hand(0), target))
    );
    assert!(g.player(Two).monte_carlo.total_rollouts() > 0);
}

fn next_land(islands: usize, spell: &str) -> Option<&'static str> {
    use forge_native::duel::{PriorityPlay, choose_priority_play};
    let mut g = board(
        "Island",
        islands,
        &["Tranquil Cove", "Island", spell],
        &["Island"],
        &["Mountain"],
        Phase::Main1,
        |_| {},
    );
    let policy = AiPolicy {
        spell_search: Some(Config::default()),
        ..Default::default()
    };
    let Some(PriorityPlay::Land(i)) = choose_priority_play(&mut g, Two, policy) else {
        return None;
    };
    Some(g.player(Two).hand[i].name)
}
#[test]
fn playsTheUntappedLandWhenASpellNeedsTheMana() {
    assert_eq!(next_land(1, "Coral Merfolk"), Some("Island"));
}
#[test]
fn playsTheTappedLandWhenThereIsNothingToCast() {
    assert_eq!(next_land(2, "Air Elemental"), Some("Tranquil Cove"));
}

#[test]
fn doesNotActivateHandToBattlefieldAbilitiesWithoutACreatureInHand() {
    use forge_native::duel::choose_priority_play;
    for name in [
        "Aether Vial",
        "Quicksilver Amulet",
        "Belbe's Portal",
        "Elvish Piper",
    ] {
        let mut ai = player();
        let mut opponent = player();
        for _ in 0..6 {
            ai.put_in_play(installed_card("Forest"));
        }
        ai.put_in_play(installed_card(name));
        ai.battlefield.last_mut().unwrap().summoning_sick = false;
        fill(&mut ai, &["Forest", "Grizzly Bears", "Air Elemental"]);
        fill(&mut opponent, &["Mountain"]);
        let mut g = Game::with_starting_player([opponent, ai], Two);
        g.phase = Phase::Main2;
        let policy = AiPolicy {
            spell_search: Some(Config::default()),
            ..Default::default()
        };
        assert_eq!(choose_priority_play(&mut g, Two, policy), None, "{name}");
    }
}

fn responds_to(
    spell: &str,
    opponent_lands: usize,
    land: &str,
    life: i32,
    islands: usize,
    hand: &[&str],
) -> Option<forge_native::duel::PriorityPlay> {
    use forge_native::{
        duel::choose_priority_play,
        game::{CastFrom, Target},
    };
    let mut defender = player();
    defender.life = life;
    for _ in 0..islands {
        defender.put_in_play(installed_card("Island"));
    }
    defender.hand.extend(hand.iter().map(|n| installed_card(n)));
    fill(&mut defender, &["Island"]);
    let mut caster = player();
    for _ in 0..opponent_lands {
        caster.put_in_play(installed_card(land));
    }
    caster.hand.push(installed_card(spell));
    fill(&mut caster, &[land]);
    let mut g = Game::with_starting_player([caster, defender], One);
    g.phase = Phase::Main1;
    let target = if spell == "Lightning Bolt" {
        Target::Player(Two)
    } else {
        Target::None
    };
    g.cast_from(CastFrom::Hand(0), target).unwrap();
    assert_eq!(g.stack_size(), 1);
    let response = choose_priority_play(
        &mut g,
        Two,
        AiPolicy {
            spell_search: Some(Config::default()),
            strength: Strength {
                maximum: true,
                ..Default::default()
            },
            ..Default::default()
        },
    );
    if let Some(
        forge_native::duel::PriorityPlay::CastAlternative { target, .. }
        | forge_native::duel::PriorityPlay::Cast(_, target),
    ) = &response
    {
        assert_eq!(*target, Target::Spell(g.top_spell_id().unwrap()));
    }
    response
}

#[test]
fn forceOfWillStopsLethalBurnForItsAlternativeCost() {
    use forge_native::{duel::PriorityPlay, game::CastFrom};
    assert!(matches!(
        responds_to(
            "Lightning Bolt",
            3,
            "Mountain",
            3,
            0,
            &["Force of Will", "Brainstorm"]
        ),
        Some(PriorityPlay::CastAlternative {
            source: CastFrom::Hand(0),
            cost: 0,
            ..
        })
    ));
}

#[test]
fn keepsForceOfWillAndTheCardAgainstHarmlessBurn() {
    assert_eq!(
        responds_to(
            "Lightning Bolt",
            3,
            "Mountain",
            20,
            0,
            &["Force of Will", "Brainstorm"]
        ),
        None
    );
}

#[test]
fn forceOfWillCountersABigSpellWithoutMana() {
    use forge_native::{duel::PriorityPlay, game::CastFrom};
    assert!(matches!(
        responds_to(
            "Serra Angel",
            5,
            "Plains",
            20,
            0,
            &["Force of Will", "Brainstorm"]
        ),
        Some(PriorityPlay::CastAlternative {
            source: CastFrom::Hand(0),
            ..
        })
    ));
}

#[test]
fn paysManaForForceOfWillWhenItHasTheMana() {
    use forge_native::{duel::PriorityPlay, game::CastFrom};
    assert!(matches!(
        responds_to(
            "Serra Angel",
            5,
            "Plains",
            20,
            5,
            &["Force of Will", "Brainstorm"]
        ),
        Some(PriorityPlay::Cast(CastFrom::Hand(0), _))
    ));
}

#[test]
fn dazeCountersLethalBurnWhenTheOpponentCannotPay() {
    use forge_native::{duel::PriorityPlay, game::CastFrom};
    assert!(matches!(
        responds_to("Lightning Bolt", 1, "Mountain", 3, 1, &["Daze"]),
        Some(PriorityPlay::CastAlternative {
            source: CastFrom::Hand(0),
            ..
        })
    ));
}

fn fireblast(opposing_life: i32) -> Option<forge_native::duel::PriorityPlay> {
    let mut g = board(
        "Mountain",
        2,
        &["Fireblast"],
        &["Island"],
        &["Plains"],
        Phase::Main2,
        |p| p.life = opposing_life,
    );
    forge_native::duel::choose_priority_play(
        &mut g,
        Two,
        AiPolicy {
            spell_search: Some(Config::default()),
            ..Default::default()
        },
    )
}
#[test]
fn fireblastFinishesTheOpponentOffForItsAlternativeCost() {
    use forge_native::{
        duel::PriorityPlay,
        game::{CastFrom, Target},
    };
    assert_eq!(
        fireblast(4),
        Some(PriorityPlay::CastAlternative {
            source: CastFrom::Hand(0),
            target: Target::Player(One),
            cost: 0
        })
    );
}
#[test]
fn keepsFireblastAndTheLandsWhenItIsNotLethal() {
    assert_eq!(fireblast(20), None);
}
