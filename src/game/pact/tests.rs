use crate::{
    catalog::Catalog,
    duel::parse_card,
    game::{
        Card, CastFrom, Game, Outcome, Phase, Player,
        Seat::{One, Two},
        Target,
        pact::Source,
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
fn game(hand: &[&str], lands: &[&str]) -> Game<'static> {
    let mut p = Player {
        hand: hand.iter().map(|n| card(n)).collect(),
        library: vec![card("Island"); 6],
        ..Default::default()
    };
    for l in lands {
        p.put_in_play(card(l));
    }
    let q = Player {
        library: vec![card("Forest"); 6],
        ..Default::default()
    };
    let mut g = Game::new([p, q]);
    g.phase = Phase::Main1;
    g
}
fn cast(g: &mut Game<'static>, s: crate::game::Seat, name: &str, t: Target) {
    let i = g
        .player(s)
        .hand
        .iter()
        .position(|c| c.name == name)
        .unwrap();
    g.cast_with_priority(s, CastFrom::Hand(i), t, 0).unwrap();
}
fn next_upkeep(g: &mut Game, s: crate::game::Seat) {
    loop {
        g.advance().unwrap();
        if g.active == s && g.phase == Phase::Upkeep {
            break;
        }
    }
}
fn body(g: &Game, s: crate::game::Seat, name: &str) -> Target {
    Target::Creature {
        controller: s,
        id: g
            .player(s)
            .battlefield
            .iter()
            .find(|b| b.card.name == name)
            .unwrap()
            .id,
    }
}
#[test]
fn five_pacts_schedule_the_printed_costs() {
    for (name, cost) in [
        ("Pact of the Titan", "4 R"),
        ("Intervention Pact", "1 W W"),
        ("Summoner's Pact", "2 G G"),
        ("Slaughter Pact", "2 B"),
        ("Pact of Negation", "3 U U"),
    ] {
        assert_eq!(card(name).pact_cost().unwrap().printed(), cost);
    }
}
#[test]
fn tutor_choice_finds_a_physical_card_and_a_failed_search_still_owes_the_pact() {
    for choose in [None, Some(1)] {
        let mut g = game(&["Summoner's Pact"], &["Forest"; 4]);
        g.player_mut(One)
            .library
            .extend([card("Grizzly Bears"), card("Island")]);
        cast(&mut g, One, "Summoner's Pact", Target::None);
        assert!(g.resolve_green_creature_search(Some(0)).is_err());
        assert_eq!(g.stack_size(), 1);
        g.resolve_green_creature_search(choose).unwrap();
        assert_eq!(
            g.player(One)
                .hand
                .iter()
                .filter(|c| c.name == "Grizzly Bears")
                .count(),
            usize::from(choose.is_some())
        );
        assert_eq!(
            g.game_log(crate::game::GameLogVerbosity::High).count(),
            usize::from(choose.is_some())
        );
        next_upkeep(&mut g, Two);
        assert_eq!(g.stack_size(), 0);
        next_upkeep(&mut g, One);
        assert_eq!(g.pending_pact_payment().unwrap().1.printed(), "2 G G");
        assert!(g.advance().is_err());
        g.resolve_top().unwrap();
        assert_eq!(g.outcome, Outcome::InProgress);
        assert_eq!(
            g.player(One)
                .battlefield
                .iter()
                .filter(|p| p.tapped)
                .count(),
            4
        );
    }
}
#[test]
fn two_resolved_pacts_each_require_a_separate_payment() {
    let mut g = game(&["Pact of the Titan"; 2], &["Mountain"; 5]);
    for i in 0..2 {
        assert_eq!(
            g.pact_problem(One, &g.player(One).hand[0], false).is_some(),
            i == 1
        );
        cast(&mut g, One, "Pact of the Titan", Target::None);
        g.resolve_stack().unwrap();
    }
    assert_eq!(
        g.player(One)
            .battlefield
            .iter()
            .filter(|b| b.card.is_token)
            .count(),
        2
    );
    next_upkeep(&mut g, One);
    assert_eq!(g.stack_size(), 2);
    g.resolve_top().unwrap();
    assert_eq!(g.outcome, Outcome::InProgress);
    g.resolve_top().unwrap();
    assert_eq!(g.outcome, Outcome::Win(Two));
}
#[test]
fn slaughter_is_targeted_and_regenerable_and_a_fizzled_pact_creates_no_debt() {
    let mut g = game(&["Slaughter Pact"], &[]);
    g.player_mut(Two).put_in_play(card("River Boa"));
    g.player_mut(Two).put_in_play(card("Forest"));
    g.player_mut(Two).put_in_play(card("Griselbrand"));
    let valid = body(&g, Two, "River Boa");
    assert!(
        g.cast_with_priority(One, CastFrom::Hand(0), body(&g, Two, "Griselbrand"), 0)
            .is_err()
    );
    cast(&mut g, One, "Slaughter Pact", valid);
    let mut regenerated = g.clone();
    let id = regenerated.player(Two).battlefield[0].id;
    regenerated.activate_regeneration(Two, id).unwrap();
    regenerated.resolve_top().unwrap();
    regenerated.resolve_top().unwrap();
    assert!(regenerated.player(Two).battlefield[0].tapped);
    next_upkeep(&mut regenerated, One);
    assert!(regenerated.pending_pact_payment().is_some());
    g.player_mut(Two).battlefield.remove(0);
    g.resolve_top().unwrap();
    next_upkeep(&mut g, One);
    assert_eq!(g.stack_size(), 0);
}
#[test]
fn countered_pact_never_creates_a_payment_and_declining_is_allowed() {
    let mut g = game(&["Pact of the Titan"], &["Mountain"; 5]);
    cast(&mut g, One, "Pact of the Titan", Target::None);
    let mut countered = g.clone();
    countered
        .player_mut(Two)
        .hand
        .push(card("Pact of Negation"));
    let target = Target::Spell(countered.top_spell_id().unwrap());
    cast(&mut countered, Two, "Pact of Negation", target);
    countered.resolve_stack().unwrap();
    next_upkeep(&mut countered, Two);
    assert_eq!(
        countered.pending_pact_payment().unwrap().1.printed(),
        "3 U U"
    );
    countered
        .player_mut(Two)
        .put_in_play(card("Platinum Angel"));
    countered.resolve_pact_payment(false).unwrap();
    assert_eq!(countered.outcome, Outcome::InProgress);
    next_upkeep(&mut countered, One);
    assert_eq!(countered.stack_size(), 0);
    g.resolve_top().unwrap();
    next_upkeep(&mut g, One);
    g.resolve_pact_payment(false).unwrap();
    assert_eq!(g.outcome, Outcome::Win(Two));
    assert!(g.player(One).battlefield.iter().all(|b| !b.tapped));
}
#[test]
fn intervention_applies_to_one_chosen_source_one_time() {
    let mut g = game(&["Intervention Pact"], &[]);
    for _ in 0..2 {
        g.player_mut(Two).put_in_play(card("Mountain"));
        g.player_mut(Two).hand.push(card("Shock"));
    }
    cast(&mut g, Two, "Shock", Target::Player(One));
    let original = g.top_spell_id().unwrap();
    cast(&mut g, Two, "Shock", Target::Player(One));
    cast(&mut g, One, "Intervention Pact", Target::None);
    assert!(
        g.resolve_choosing_damage_source(Source::Spell(999))
            .is_err()
    );
    g.resolve_choosing_damage_source(Source::Spell(original))
        .unwrap();
    g.resolve_top().unwrap();
    assert_eq!(g.player(One).life, 18);
    g.resolve_top().unwrap();
    assert_eq!(g.player(One).life, 20);
    next_upkeep(&mut g, One);
    assert!(g.pending_pact_payment().is_some());
}
#[test]
fn next_upkeep_after_an_opponents_turn_can_spend_a_one_shot_artifact() {
    let mut g = game(
        &["Pact of the Titan"],
        &[
            "Mountain",
            "Mountain",
            "Mountain",
            "Mountain",
            "Lotus Petal",
        ],
    );
    g.active = Two;
    g.phase = Phase::Main2;
    assert_eq!(
        g.pact_problem(One, &g.player(One).hand[0], false),
        Some("pact-unpayable")
    );
    cast(&mut g, One, "Pact of the Titan", Target::None);
    g.resolve_top().unwrap();
    next_upkeep(&mut g, One);
    g.resolve_top().unwrap();
    assert_eq!(g.outcome, Outcome::InProgress);
    assert!(
        g.player(One)
            .graveyard
            .iter()
            .any(|c| c.name == "Lotus Petal")
    );
}

#[test]
fn main_phase_ai_casts_an_affordable_pact_and_skips_an_unpayable_one() {
    let mut g = game(&["Pact of the Titan"], &["Mountain"; 5]);
    assert!(g.cast_main(0, Target::Player(Two)).is_err());
    assert_eq!(crate::duel::choose_main_cast(&g), Some(CastFrom::Hand(0)));
    crate::duel::main_phase_with_limit(&mut g, Default::default(), 1).unwrap();
    assert!(g.player(One).battlefield.iter().any(|p| p.card.is_token));
    let g = game(&["Pact of the Titan"], &["Mountain"; 4]);
    assert_eq!(crate::duel::choose_main_cast(&g), None);
}

#[test]
fn chosen_permanent_shields_match_one_object_and_expire_at_cleanup() {
    let mut g = game(&["Intervention Pact"; 2], &[]);
    for _ in 0..2 {
        g.player_mut(Two).put_in_play(card("Prodigal Pyromancer"));
    }
    for p in &mut g.player_mut(Two).battlefield {
        p.summoning_sick = false;
    }
    let chosen = g.player(Two).battlefield[0].id;
    let other = g.player(Two).battlefield[1].id;
    let source = Source::Permanent {
        controller: Two,
        id: chosen,
    };
    cast(&mut g, One, "Intervention Pact", Target::None);
    g.resolve_choosing_damage_source(source).unwrap();
    g.activate_damage(Two, other, Target::Player(One)).unwrap();
    g.resolve_top().unwrap();
    assert_eq!(g.player(One).life, 19);
    g.activate_damage(Two, chosen, Target::Player(One)).unwrap();
    g.resolve_top().unwrap();
    assert_eq!(g.player(One).life, 20);
    cast(&mut g, One, "Intervention Pact", Target::None);
    g.resolve_choosing_damage_source(source).unwrap();
    next_upkeep(&mut g, Two);
    g.activate_damage(Two, chosen, Target::Player(One)).unwrap();
    g.resolve_top().unwrap();
    assert_eq!(g.player(One).life, 19);
}
