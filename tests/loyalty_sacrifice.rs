use forge_native::{
    catalog::Catalog,
    duel::parse_card,
    game::{
        Card, Game, Phase, Player,
        Seat::{One, Two},
        loyalty::{LossChoice, Play, Targets},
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
fn activate(
    ability: usize,
    p: Player<'static>,
    q: Player<'static>,
    target: Targets,
) -> Game<'static> {
    let mut p = p;
    p.put_in_play(card("Liliana of the Veil"));
    let walker = p.battlefield.last_mut().unwrap();
    walker.loyalty_counters = 6;
    let source = walker.id;
    let mut g = Game::new([p, q]);
    g.phase = Phase::Main1;
    g.check_state_effects();
    g.activate_loyalty(
        One,
        Play {
            source,
            ability,
            x: 0,
            targets: target,
        },
    )
    .unwrap();
    g
}
#[test]
fn players_choose_their_own_discards_with_empty_hands_and_madness() {
    let (mut p, mut q) = (Player::default(), Player::default());
    p.hand = [card("Forest"), card("Fiery Temper")].into();
    q.hand.push(card("Island"));
    let mut g = activate(0, p, q, Targets::None);
    for invalid in [[None, Some(0)], [Some(0), None], [Some(1), Some(1)]] {
        assert!(
            g.resolve_loyalty_loss(LossChoice::Discards(invalid))
                .is_err()
        );
        assert_eq!(g.stack_size(), 1);
        assert!(g.player(One).graveyard.is_empty());
    }
    g.resolve_loyalty_loss(LossChoice::Discards([Some(1), Some(0)]))
        .unwrap();
    assert_eq!(g.player(One).hand[0].name, "Forest");
    assert_eq!(g.player(One).exile[0].name, "Fiery Temper");
    assert_eq!(g.player(Two).graveyard[0].name, "Island");
    assert_eq!(g.stack_size(), 1);
    let mut g = activate(0, Player::default(), Player::default(), Targets::None);
    g.resolve_loyalty_loss(LossChoice::Discards([None, None]))
        .unwrap();
    assert_eq!(g.stack_size(), 0);
}
#[test]
fn edict_targets_a_player_and_that_player_selects_the_sacrifice_as_it_resolves() {
    let mut q = Player::default();
    for n in ["Forest", "Slippery Bogle", "Hill Giant"] {
        q.put_in_play(card(n));
    }
    let mut g = activate(1, Player::default(), q, Targets::Player(Two));
    let land = g.player(Two).battlefield[0].id;
    let hexproof = g.player(Two).battlefield[1].id;
    for invalid in [None, Some(land)] {
        assert!(
            g.resolve_loyalty_loss(LossChoice::Creature(invalid))
                .is_err()
        );
        assert_eq!(g.stack_size(), 1);
    }
    g.resolve_loyalty_loss(LossChoice::Creature(Some(hexproof)))
        .unwrap();
    assert_eq!(g.player(Two).graveyard[0].name, "Slippery Bogle");
    let mut empty = activate(
        1,
        Player::default(),
        Player::default(),
        Targets::Player(One),
    );
    empty
        .resolve_loyalty_loss(LossChoice::Creature(None))
        .unwrap();
    assert_eq!(empty.stack_size(), 0);
}

#[test]
fn chosen_pile_leaves_simultaneously_and_undying_uses_the_previous_battlefield() {
    let mut q = Player::default();
    for n in ["Mikaeus, the Unhallowed", "Grizzly Bears", "Forest"] {
        q.put_in_play(card(n));
    }
    let mut g = activate(2, Player::default(), q, Targets::Player(Two));
    let board = &g.player(Two).battlefield;
    let (lord, bear, forest) = (board[0].id, board[1].id, board[2].id);
    assert!(g.player(One).battlefield.is_empty());
    for first in [&[lord, lord][..], &[u64::MAX]] {
        assert!(
            g.resolve_loyalty_loss(LossChoice::Piles {
                first,
                sacrifice_first: false
            })
            .is_err()
        );
        assert_eq!(g.stack_size(), 1);
    }
    for (pile, first) in [(vec![lord, bear], true), (vec![forest], false)] {
        let mut game = g.clone();
        game.resolve_loyalty_loss(LossChoice::Piles {
            first: &pile,
            sacrifice_first: first,
        })
        .unwrap();
        assert_eq!(game.player(Two).battlefield.len(), 1);
        assert_eq!(game.player(Two).graveyard.len(), 2);
        game.resolve_stack().unwrap();
        assert!(
            game.player(Two)
                .battlefield
                .iter()
                .any(|b| b.card.name == "Grizzly Bears" && b.plus_one_counters == 1)
        );
    }
    g.resolve_loyalty_loss(LossChoice::Piles {
        first: &[],
        sacrifice_first: true,
    })
    .unwrap();
    assert!(g.player(Two).graveyard.is_empty());
}
