use forge_native::{
    catalog::Catalog,
    duel::{choose_main_cast, parse_card},
    game::{
        Card, CastFrom, Destination, Game, Phase, Player, Seat,
        Seat::{One, Two},
        Target,
        depths::PermanentRef,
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
fn board(islands: usize) -> Game<'static> {
    let (mut p, mut q) = (Player::default(), Player::default());
    for n in ["Ornithopter", "Sol Ring"] {
        p.put_in_play(card(n));
    }
    for n in ["Runeclaw Bear", "Colossal Dreadmaw", "Island", "Island"] {
        q.put_in_play(card(n));
    }
    for _ in 0..islands {
        p.put_in_play(card("Island"));
    }
    p.hand.push(card("Distorting Wake"));
    q.hand.push(card("Twincast"));
    let mut g = Game::new([p, q]);
    g.phase = Phase::Main2;
    g
}
fn body(g: &Game, controller: Seat, index: usize) -> PermanentRef {
    PermanentRef {
        controller,
        id: g.player(controller).battlefield[index].id,
    }
}
fn target(b: PermanentRef) -> Target {
    Target::Creature {
        controller: b.controller,
        id: b.id,
    }
}
#[test]
fn announcement_checks_the_full_target_set_before_spending_mana() {
    let source = CastFrom::Hand(0);
    let mut g = board(6);
    let bear = body(&g, Two, 0);
    let land = body(&g, Two, 2);
    for (x, targets) in [
        (0, vec![bear]),
        (2, vec![bear]),
        (2, vec![bear, bear]),
        (1, vec![land]),
    ] {
        assert!(
            g.cast_returning_x_nonlands(One, source, x, &targets)
                .is_err()
        );
        assert_eq!(g.stack_size(), 0);
        assert!(g.player(One).battlefield.iter().all(|b| !b.tapped));
    }
    g.cast_returning_x_nonlands(One, source, 0, &[]).unwrap();
    g.resolve_top().unwrap();
    assert!(g.player(Two).battlefield.iter().any(|b| b.id == bear.id));
    assert_eq!(g.player(One).graveyard[0].name, "Distorting Wake");
}

#[test]
fn mixed_controllers_and_a_departed_target() {
    let mut g = board(6);
    let own = body(&g, One, 0);
    let opposing = body(&g, Two, 0);
    let other = body(&g, Two, 1);
    g.cast_returning_x_nonlands(One, CastFrom::Hand(0), 3, &[own, opposing, other])
        .unwrap();
    g.move_from_battlefield(Two, opposing.id, Destination::Graveyard)
        .unwrap();
    g.resolve_top().unwrap();
    assert_eq!(g.player(One).hand[0].name, "Ornithopter");
    assert!(
        g.player(Two)
            .hand
            .iter()
            .any(|c| c.name == "Colossal Dreadmaw")
    );
    assert_eq!(g.player(Two).graveyard[0].name, "Runeclaw Bear");
}

#[test]
fn the_copy_keeps_x_and_can_retarget_across_both_battlefields() {
    let mut g = board(6);
    let own = body(&g, One, 0);
    let bear = body(&g, Two, 0);
    let dino = body(&g, Two, 1);
    let land = body(&g, Two, 2);
    g.cast_returning_x_nonlands(One, CastFrom::Hand(0), 2, &[bear, dino])
        .unwrap();
    let spell = g.top_spell_id().unwrap();
    g.cast_with_priority(Two, CastFrom::Hand(0), Target::Spell(spell), 0)
        .unwrap();
    for invalid in [
        vec![target(own)],
        vec![target(own), target(land)],
        vec![target(bear), target(bear)],
    ] {
        assert!(g.resolve_copy_spell_targets(&invalid).is_err());
        assert_eq!(g.stack_size(), 2);
    }
    g.resolve_copy_spell_targets(&[target(own), target(bear)])
        .unwrap();
    g.resolve_top().unwrap();
    assert_eq!(g.player(One).hand[0].name, "Ornithopter");
    assert_eq!(g.player(Two).hand[0].name, "Runeclaw Bear");
    assert!(g.player(Two).battlefield.iter().any(|b| b.id == dino.id));
    g.resolve_top().unwrap();
    assert_eq!(g.player(Two).hand.len(), 2);
}

#[test]
fn ai_limits_x_to_affordable_opposing_targets_and_declines_zero() {
    let source = CastFrom::Hand(0);
    let mut g = board(3);
    // Sol Ring can pay for two generic mana. Remove it to leave exactly three blue.
    let rock = body(&g, One, 1);
    g.move_from_battlefield(One, rock.id, Destination::Graveyard)
        .unwrap();
    assert!(g.preferred_bounce_targets(One, source).is_empty());
    assert_eq!(choose_main_cast(&g), None);
    let mut short = board(4);
    let rock = body(&short, One, 1);
    short
        .move_from_battlefield(One, rock.id, Destination::Graveyard)
        .unwrap();
    assert_eq!(
        short.preferred_bounce_targets(One, source),
        vec![body(&short, Two, 1)]
    );
}
