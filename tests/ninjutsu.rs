use forge_native::{
    catalog::Catalog,
    duel::{AiPolicy, PriorityPlay, choose_priority_play, parse_card},
    game::{
        Attack, Card, CastFrom, Destination, Game, GameLogEntry, Outcome, Phase, Player,
        Seat::{One, Two},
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
    p.library = vec![card("Forest"), card("Hill Giant")];
    p
}
fn begin(g: &mut Game, blocks: Vec<Vec<usize>>) {
    g.phase = Phase::Combat;
    let attackers: Vec<_> = (0..blocks.len()).collect();
    g.begin_attacks(&attackers, |_| true).unwrap();
    let blocks: Vec<_> = blocks
        .into_iter()
        .enumerate()
        .map(|(attacker, blockers)| Attack { attacker, blockers })
        .collect();
    g.declare_blocks(&blocks).unwrap();
}
#[test]
fn the_return_is_paid_before_priority_and_a_counter_leaves_the_ninja_in_hand() {
    let mut g = Game::new([
        player(
            &["Grizzly Bears", "Island", "Island"],
            &["Ninja of the Deep Hours"],
        ),
        player(&["Island"], &["Stifle"]),
    ]);
    let bear = g.player(One).battlefield[0].id;
    g.phase = Phase::Combat;
    g.begin_attacks(&[0], |_| true).unwrap();
    assert!(g.activate_ninjutsu(One, CastFrom::Hand(0), bear).is_err());
    g.declare_blocks(&[Attack {
        attacker: 0,
        blockers: vec![],
    }])
    .unwrap();
    g.activate_ninjutsu(One, CastFrom::Hand(0), bear).unwrap();
    assert_eq!(g.player(One).hand[1].name, "Grizzly Bears");
    assert!(g.ninjutsu_revealed(One, &g.player(One).hand[0]));
    assert!(g.player(One).battlefield.iter().all(|b| b.tapped));
    let target = g.stack_targets().next_back().unwrap().1;
    g.cast_with_priority(Two, CastFrom::Hand(0), target, 0)
        .unwrap();
    g.resolve_stack().unwrap();
    assert!(!g.ninjutsu_revealed(One, &g.player(One).hand[0]));
    g.pass_blocker_priority().unwrap();
    assert_eq!(g.player(Two).life, 20);
}
#[test]
fn two_activations_return_two_attackers_but_only_one_ninja_enters() {
    let mut g = Game::new([
        player(
            &[
                "Grizzly Bears",
                "Llanowar Elves",
                "Island",
                "Island",
                "Island",
                "Island",
            ],
            &["Ninja of the Deep Hours"],
        ),
        Player::default(),
    ]);
    begin(&mut g, vec![vec![], vec![]]);
    for id in g.unblocked_attackers(One).collect::<Vec<_>>() {
        g.activate_ninjutsu(One, CastFrom::Hand(0), id).unwrap();
    }
    assert_eq!(g.stack_size(), 2);
    g.resolve_stack().unwrap();
    assert_eq!(g.unblocked_attackers(One).count(), 1);
    assert!(g.player(One).battlefield.last().unwrap().tapped);
    assert!(g.player(One).battlefield.last().unwrap().summoning_sick);
    g.advance_combat_damage().unwrap();
    assert_eq!(g.player(Two).life, 18);
    assert_eq!(g.stack_size(), 1);
    g.resolve_optional_combat_draw(false).unwrap();
    assert_eq!(g.player(One).hand.len(), 2);
}
#[test]
fn hidden_hand_samples_keep_the_revealed_ninja_until_its_ability_resolves() {
    let mut g = Game::new([
        player(
            &["Grizzly Bears", "Island", "Island"],
            &["Ninja of the Deep Hours", "Swamp"],
        ),
        Player::default(),
    ]);
    begin(&mut g, vec![vec![]]);
    let ninja = g.player(One).hand[0].game_id;
    g.activate_ninjutsu(One, CastFrom::Hand(0), g.player(One).battlefield[0].id)
        .unwrap();
    for seed in 1..=32 {
        let mut rollout = g.sample_hidden_for(Two, seed);
        let hand = &rollout.player(One).hand;
        assert_eq!(hand.len(), 3);
        assert_eq!(hand[0].game_id, ninja);
        assert!(rollout.ninjutsu_revealed(One, &hand[0]));
        assert_eq!(rollout.player(One).library.len(), 2);
        rollout.resolve_stack().unwrap();
        assert_eq!(
            rollout.player(One).battlefield.last().unwrap().card.game_id,
            ninja
        );
    }
    assert_eq!(g.stack_size(), 1);
}
#[test]
fn a_ninja_that_leaves_hand_and_returns_is_a_different_object() {
    let mut g = Game::new([
        player(
            &["Grizzly Bears", "Island", "Island"],
            &["Ninja of the Deep Hours"],
        ),
        Player::default(),
    ]);
    begin(&mut g, vec![vec![]]);
    let bear = g.player(One).battlefield[0].id;
    g.activate_ninjutsu(One, CastFrom::Hand(0), bear).unwrap();
    let original = g.player(One).hand[0].game_id;
    g.put_from_hand_onto_battlefield(One, 0).unwrap();
    let ninja = g.player(One).battlefield.last().unwrap().id;
    g.move_from_battlefield(One, ninja, Destination::Hand)
        .unwrap();
    assert_eq!(g.player(One).hand.last().unwrap().game_id, original);
    assert!(!g.ninjutsu_revealed(One, g.player(One).hand.last().unwrap()));
    g.resolve_stack().unwrap();
    assert_eq!(g.unblocked_attackers(One).count(), 0);
    assert_eq!(g.player(One).hand.len(), 2);
}
#[test]
fn removing_a_blocker_does_not_make_its_attacker_unblocked() {
    let mut g = Game::new([
        player(
            &["Grizzly Bears", "Island", "Island"],
            &["Ninja of the Deep Hours"],
        ),
        player(&["Hill Giant"], &[]),
    ]);
    begin(&mut g, vec![vec![0]]);
    let bear = g.player(One).battlefield[0].id;
    let giant = g.player(Two).battlefield[0].id;
    g.move_from_battlefield(Two, giant, Destination::Hand)
        .unwrap();
    assert!(g.activate_ninjutsu(One, CastFrom::Hand(0), bear).is_err());
    assert!(g.player(One).battlefield[1..].iter().all(|b| !b.tapped));
}
#[test]
fn a_ninja_entering_after_first_strike_deals_regular_damage_without_a_new_attack_trigger() {
    let mut g = Game::new([
        player(
            &["White Knight", "Island", "Island"],
            &["Ninja of the Deep Hours"],
        ),
        Player::default(),
    ]);
    begin(&mut g, vec![vec![]]);
    g.advance_combat_damage().unwrap();
    assert_eq!(g.player(Two).life, 18);
    g.activate_ninjutsu(One, CastFrom::Hand(0), g.player(One).battlefield[0].id)
        .unwrap();
    g.resolve_stack().unwrap();
    g.advance().unwrap();
    assert_eq!(g.player(Two).life, 16);
    g.resolve_optional_combat_draw(true).unwrap();
    assert_eq!(g.player(One).hand.last().unwrap().name, "Hill Giant");
    g.advance().unwrap();
    assert_eq!(g.phase, Phase::CombatEnd);
}
#[test]
fn commander_ninjutsu_keeps_cast_count_and_reveals_once_for_each_connecting_ninja() {
    let mut g = Game::commander_game(
        [
            player(
                &["Grizzly Bears", "Ninja of the New Moon", "Island", "Swamp"],
                &[],
            ),
            Player::default(),
        ],
        [
            vec![card("Yuriko, the Tiger's Shadow")],
            vec![card("Isamaru, Hound of Konda")],
        ],
    )
    .unwrap();
    begin(&mut g, vec![vec![], vec![]]);
    let bear = g.player(One).battlefield[0].id;
    g.activate_ninjutsu(One, CastFrom::Command(0), bear)
        .unwrap();
    g.resolve_stack().unwrap();
    assert_eq!(g.player(One).commanders[0].command_casts, 0);
    g.advance_combat_damage().unwrap();
    assert_eq!(g.stack_size(), 2);
    assert_eq!(g.player(Two).life, 33);
    g.resolve_stack().unwrap();
    assert_eq!(g.player(Two).life, 29);
    assert!(g.player(One).library.is_empty());
    assert_eq!(g.outcome, Outcome::InProgress);
    assert!(
        g.game_log(forge_native::game::GameLogVerbosity::High)
            .any(|l| matches!(l,GameLogEntry::Revealed{player:One,name} if name=="Hill Giant"))
    );
}
#[test]
fn the_end_of_combat_still_allows_ninjutsu_and_the_ninja_deals_no_extra_damage() {
    let mut g = Game::new([
        player(
            &["Grizzly Bears", "Island", "Island"],
            &["Ninja of the Deep Hours"],
        ),
        Player::default(),
    ]);
    begin(&mut g, vec![vec![]]);
    let bear = g.player(One).battlefield[0].id;
    g.pass_blocker_priority().unwrap();
    assert_eq!(g.phase, Phase::CombatEnd);
    assert_eq!(g.player(Two).life, 18);
    g.activate_ninjutsu(One, CastFrom::Hand(0), bear).unwrap();
    g.resolve_stack().unwrap();
    assert_eq!(g.unblocked_attackers(One).count(), 1);
    g.advance().unwrap();
    assert_eq!(g.unblocked_attackers(One).count(), 0);
    assert_eq!(g.player(Two).life, 18);
}
#[test]
fn the_ai_can_replace_an_unblocked_attacker_for_lethal() {
    let mut opp = Player::default();
    opp.life = 6;
    let mut g = Game::new([
        player(
            &["Llanowar Elves", "Island", "Swamp", "Swamp", "Swamp"],
            &["Ninja of the New Moon"],
        ),
        opp,
    ]);
    begin(&mut g, vec![vec![]]);
    let elf = g.player(One).battlefield[0].id;
    assert_eq!(
        choose_priority_play(&mut g, One, AiPolicy::default()),
        Some(PriorityPlay::Ninjutsu {
            source: CastFrom::Hand(0),
            attacker: elf
        })
    );
    g.activate_ninjutsu(One, CastFrom::Hand(0), elf).unwrap();
    g.resolve_stack().unwrap();
    g.pass_blocker_priority().unwrap();
    assert_eq!(g.outcome, Outcome::Win(One));
}

#[test]
fn a_creature_entering_attacking_does_not_trigger_hellrider_again() {
    let mut p = player(
        &["Grizzly Bears", "Hellrider", "Island", "Island"],
        &["Ninja of the Deep Hours"],
    );
    p.battlefield[1].tapped = true;
    let mut g = Game::new([p, Player::default()]);
    begin(&mut g, vec![vec![]]);
    assert_eq!(g.player(Two).life, 19);
    let attacker = g.unblocked_attackers(One).next().unwrap();
    g.activate_ninjutsu(One, CastFrom::Hand(0), attacker)
        .unwrap();
    g.resolve_stack().unwrap();
    assert_eq!(g.player(Two).life, 19);
    g.pass_blocker_priority().unwrap();
    assert_eq!(g.player(Two).life, 17);
}
#[test]
fn the_ai_attacks_into_a_larger_blocker_when_hellriders_trigger_wins_before_blocks() {
    let mut p = player(&["Hellrider", "Raging Goblin"], &[]);
    p.battlefield[0].tapped = true;
    let mut q = player(&["Hill Giant"], &[]);
    q.life = 1;
    let mut g = Game::new([p, q]);
    g.phase = Phase::Combat;
    let attacks = forge_native::duel::choose_attackers(&g, One);
    assert_eq!(attacks, vec![1]);
    g.begin_attacks(&attacks, |_| true).unwrap();
    assert_eq!(g.outcome, Outcome::Win(One));
    assert!(!g.player(Two).battlefield[0].tapped);
}
