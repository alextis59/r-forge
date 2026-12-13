use forge_native::{
    catalog::Catalog,
    duel::{PriorityPlay, choose_priority_play, parse_card},
    game::{
        Card, CastFrom, Destination, Game, Phase, Player,
        Seat::{One, Two},
        SpellMana, Target,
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

fn board(lands: &[&str], spell: &str) -> Game<'static> {
    let mut p = Player::default();
    for &land in lands {
        p.put_in_play(card(land));
    }
    p.hand.push(card(spell));
    let mut q = Player::default();
    q.put_in_play(card("Island"));
    q.hand.push(card("Stifle"));
    let mut g = Game::new([p, q]);
    g.phase = Phase::Main1;
    g
}

#[test]
fn dash_returns_only_that_permanent_once_and_the_trigger_can_be_countered() {
    for mode in ["return", "recast", "stifle", "normal"] {
        let mut g = board(&["Mountain", "Mountain"], "Lightning Berserker");
        let mana = if mode == "normal" {
            SpellMana::Printed
        } else {
            SpellMana::Dash
        };
        g.cast_hand_with_mana(One, 0, Target::None, 0, mana)
            .unwrap();
        g.resolve_top().unwrap();
        let body = g.player(One).battlefield.last().unwrap();
        assert_eq!(body.has_haste(), mode != "normal");
        if mode == "recast" {
            g.move_from_battlefield(One, body.id, Destination::Hand)
                .unwrap();
            g.cast_main(0, Target::None).unwrap();
            g.resolve_top().unwrap();
        }
        g.phase = Phase::Main2;
        g.advance().unwrap();
        assert_eq!(g.stack_size(), usize::from(mode != "normal"));
        if mode == "stifle" {
            let target = g.stack_targets().next_back().unwrap().1;
            g.cast_with_priority(Two, CastFrom::Hand(0), target, 0)
                .unwrap();
        }
        while g.stack_size() != 0 {
            g.resolve_top().unwrap();
        }
        assert_eq!(g.player(One).hand.len(), usize::from(mode == "return"));
        assert_eq!(
            g.player(One).battlefield.iter().any(|b| b.was_dashed()),
            mode == "stifle"
        );
        g.phase = Phase::Main2;
        g.advance().unwrap();
        assert_eq!(g.stack_size(), 0);
    }
}

#[test]
fn dash_checks_alternative_mana_and_ai_attack_without_changing_the_printed_spell() {
    let mut g = board(&["Mountain", "Plains"], "Mardu Scout");
    assert_eq!(
        choose_priority_play(&mut g, One, Default::default()),
        Some(PriorityPlay::Dash(CastFrom::Hand(0)))
    );
    let mut blocked = g.clone();
    blocked.add_card_to_zone(
        Two,
        forge_native::game::card_identity::PlayerZone::Battlefield,
        card("Craw Wurm"),
    );
    assert_ne!(
        choose_priority_play(&mut blocked, One, Default::default()),
        Some(PriorityPlay::Dash(CastFrom::Hand(0)))
    );
    g.phase = Phase::Main2;
    assert_ne!(
        choose_priority_play(&mut g, One, Default::default()),
        Some(PriorityPlay::Dash(CastFrom::Hand(0)))
    );
    assert!(g.can_dash(One, CastFrom::Hand(0)));
    let mut reduced = board(&["Warbringer", "Mountain"], "Screamreach Brawler");
    assert!(reduced.cast_main(0, Target::None).is_err());
    reduced
        .cast_hand_with_mana(One, 0, Target::None, 0, SpellMana::Dash)
        .unwrap();
    assert_eq!(
        reduced.stack_cards().next().unwrap().printed_mana_value(),
        3
    );
    assert!(reduced.player(One).battlefield[1].tapped);
}

#[test]
fn free_casts_and_flashback_do_not_supply_dash_and_timing_is_enforced() {
    let mut g = board(&["Omniscience"], "Lightning Berserker");
    assert!(!g.can_dash(One, CastFrom::Hand(0)));
    assert!(
        g.cast_hand_with_mana(One, 0, Target::None, 0, SpellMana::Dash)
            .is_err()
    );
    g.cast_hand_with_mana(One, 0, Target::None, 0, SpellMana::WithoutMana)
        .unwrap();
    g.resolve_top().unwrap();
    assert!(!g.player(One).battlefield.last().unwrap().has_haste());
    let mut timed = board(&["Mountain"], "Lightning Berserker");
    timed.phase = Phase::End;
    assert!(
        timed
            .cast_hand_with_mana(One, 0, Target::None, 0, SpellMana::Dash)
            .is_err()
    );
    timed.phase = Phase::Main1;
    let physical = timed.add_card_to_zone(
        One,
        forge_native::game::card_identity::PlayerZone::Graveyard,
        card("Lightning Berserker"),
    );
    let grave = timed.card_by_id(physical).unwrap().graveyard_id.unwrap();
    assert!(!timed.can_dash(One, CastFrom::Graveyard(grave)));
    assert!(!timed.can_dash(One, CastFrom::ManaFlashback(0)));
    assert!(timed.can_dash(One, CastFrom::Hand(0)));
}
