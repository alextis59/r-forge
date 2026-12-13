use forge_native::{
    duel::parse_card,
    game::{
        Attack, CombatStep, Game, Phase, Player,
        Seat::{One, Two},
        human_combat::{Answer, View},
    },
};
const TRAMPLER: &str = "Name:Trampler\nManaCost:1\nTypes:Creature Beast\nPT:5/5\nK:Trample";
const BLOCKER: &str = "Name:Bear\nManaCost:1\nTypes:Creature Bear\nPT:2/2";
fn blocks(n: usize) -> Game<'static> {
    let mut active = Player::default();
    let mut defending = Player::default();
    for _ in 0..n {
        active.put_in_play(parse_card(TRAMPLER).unwrap());
        defending.put_in_play(parse_card(BLOCKER).unwrap());
    }
    let mut g = Game::new([active, defending]);
    g.phase = Phase::Combat;
    g.begin_attacks(&(0..n).collect::<Vec<_>>(), |_| true)
        .unwrap();
    let blockers: Vec<_> = (0..n)
        .map(|i| Attack {
            attacker: i,
            blockers: vec![i],
        })
        .collect();
    g.declare_blocks(&blockers).unwrap();
    g
}
#[test]
fn player_may_overassign_a_blocker_and_can_retry_an_illegal_or_absent_answer() {
    let mut g = blocks(1);
    assert!(g.advance_combat_damage_with(|_| None).is_err());
    assert!(
        g.advance_combat_damage_with(|p| Some(Answer::from([
            (Some(View::Card(p.blockers[0])), 1),
            (None, 4)
        ])))
        .is_err()
    );
    assert!(
        g.advance_combat_damage_with(|_| Some(Answer::new()))
            .is_err()
    );
    assert_eq!(g.combat_step, CombatStep::DeclareBlockers);
    assert_eq!(g.player(Two).life, 20);
    assert_eq!(g.player(Two).battlefield[0].marked_damage(), 0);
    g.advance_combat_damage_with(|p| {
        Some(Answer::from([
            (Some(View::Card(p.blockers[0])), 4),
            (Some(View::Defender), 1),
        ]))
    })
    .unwrap();
    assert_eq!(g.player(Two).life, 19);
    assert_eq!(g.player(One).battlefield[0].marked_damage(), 2);
    assert!(g.player(Two).battlefield.is_empty());
}
#[test]
fn skipping_the_first_attacker_collects_the_second_assignment_before_returning_to_it() {
    let mut g = blocks(2);
    let first = g.player(One).battlefield[0].card.game_id.unwrap();
    let second = g.player(One).battlefield[1].card.game_id.unwrap();
    let mut seen = vec![];
    g.advance_combat_damage_with(|p| {
        seen.push((p.attacker, p.may_skip));
        assert!(p.override_order);
        if seen.len() == 1 {
            return None;
        }
        Some(Answer::from([
            (Some(View::Card(p.blockers[0])), 3),
            (None, 2),
        ]))
    })
    .unwrap();
    assert_eq!(seen, [(first, true), (second, true), (first, false)]);
    assert_eq!(g.player(Two).life, 16);
    assert_eq!(g.player(Two).graveyard.len(), 2);
}
