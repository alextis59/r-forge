use forge_native::{
    catalog::Catalog,
    duel::parse_card,
    game::{
        Card, Destination, Game, Player,
        Seat::{One, Two},
        SimulationKind,
        runaway::Activation,
    },
};
use std::sync::OnceLock;
fn card(name: &str) -> Card<'static> {
    static DATA: OnceLock<Catalog> = OnceLock::new();
    parse_card(
        DATA.get_or_init(|| Catalog::installed().unwrap())
            .get(name)
            .unwrap(),
    )
    .unwrap()
}
#[test]
fn game_copies_begin_with_their_own_activation_count_and_limit() {
    let source = card("Triskelion");
    let shot = Activation::from_script(source.name, source.script, "DealDamage").unwrap();
    let mut g = Game::new([Player::default(), Player::default()]);
    for _ in 0..40 {
        g.note_ai_activation(One, shot);
    }
    for kind in [SimulationKind::Standard, SimulationKind::Rollout] {
        let mut copy = g.simulation_copy(kind, true);
        assert!(!copy.ai_activation_limit_reached(One, shot, 1));
        for _ in 0..5 {
            copy.note_ai_activation(One, shot);
        }
        assert!(copy.prevent_runaway_activation(One, shot));
        assert!(!copy.prevent_runaway_activation(Two, shot));
    }
    assert!(g.prevent_runaway_activation(One, shot));
    g.turn += 1;
    assert!(!g.prevent_runaway_activation(One, shot));
    g.note_ai_activation(One, shot);
    assert!(!g.ai_activation_limit_reached(One, shot, 2));
}
#[test]
fn mikaeus_excludes_humans_changelings_and_other_controllers() {
    let (mut p, mut q) = (Player::default(), Player::default());
    for name in [
        "Mikaeus, the Unhallowed",
        "Grizzly Bears",
        "Prodigal Pyromancer",
        "Universal Automaton",
    ] {
        p.put_in_play(card(name));
    }
    q.put_in_play(card("Grizzly Bears"));
    let source = p.battlefield[0].id;
    let mut g = Game::new([p, q]);
    g.check_state_effects();
    let board = &g.player(One).battlefield;
    assert_eq!(
        board
            .iter()
            .map(|b| b.keywords().undying)
            .collect::<Vec<_>>(),
        [false, true, false, false]
    );
    assert_eq!(board[1].power_toughness(), Some((3, 3)));
    assert_eq!(g.player(Two).battlefield[0].power_toughness(), Some((2, 2)));
    g.move_from_battlefield(One, source, Destination::Exile)
        .unwrap();
    assert!(!g.player(One).battlefield[0].keywords().undying);
    assert_eq!(g.player(One).battlefield[0].power_toughness(), Some((2, 2)));
}
