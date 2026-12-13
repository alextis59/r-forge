use forge_native::{
    catalog::Catalog,
    duel::parse_card,
    game::{
        Card, Game, Outcome, Phase, Player,
        Seat::{One, Two},
        card_identity::PlayerZone,
        loyalty::{LossChoice, Play, Targets},
    },
};
use std::sync::OnceLock;

fn card(name: &str) -> Card<'static> {
    static CATALOG: OnceLock<Catalog> = OnceLock::new();
    parse_card(
        CATALOG
            .get_or_init(|| Catalog::installed().unwrap())
            .get(name)
            .unwrap(),
    )
    .unwrap()
}
fn setup(size: usize) -> Game<'static> {
    let (mut p, mut q) = (Player::default(), Player::default());
    p.put_in_play(card("Karn Liberated"));
    p.battlefield[0].loyalty_counters = 14;
    p.library = vec![card("Shock"); size];
    q.library = p.library.clone();
    q.hand.push(card("Grizzly Bears"));
    q.hand.push(card("Mulldrifter"));
    p.starting_life = 31;
    q.starting_life = 25;
    let mut g = Game::new([p, q]);
    g.phase = Phase::Main1;
    g
}
fn play(g: &mut Game, ability: usize, targets: Targets) {
    let source = g
        .player(One)
        .battlefield
        .iter()
        .find(|b| b.card.name == "Karn Liberated")
        .unwrap()
        .id;
    g.activate_loyalty(
        One,
        Play {
            source,
            ability,
            targets,
            x: 0,
        },
    )
    .unwrap();
}

#[test]
fn the_target_selects_the_exiled_card_and_returned_entry_triggers_wait_for_the_first_upkeep() {
    let mut g = setup(15);
    g.set_life_total(One, 2);
    g.set_life_total(Two, 3);
    play(&mut g, 0, Targets::Player(Two));
    assert!(
        g.resolve_loyalty_loss(LossChoice::ExileFromHand(Some(2)))
            .is_err()
    );
    g.resolve_loyalty_loss(LossChoice::ExileFromHand(Some(1)))
        .unwrap();
    let physical = g.player(Two).exile[0].game_id;
    g.turn += 1;
    play(&mut g, 2, Targets::None);
    let mark = g.mark_for_rollback().unwrap();
    g.resolve_stack().unwrap();
    assert_eq!(
        (g.player(One).life, g.player(Two).life, g.turn, g.phase),
        (31, 25, 0, Phase::Restarted)
    );
    assert!(g.player(One).hand.is_empty());
    let body = &g.player(One).battlefield[0];
    assert_eq!(
        (body.card.name, body.card.owner, body.card.game_id),
        ("Mulldrifter", Some(Two), physical)
    );
    assert!(mark.restore(&mut g));
    assert_eq!(g.player(One).life, 2);
    assert_eq!(g.player(Two).exile[0].game_id, physical);
    g.resolve_top().unwrap();
    g.advance().unwrap();
    assert_eq!((g.turn, g.phase), (1, Phase::Upkeep));
    assert!(!g.player(One).battlefield[0].summoning_sick);
    assert_eq!(g.player(One).hand.len(), 7);
    g.resolve_stack().unwrap();
    assert_eq!(g.player(One).hand.len(), 9);
    assert_eq!(g.player(Two).hand.len(), 7);
}

#[test]
fn pregame_draws_from_short_libraries_are_collected_before_loss_checks() {
    let mut g = setup(1);
    g.add_card_to_zone(One, PlayerZone::Hand, card("Memnite"));
    play(&mut g, 2, Targets::None);
    g.resolve_top().unwrap();
    assert_eq!(g.outcome, Outcome::InProgress);
    g.advance().unwrap();
    assert_eq!(g.outcome, Outcome::Draw);
    assert_eq!((g.player(One).hand.len(), g.player(Two).hand.len()), (3, 3));
}
