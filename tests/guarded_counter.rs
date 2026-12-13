use forge_native::{
    catalog::Catalog,
    duel::{PriorityPlay, parse_card, simulation_plan},
    game::{
        Card, CastFrom, Game, Outcome, Phase, Player,
        Seat::{One, Two},
        Target,
    },
};
use std::sync::OnceLock;
fn card(name: &str) -> Card<'static> {
    static C: OnceLock<Catalog> = OnceLock::new();
    parse_card(
        C.get_or_init(|| Catalog::installed().unwrap())
            .get(name)
            .unwrap(),
    )
    .unwrap()
}
fn refill(hand: usize, library: usize) -> Game<'static> {
    let mut p = Player::default();
    p.hand = vec![card("Island"); hand];
    p.hand.push(card("Kozilek, the Great Distortion"));
    p.library = vec![card("Forest"); library];
    let mut q = Player::default();
    q.hand = vec![card("Counterspell"), card("Stifle")];
    let mut g = Game::new([p, q]);
    g.phase = Phase::Main1;
    g.cast_without_paying(One, hand, Target::None).unwrap();
    g
}
#[test]
fn cast_refill_counts_at_cast_and_again_at_resolution() {
    let mut g = refill(5, 8);
    assert_eq!(g.stack_size(), 2);
    g.draw_cards(One, 1);
    g.resolve_top().unwrap();
    assert_eq!(g.player(One).library.len(), 6);
    assert_eq!(g.player(One).hand.len(), 7);
    g.resolve_stack().unwrap();
    assert_eq!(
        g.player(One).battlefield[0].card.name,
        "Kozilek, the Great Distortion"
    );
    let mut full = refill(4, 8);
    full.draw_cards(One, 4);
    full.resolve_top().unwrap();
    assert_eq!(full.player(One).hand.len(), 8);
    assert_eq!(refill(7, 8).stack_size(), 1);
    let mut empty = refill(2, 4);
    empty.resolve_top().unwrap();
    assert_eq!(empty.outcome, Outcome::Win(Two));
}
#[test]
fn countering_the_creature_and_stifling_its_trigger_are_independent() {
    let mut g = refill(1, 9);
    let mut stifled = g.clone();
    let trigger = stifled.stack_targets().next_back().unwrap().1;
    stifled.cast_without_paying(Two, 1, trigger).unwrap();
    stifled.resolve_stack().unwrap();
    assert_eq!(stifled.player(One).hand.len(), 1);
    assert_eq!(stifled.player(One).battlefield.len(), 1);
    g.cast_without_paying(Two, 0, Target::Spell(g.top_spell_id().unwrap()))
        .unwrap();
    g.resolve_stack().unwrap();
    assert_eq!(g.player(One).hand.len(), 7);
    assert!(g.player(One).battlefield.is_empty());
}
fn board(hand: &[&str], threat: &str) -> Game<'static> {
    let mut p = Player::default();
    p.put_in_play(card("Kozilek, the Great Distortion"));
    p.hand = hand.iter().map(|n| card(n)).collect();
    let mut q = Player::default();
    p.ai_mode = forge_native::deck_ai::AiMode::FullSimulation;
    q.hand = vec![card(threat)];
    q.library = vec![card("Forest"); 4];
    for _ in 0..3 {
        q.put_in_play(card("Mountain"));
    }
    let mut g = Game::with_starting_player([p, q], Two);
    g.phase = Phase::Main1;
    g
}
#[test]
fn printed_counter_requires_an_exact_payment_even_for_spells_with_x() {
    let mut g = board(
        &["Forest", "Rampant Growth", "Grizzly Bears", "Divination"],
        "Blaze",
    );
    g.cast_with_priority(Two, CastFrom::Hand(0), Target::Player(One), 2)
        .unwrap();
    let target = Target::Spell(g.top_spell_id().unwrap());
    assert_eq!(g.targeted_spell_mana_value(target), Some(3));
    assert!(g.activate_discard_counter(One, 0, target, 0).is_err());
    assert_eq!(g.player(One).hand.len(), 4);
    assert_eq!(g.stack_size(), 1);
    assert_eq!(g.choose_mv_discard(One, target, 1, &[3]), None);
    g.activate_discard_counter(One, 0, target, 3).unwrap();
    assert_eq!(g.player(One).graveyard[0].name, "Divination");
    g.resolve_stack().unwrap();
    assert_eq!(g.player(One).life, 20);
    assert_eq!(g.player(Two).graveyard[0].name, "Blaze");
}
#[test]
fn discovery_responds_to_a_lethal_spell_and_leaves_a_harmless_spell_alone() {
    let mut g = board(&["Forest", "Ponder", "Grizzly Bears"], "Lightning Bolt");
    g.set_life_total(One, 3);
    g.cast_without_paying(Two, 0, Target::Player(One)).unwrap();
    assert!(matches!(
        simulation_plan(&g, One).decisions[0].action,
        PriorityPlay::DiscardCounter { discard: 1, .. }
    ));
    g.resolve_with_responses().unwrap();
    assert_eq!(g.player(One).life, 3);
    assert_eq!(g.player(One).graveyard[0].name, "Ponder");
    let mut idle = board(&["Opt"], "Ponder");
    idle.cast_without_paying(Two, 0, Target::None).unwrap();
    assert!(simulation_plan(&idle, One).decisions.is_empty());
}
#[test]
fn the_controller_may_pay_to_target_an_uncounterable_spell() {
    let mut g = board(&["Divination"], "Great Sable Stag");
    g.cast_without_paying(Two, 0, Target::None).unwrap();
    let target = Target::Spell(g.top_spell_id().unwrap());
    g.activate_discard_counter(One, 0, target, 0).unwrap();
    g.resolve_stack().unwrap();
    assert_eq!(g.player(One).graveyard[0].name, "Divination");
    assert_eq!(
        g.player(Two).battlefield.last().unwrap().card.name,
        "Great Sable Stag"
    );
}

#[test]
fn the_default_flat_monte_carlo_profile_can_discover_the_counter_with_broad_discovery_off() {
    let mut p = Player::default();
    p.put_in_play(card("Kozilek, the Great Distortion"));
    p.hand.push(card("Ponder"));
    p.life = 3;
    p.monte_carlo.set_enabled_override(Some(true));
    let mut q = Player::default();
    q.hand.push(card("Lightning Bolt"));
    let mut g = Game::with_starting_player([p, q], Two);
    g.phase = Phase::Main1;
    g.cast_without_paying(Two, 0, Target::Player(One)).unwrap();
    g.resolve_with_responses().unwrap();
    assert_eq!(g.player(One).life, 3);
    assert_eq!(g.player(One).graveyard[0].name, "Ponder");
    assert_eq!(g.player(Two).graveyard[0].name, "Lightning Bolt");
}
