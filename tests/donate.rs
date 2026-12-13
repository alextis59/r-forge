use forge_native::{
    catalog::Catalog,
    duel::parse_card,
    game::{
        Card, CastFrom, Destination, Game, Outcome, Phase, Player,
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
    p.hand.extend(hand.iter().map(|n| card(n)));
    p.library = vec![card("Island"); 12];
    p
}
fn main_game(p: Player<'static>, q: Player<'static>) -> Game<'static> {
    let mut g = Game::before_first_upkeep([p, q], One);
    g.phase = Phase::Main1;
    g
}
#[test]
fn gifts_announce_both_targets_and_recheck_control() {
    for spell in ["Donate", "Harmless Offering"] {
        let land = if spell == "Donate" {
            "Island"
        } else {
            "Mountain"
        };
        let mut g = main_game(
            player(&[land, land, land, "Grizzly Bears"], &[spell]),
            player(&["Forest"], &[]),
        );
        let from = CastFrom::Hand(0);
        let gift = |recipient, controller, id| Target::Gift {
            recipient,
            permanent: PermanentRef { controller, id },
        };
        assert!(g.cast_from(from, gift(Two, Two, 0)).is_err());
        let target = g.player(One).battlefield[3].id;
        if spell == "Harmless Offering" {
            assert!(g.cast_from(from, gift(One, One, target)).is_err());
        }
        g.cast_from(from, gift(Two, One, target)).unwrap();
        g.move_from_battlefield(One, target, Destination::Hand)
            .unwrap();
        g.resolve_stack().unwrap();
        assert_eq!(g.player(One).hand[0].name, "Grizzly Bears");
        assert_eq!(g.player(Two).battlefield.len(), 1);
        assert_eq!(g.player(One).graveyard[0].name, spell);
    }
}
#[test]
fn repeals_x_is_checked_before_payment_and_draw_requires_a_legal_target() {
    let mut q = player(&["Illusions of Grandeur"], &[]);
    q.life = 30;
    let mut g = main_game(player(&["Island"; 5], &["Repeal"]), q);
    let target = Target::Creature {
        controller: Two,
        id: g.player(Two).battlefield[0].id,
    };
    assert!(g.cast_from_x(CastFrom::Hand(0), target, 3).is_err());
    assert!(g.player(One).battlefield.iter().all(|b| !b.tapped));
    g.cast_from_x(CastFrom::Hand(0), target, 4).unwrap();
    g.move_from_battlefield(Two, 0, Destination::Exile).unwrap();
    // Let the leave trigger resolve before the now targetless Repeal.
    g.resolve_stack().unwrap();
    assert!(g.player(One).hand.is_empty());
    assert_eq!(g.player(One).graveyard[0].name, "Repeal");
    assert_eq!(g.outcome, Outcome::InProgress);
}
#[test]
fn copying_donate_chooses_both_targets_for_the_copys_controller() {
    let mut g = main_game(
        player(
            &["Island", "Island", "Island", "Grizzly Bears"],
            &["Donate"],
        ),
        player(&["Island", "Island", "Wind Drake"], &["Twincast"]),
    );
    let source = CastFrom::Hand(0);
    g.cast_from(
        source,
        Target::Gift {
            recipient: Two,
            permanent: PermanentRef {
                controller: One,
                id: 3,
            },
        },
    )
    .unwrap();
    let donate = g.top_spell_id().unwrap();
    g.cast_with_priority(Two, source, Target::Spell(donate), 0)
        .unwrap();
    let drake = Target::Creature {
        controller: Two,
        id: 2,
    };
    assert!(
        g.resolve_copy_spell_targets(&[drake, Target::Player(One)])
            .is_err()
    );
    g.resolve_copy_spell_targets(&[Target::Player(One), drake])
        .unwrap();
    g.resolve_top().unwrap();
    assert!(
        g.player(One)
            .battlefield
            .iter()
            .any(|b| b.card.name == "Wind Drake" && b.card.owner == Some(Two))
    );
    g.resolve_stack().unwrap();
    assert!(
        g.player(Two)
            .battlefield
            .iter()
            .any(|b| b.card.name == "Grizzly Bears" && b.card.owner == Some(One))
    );
}
#[test]
fn chain_copies_belong_to_each_payer_and_never_return_to_hand() {
    let mut g = main_game(
        player(&["Island", "Forest", "Grizzly Bears"], &["Chain of Vapor"]),
        player(&["Mountain", "Wind Drake"], &[]),
    );
    let t = |controller, id| Target::Creature { controller, id };
    g.cast_from(CastFrom::Hand(0), t(Two, 1)).unwrap();
    assert!(
        g.resolve_chain_of_vapor(Some((1, Some(t(One, 2)))))
            .is_err()
    );
    assert!(
        g.resolve_chain_of_vapor(Some((0, Some(t(One, 0)))))
            .is_err()
    );
    assert_eq!(g.stack_size(), 1);
    g.resolve_chain_of_vapor(Some((0, Some(t(One, 2)))))
        .unwrap();
    assert_eq!(g.player(Two).hand[0].name, "Wind Drake");
    assert_eq!(g.stack_targets().next_back().unwrap().0, Two);
    g.resolve_chain_of_vapor(Some((1, None))).unwrap();
    assert_eq!(g.player(One).hand[0].name, "Grizzly Bears");
    assert_eq!(g.stack_size(), 0);
    assert_eq!(
        g.player(Two)
            .graveyard
            .iter()
            .map(|c| c.name)
            .collect::<Vec<_>>(),
        ["Mountain"]
    );
    assert_eq!(
        g.player(One)
            .graveyard
            .iter()
            .map(|c| c.name)
            .collect::<Vec<_>>(),
        ["Chain of Vapor", "Forest"]
    );
}
#[test]
fn embargo_locks_nonlands_on_either_players_untap_and_life_loss_uses_the_stack() {
    let mut p = player(&["Embargo", "Grizzly Bears", "Island"], &[]);
    let mut q = player(&["Wind Drake", "Mountain"], &[]);
    for b in p.battlefield.iter_mut().chain(&mut q.battlefield) {
        b.tapped = true;
    }
    let mut g = main_game(p, q);
    g.phase = Phase::End;
    g.advance().unwrap();
    assert!(g.player(Two).battlefield[0].tapped);
    assert!(!g.player(Two).battlefield[1].tapped);
    assert_eq!(g.stack_size(), 0);
    g.phase = Phase::End;
    g.advance().unwrap();
    assert_eq!(g.player(One).life, 20);
    assert_eq!(g.stack_size(), 1);
    assert!(g.player(One).battlefield[1].tapped);
    assert!(!g.player(One).battlefield[2].tapped);
    g.move_from_battlefield(One, 0, Destination::Graveyard)
        .unwrap();
    g.resolve_top().unwrap();
    assert_eq!(g.player(One).life, 18);
}
#[test]
fn channel_is_colorless_spends_only_the_life_needed_and_expires_at_cleanup() {
    let mut g = main_game(
        player(
            &["Forest", "Forest", "Island"],
            &["Channel", "Hill Giant", "Sapphire Medallion"],
        ),
        player(&[], &[]),
    );
    g.cast_from(CastFrom::Hand(0), Target::None).unwrap();
    g.resolve_top().unwrap();
    assert!(g.cast_from(CastFrom::Hand(0), Target::None).is_err());
    assert_eq!(g.player(One).life, 20);
    g.cast_from(CastFrom::Hand(1), Target::None).unwrap();
    g.resolve_top().unwrap();
    assert_eq!(g.player(One).life, 19);
    g.activate_channel_mana(One).unwrap();
    assert_eq!(g.player(One).mana_pool, [32]);
    g.phase = Phase::End;
    g.advance().unwrap();
    assert!(g.activate_channel_mana(One).is_err());
    assert!(g.player(One).mana_pool.is_empty());
    assert_eq!(g.player(One).life, 18);
}
