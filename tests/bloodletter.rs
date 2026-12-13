use forge_native::{
    catalog::Catalog,
    duel::parse_card,
    game::{
        Attack, Card, Destination, Game, Outcome, Phase, Player, Seat,
        Seat::{One, Two},
        board_ability::{Play, Targets},
        depths::PermanentRef,
        rule_counters::Kind,
    },
};
use std::sync::OnceLock;

const BLOODLETTER: &str = "Bloodletter of Aclazotz";
const SLASHER: &str = "Unstoppable Slasher";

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

fn player(names: &[&str]) -> Player<'static> {
    let mut player = Player::default();
    for name in names {
        player.put_in_play(card(name));
    }
    player
}

fn game(players: [Player<'static>; 2], active: Seat) -> Game<'static> {
    let mut game = Game::with_starting_player(players, active);
    game.phase = Phase::Main1;
    game.check_state_effects();
    game
}

fn permanent(g: &Game, seat: Seat, index: usize) -> PermanentRef {
    PermanentRef {
        controller: seat,
        id: g.player(seat).battlefield[index].id,
    }
}

fn hit(g: &mut Game, attacker: usize) {
    g.phase = Phase::Combat;
    g.declare_attackers(&[attacker], |_| true).unwrap();
    g.declare_blocks_with_priority(&[Attack {
        attacker,
        blockers: vec![],
    }])
    .unwrap();
    g.advance_combat_damage().unwrap();
}

#[test]
fn slasher_uses_life_at_resolution_and_bloodletter_must_still_be_in_play() {
    for stays in [true, false] {
        let mut g = game([player(&[SLASHER, BLOODLETTER]), player(&[])], One);
        let bloodletter = permanent(&g, One, 1);
        hit(&mut g, 0);
        assert_eq!((g.player(Two).life, g.stack_size()), (16, 1));
        if stays {
            println!("TRACE bloodletter|combat-damage|16|1");
        } else {
            g.move_from_battlefield(One, bloodletter.id, Destination::Graveyard)
                .unwrap();
        }
        g.resolve_top().unwrap();
        assert_eq!(
            (g.player(Two).life, g.outcome),
            if stays {
                (0, Outcome::Win(One))
            } else {
                (8, Outcome::InProgress)
            }
        );
        println!(
            "TRACE bloodletter|combat-trigger-{stays}|{}|{}",
            g.player(Two).life,
            g.outcome == Outcome::Win(One)
        );
    }

    let mut g = game([player(&[SLASHER]), player(&[])], One);
    hit(&mut g, 0);
    g.set_life_total(Two, 15);
    g.resolve_top().unwrap();
    assert_eq!(g.player(Two).life, 7);
}

#[test]
fn bloodletters_multiply_life_loss_on_their_turn_including_payments() {
    for on_turn in [true, false] {
        let mut g = game(
            [player(&[BLOODLETTER, BLOODLETTER]), player(&[])],
            if on_turn { One } else { Two },
        );
        g.set_life_total(Two, 17);
        let life = g.player(Two).life;
        assert_eq!(life, if on_turn { 8 } else { 17 });
        println!("TRACE bloodletter|life-{on_turn}|{}|{life}", 20 - life);
    }

    let mut g = game([player(&[BLOODLETTER]), player(&["Adanto Vanguard"])], One);
    let source = permanent(&g, Two, 0);
    g.activate_board_ability(Play {
        source,
        ability: 0,
        targets: Targets::All,
    })
    .unwrap();
    assert_eq!(g.player(Two).life, 12);
    g.resolve_top().unwrap();
    assert_eq!(g.player(Two).life, 12);
}

#[test]
fn affected_player_can_order_worship_and_bloodletter() {
    for (label, active, order, expected) in [
        ("attacker-first", One, None, 1),
        ("defender-first", Two, None, -3),
        ("worship-first", One, Some(false), -3),
        ("bloodletter-first", Two, Some(true), 1),
    ] {
        let defender = active.opponent();
        let mut defending = player(&["Worship", "Grizzly Bears"]);
        defending.life = 5;
        // A 6-power attacker makes both replacements applicable to the initial damage.
        let attacking = player(&[BLOODLETTER, "Colossal Dreadmaw"]);
        let mut g = game(
            if active == One {
                [attacking, defending]
            } else {
                [defending, attacking]
            },
            active,
        );
        if let Some(bloodletter_first) = order {
            let a = permanent(&g, active, 0);
            let b = permanent(&g, defender, 0);
            g.set_life_loss_replacement_order(
                defender,
                if bloodletter_first {
                    vec![a, b]
                } else {
                    vec![b, a]
                },
            );
        }
        hit(&mut g, 1);
        let life = g.player(defender).life;
        assert_eq!(life, expected);
        println!("TRACE bloodletter|worship-{label}|{}|{life}", 5 - life);
    }
}

#[test]
fn damage_amount_stays_the_same_when_the_life_loss_is_doubled_or_prevented() {
    for protected in [false, true] {
        let mut g = game(
            [
                player(&["Vampire Nighthawk", BLOODLETTER]),
                player(&["Archon of Coronation"]),
            ],
            One,
        );
        if protected {
            g.become_monarch(Two);
        }
        hit(&mut g, 0);
        assert_eq!(g.player(One).life, 22);
        assert_eq!(g.player(Two).life, if protected { 20 } else { 16 });
        g.resolve_stack().unwrap();
        if protected {
            assert_eq!(g.monarch(), Some(One));
        }
    }
}

#[test]
fn slasher_checks_last_known_counters_and_returns_tapped_to_its_owner() {
    for counters in [0, 1] {
        let mut p = player(&[SLASHER]);
        p.battlefield[0].plus_one_counters = counters;
        let mut g = game([p, player(&[])], One);
        let first = permanent(&g, One, 0);
        g.destroy_permanent(first, false).unwrap();
        let triggers = g.stack_size();
        g.resolve_stack().unwrap();
        let returned = g.player(One).battlefield.first();
        assert_eq!(
            (triggers, returned.is_some()),
            if counters == 0 { (1, true) } else { (0, false) }
        );
        if let Some(b) = returned {
            assert_ne!(b.id, first.id);
            assert!(b.tapped);
            assert_eq!(b.stun_counters, 2);
        }
        println!(
            "TRACE bloodletter|slasher-{counters}|{triggers}|{}",
            usize::from(returned.is_some())
        );
    }

    let mut p = player(&[SLASHER]);
    p.battlefield[0].card.owner = Some(Two);
    let mut g = game([p, player(&[])], One);
    let slasher = permanent(&g, One, 0);
    g.destroy_permanent(slasher, false).unwrap();
    g.resolve_top().unwrap();
    assert!(g.player(One).battlefield.is_empty());
    let returned = permanent(&g, Two, 0);
    let body = &g.player(Two).battlefield[0];
    assert_eq!(
        (body.card.owner, body.tapped, body.stun_counters),
        (Some(Two), true, 2)
    );
    g.remove_rule_counters(returned, Kind::Stun, 1).unwrap();
    g.destroy_permanent(returned, false).unwrap();
    assert_eq!(g.stack_size(), 0);
}

#[test]
fn cage_and_moving_the_graveyard_card_can_stop_the_return() {
    for cage in [true, false] {
        let mut g = game(
            [
                player(&[SLASHER]),
                player(if cage { &["Grafdigger's Cage"] } else { &[] }),
            ],
            One,
        );
        let slasher = permanent(&g, One, 0);
        g.destroy_permanent(slasher, false).unwrap();
        assert_eq!(g.stack_size(), 1);
        if !cage {
            g.exile_from_graveyard(One, 0).unwrap();
        }
        g.resolve_top().unwrap();
        assert!(g.player(One).battlefield.is_empty());
        assert_eq!(g.player(One).graveyard.len(), usize::from(cage));
    }
}

#[test]
#[ignore = "timed comparison with Java"]
fn life_loss_benchmark() {
    use std::time::Instant;

    for batch in 0..9 {
        let mut opponent = player(&[]);
        opponent.life = 1000;
        let mut g = game([player(&[BLOODLETTER, BLOODLETTER]), opponent], One);
        let start = Instant::now();
        for _ in 0..100 {
            g.set_life_total(Two, g.player(Two).life - 1);
        }
        let elapsed = start.elapsed().as_nanos();
        assert_eq!((g.player(Two).life, g.stack_size()), (600, 0));
        if batch >= 2 {
            println!("BENCH {elapsed}");
        }
    }
}
