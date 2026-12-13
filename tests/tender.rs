use forge_native::{
    ai_timeout::Sessions,
    catalog::Catalog,
    duel::{AiPolicy, parse_card, play_ai_phase},
    game::{
        Card, Destination, Game, Outcome, Phase, Player,
        Seat::{One, Two},
        board_ability::{Play, Targets},
        card_identity::PlayerZone,
        depths::PermanentRef,
    },
    mana::Color::{Black, Blue, Green, Red, White},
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
fn player(names: &[&str]) -> Player<'static> {
    let mut p = Player::default();
    p.library = vec![card("Island"); 12];
    for name in names {
        p.put_in_play(card(name));
        p.battlefield.last_mut().unwrap().summoning_sick = false;
    }
    p
}

#[test]
fn each_color_is_produced_once_and_the_payment_solver_respects_distinct_units() {
    let p = player(&[
        "Bloom Tender",
        "Merfolk of the Pearl Trident",
        "Merfolk of the Pearl Trident",
        "Mountain",
    ]);
    let q = player(&["Savannah Lions"]);
    let mut g = Game::new([p, q]);
    let source = g.player(One).battlefield[0].id;
    for invalid in [
        vec![Green],
        vec![Blue, Blue],
        vec![Green, Blue, Red],
        vec![Blue, Green, White],
    ] {
        assert!(g.activate_mana_filter(One, source, 0, &invalid).is_err());
        assert!(!g.player(One).battlefield[0].tapped);
    }
    let mut manual = g.clone();
    manual
        .activate_mana_filter(One, source, 0, &[Green, Blue])
        .unwrap();
    assert_eq!(manual.stack_size(), 0);
    assert_eq!(manual.player(One).mana_pool.len(), 2);
    for (name, possible) in [
        ("Counterspell", false),
        ("Strangleroot Geist", false),
        ("Grizzly Bears", true),
    ] {
        let mut trial = g.clone();
        trial.add_card_to_zone(One, PlayerZone::Hand, card(name));
        assert_eq!(trial.pay_spell_cost(One, 0).is_ok(), possible);
        assert_eq!(trial.player(One).battlefield[0].tapped, possible);
    }
}

#[test]
fn faeburrow_elders_bonus_and_mana_follow_the_current_battlefield() {
    let mut g = Game::new([
        player(&["Faeburrow Elder", "Merfolk of the Pearl Trident"]),
        player(&["Raging Goblin"]),
    ]);
    let body = |g: &Game| g.player(One).battlefield[0].power_toughness().unwrap();
    assert_eq!(body(&g), (3, 3));
    let blue = PermanentRef {
        controller: One,
        id: g.player(One).battlefield[1].id,
    };
    g.phase_out(blue).unwrap();
    assert_eq!(body(&g), (2, 2));
    let elder = g.player(One).battlefield[0].id;
    for color in [Blue, Red, Black] {
        assert!(
            g.activate_mana_filter(One, elder, 0, &[White, Green, color])
                .is_err()
        );
    }
    g.phase_in(blue).unwrap();
    assert_eq!(body(&g), (3, 3));
    g.activate_mana_filter(One, elder, 0, &[Green, Blue, White])
        .unwrap();
    assert_eq!(g.player(One).mana_pool.len(), 3);
}

fn freed_board() -> Game<'static> {
    let mut g = Game::new([player(&["Bloom Tender"]), player(&[])]);
    g.phase = Phase::Main1;
    g.add_card_to_zone(One, PlayerZone::Battlefield, card("Freed from the Real"));
    g
}
#[test]
fn the_aura_uses_last_known_attachment_and_untaps_after_its_own_removal() {
    let mut g = freed_board();
    let tender = g.player(One).battlefield[0].id;
    let source = PermanentRef {
        controller: One,
        id: g.player(One).battlefield[1].id,
    };
    g.activate_mana_filter(One, tender, 0, &[Green, Blue])
        .unwrap();
    g.activate_board_ability(Play {
        source,
        ability: 1,
        targets: Targets::All,
    })
    .unwrap();
    assert!(g.player(One).battlefield[0].tapped);
    assert_eq!(g.player(One).mana_pool, vec![1 << Green as u8]);
    g.move_from_battlefield(One, source.id, Destination::Hand)
        .unwrap();
    g.resolve_top().unwrap();
    assert!(!g.player(One).battlefield[0].tapped);
    g.activate_mana_filter(One, tender, 0, &[Green]).unwrap();
    assert_eq!(g.player(One).mana_pool, vec![1 << Green as u8; 2]);
}

#[test]
fn freed_and_tender_can_pay_for_lethal_ballista_without_any_lands() {
    let mut g = freed_board();
    g.add_card_to_zone(One, PlayerZone::Hand, card("Walking Ballista"));
    let policy = AiPolicy {
        spell_search: Some(Default::default()),
        ..Default::default()
    };
    let sessions = Sessions::default();
    for _ in 0..2000 {
        if g.outcome != Outcome::InProgress || g.active != One || g.phase == Phase::End {
            break;
        }
        play_ai_phase(&mut g, &sessions, &[policy; 2], 42).unwrap();
    }
    assert_eq!(g.outcome, Outcome::Win(One));
    assert!(g.player(Two).life <= 0);
}
