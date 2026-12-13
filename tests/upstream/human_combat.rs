use forge_native::{
    duel::parse_card,
    game::{
        Game, Player,
        Seat::{One, Two},
        depths::PermanentRef,
        human_combat::{Answer, Assignment, Defender, Prompt, View},
    },
};
use std::collections::HashMap;

const ATTACKER: &str = "Name:Attacker\nManaCost:1\nTypes:Creature Beast\nPT:3/3";
const TRAMPLER: &str = "Name:Trampler\nManaCost:1\nTypes:Creature Beast\nPT:5/5\nK:Trample";
const BIG: &str = "Name:Attacker\nManaCost:1\nTypes:Creature Beast\nPT:4/4";
const FIRST: &str = "Name:First Blocker\nManaCost:1\nTypes:Creature Bear\nPT:2/2";
const SECOND: &str = "Name:Second Blocker\nManaCost:1\nTypes:Creature Bear\nPT:2/2";
fn position(
    source: &'static str,
    blockers: usize,
) -> (Game<'static>, PermanentRef, Vec<PermanentRef>) {
    let mut active = Player::default();
    active.put_in_play(parse_card(source).unwrap());
    let mut defending = Player::default();
    for script in [FIRST, SECOND].into_iter().take(blockers) {
        defending.put_in_play(parse_card(script).unwrap());
    }
    let g = Game::new([active, defending]);
    let attacker = PermanentRef {
        controller: One,
        id: g.player(One).battlefield[0].id,
    };
    let blockers = g
        .player(Two)
        .battlefield
        .iter()
        .map(|b| PermanentRef {
            controller: Two,
            id: b.id,
        })
        .collect();
    (g, attacker, blockers)
}
fn split<'a>(source: PermanentRef, blockers: &'a [PermanentRef], damage: u16) -> Assignment<'a> {
    Assignment {
        source,
        blockers,
        damage,
        remaining_attackers: 0,
        defender: Some(Defender::Player(Two)),
        override_order: false,
    }
}
fn unexpected(_: &Prompt) -> Option<Answer> {
    panic!("unexpected human combat damage prompt")
}

#[test]
fn assignAllCombatDamageToTheOnlyBlockerWithoutAskingThePlayer() {
    let (g, a, bs) = position(ATTACKER, 1);
    assert_eq!(
        g.assign_combat_damage(split(a, &bs, 3), unexpected)
            .unwrap(),
        Some(HashMap::from([(Some(bs[0]), 3)]))
    );
}
#[test]
fn assignAllCombatDamageToTheDefenderWhenUnblockedWithoutAskingThePlayer() {
    let (g, a, bs) = position(ATTACKER, 0);
    assert_eq!(
        g.assign_combat_damage(split(a, &bs, 3), unexpected)
            .unwrap(),
        Some(HashMap::from([(None, 3)]))
    );
}
#[test]
fn notAskThePlayerWhenATramplerHasNoDefenderToTrampleOver() {
    let (g, a, bs) = position(TRAMPLER, 1);
    let mut req = split(a, &bs, 5);
    req.defender = None;
    assert_eq!(
        g.assign_combat_damage(req, unexpected).unwrap(),
        Some(HashMap::from([(Some(bs[0]), 5)]))
    );
}
#[test]
fn askThePlayerWhenATramplerIsBlocked() {
    let (g, a, bs) = position(TRAMPLER, 1);
    let mut prompts = vec![];
    g.assign_combat_damage(split(a, &bs, 5), |p| {
        prompts.push(p.clone());
        Some(Answer::new())
    })
    .unwrap();
    assert_eq!(
        prompts,
        [Prompt {
            attacker: g.player(One).battlefield[0].card.game_id.unwrap(),
            blockers: vec![g.player(Two).battlefield[0].card.game_id.unwrap()],
            damage: 5,
            defender: Some(Defender::Player(Two)),
            override_order: false,
            may_skip: false
        }]
    );
}
#[test]
fn askThePlayerWhenSeveralCreaturesBlock() {
    let (g, a, bs) = position(BIG, 2);
    let mut lists = vec![];
    g.assign_combat_damage(split(a, &bs, 4), |p| {
        lists.push(p.blockers.clone());
        Some(Answer::new())
    })
    .unwrap();
    assert_eq!(
        lists,
        [g.player(Two)
            .battlefield
            .iter()
            .map(|b| b.card.game_id.unwrap())
            .collect::<Vec<_>>()]
    );
}
#[test]
fn mapThePlayersAnswerBackToEngineCardsWithANullKeyForTheDefender() {
    let (g, a, bs) = position(TRAMPLER, 1);
    let result = g
        .assign_combat_damage(split(a, &bs, 5), |p| {
            Some(HashMap::from([
                (Some(View::Card(p.blockers[0])), 2),
                (None, 3),
            ]))
        })
        .unwrap();
    assert_eq!(result, Some(HashMap::from([(Some(bs[0]), 2), (None, 3)])));
}
#[test]
fn dropAnswerEntriesForCardsThatAreNotBlockers() {
    let (g, a, bs) = position(TRAMPLER, 1);
    let result = g
        .assign_combat_damage(split(a, &bs, 5), |p| {
            Some(HashMap::from([
                (Some(View::Card(p.blockers[0])), 2),
                (Some(View::Card(p.attacker)), 3),
            ]))
        })
        .unwrap();
    assert_eq!(result, Some(HashMap::from([(Some(bs[0]), 2)])));
}
#[test]
fn returnNullWhenThePlayerGivesNoAnswer() {
    let (g, a, bs) = position(TRAMPLER, 1);
    assert_eq!(
        g.assign_combat_damage(split(a, &bs, 5), |_| None).unwrap(),
        None
    );
}
