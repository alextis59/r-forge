use forge_native::{
    catalog::Catalog,
    duel::{PriorityPlay, choose_priority_play, parse_card},
    game::{
        Card, Game, Phase, Player,
        Seat::{One, Two},
        Target,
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

#[test]
fn outlast_needs_sorcery_priority_and_an_untapped_source_that_can_pay_a_tap_cost() {
    for mode in [
        "ready", "sick", "short", "off-turn", "combat", "stack", "tapped",
    ] {
        let mut p = Player::default();
        p.put_in_play(card("Herald of Anafenza"));
        p.battlefield[0].summoning_sick = mode == "sick";
        p.battlefield[0].tapped = mode == "tapped";
        for _ in 0..if mode == "short" { 2 } else { 3 } {
            p.put_in_play(card("Plains"));
        }
        let mut q = Player::default();
        q.put_in_play(card("Mountain"));
        q.hand.push(card("Shock"));
        let mut g = Game::new([p, q]);
        g.phase = if mode == "combat" {
            Phase::Combat
        } else {
            Phase::Main2
        };
        if mode == "off-turn" {
            g.active = Two;
        }
        if mode == "stack" {
            g.cast_with_priority(
                Two,
                forge_native::game::CastFrom::Hand(0),
                Target::Player(One),
                0,
            )
            .unwrap();
        }
        let host = g.player(One).battlefield[0].id;
        let depth = g.stack_size();
        if mode == "ready" {
            assert_eq!(
                choose_priority_play(&mut g, One, Default::default()),
                Some(PriorityPlay::Outlast(host))
            );
            g.activate_outlast(One, host).unwrap();
            assert!(g.player(One).battlefield.iter().all(|b| b.tapped));
            assert_eq!(g.stack_size(), 2);
            assert!(g.activate_outlast(One, host).is_err());
        } else {
            assert!(g.activate_outlast(One, host).is_err());
            assert_eq!(g.stack_size(), depth);
            assert!(g.player(One).battlefield[1..].iter().all(|b| !b.tapped));
            assert_eq!(g.player(One).battlefield[0].tapped, mode == "tapped");
        }
    }
}
