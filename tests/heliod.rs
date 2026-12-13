use forge_native::{
    catalog::Catalog,
    duel::parse_card,
    game::{
        Card, Destination, Game, Phase, Player, Seat,
        Seat::{One, Two},
        Target,
        card_identity::PlayerZone,
        depths::PermanentRef,
    },
    mana::ManaCost,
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
    for name in names {
        p.put_in_play(card(name));
    }
    p
}
fn target(g: &Game, controller: Seat, index: usize) -> PermanentRef {
    PermanentRef {
        controller,
        id: g.player(controller).battlefield[index].id,
    }
}

#[test]
fn devotion_counts_hybrid_pips_once_across_both_colors() {
    let cost: ManaCost = "3 W/U 2/W U/P W/U/P C/U C".parse().unwrap();
    assert_eq!(cost.devotion_to(1), 3);
    assert_eq!(cost.devotion_to(2), 4);
    assert_eq!(cost.devotion_to(3), 5);
    assert_eq!(cost.devotion_to(32), 0);
    // This is the two-color static ability used by the Theros gods.
    let god=parse_card("Name:Devotion fixture\nManaCost:2 W U\nTypes:Legendary Enchantment Creature God\nPT:4/5\nS:Mode$ Continuous | AffectedDefined$ Self | RemoveType$ Creature | CheckSVar$ X | SVarCompare$ LT7\nSVar:X:Count$DevotionDual.White.Blue").unwrap();
    let mut p = player(&[]);
    p.put_in_play(god);
    let mut hybrid = card("Grizzly Bears");
    hybrid.cost = cost;
    p.put_in_play(hybrid);
    let mut g = Game::new([p, Player::default()]);
    assert_eq!(g.player(One).battlefield[0].power_toughness(), Some((4, 5)));
    g.phase_out(target(&g, One, 1)).unwrap();
    assert!(!g.player(One).battlefield[0].card.has_type("Creature"));
}
#[test]
fn entry_replacements_measure_devotion_before_heliod_adds_its_own_white_symbol() {
    for (before, creature, counters) in [(3, false, 0), (4, true, 0), (5, true, 1)] {
        let mut p = player(&["Grumgully, the Generous", "Plains", "Plains", "Plains"]);
        for _ in 0..before {
            p.put_in_play(card("Savannah Lions"));
        }
        p.hand.push(card("Heliod, Sun-Crowned"));
        let mut g = Game::new([p, Player::default()]);
        g.phase = Phase::Main1;
        g.cast_main(0, Target::None).unwrap();
        g.resolve_stack().unwrap();
        let god = g.player(One).battlefield.last().unwrap();
        assert_eq!(
            (god.card.has_type("Creature"), god.plus_one_counters),
            (creature, counters)
        );
    }
}

#[test]
fn devotion_changes_in_play_and_the_printed_type_returns_in_hand_and_on_the_stack() {
    let mut g = Game::new([
        player(&["Heliod, Sun-Crowned", "Serra Angel", "Savannah Lions"]),
        player(&["Serra Angel"]),
    ]);
    g.phase = Phase::Main1;
    let god = target(&g, One, 0);
    let check = |g: &Game, active: bool| {
        let b = &g.player(One).battlefield[0];
        assert_eq!(b.id, god.id);
        assert!(b.card.has_type("Enchantment"));
        assert_eq!(b.card.has_type("God"), active);
        assert_eq!(b.card.has_type("Creature"), active);
        assert_eq!(b.power_toughness(), active.then_some((6, 6)));
        assert_eq!(b.plus_one_counters, 1);
    };
    g.set_life_total(One, 21);
    g.choose_life_gain_counter_target(god).unwrap();
    g.resolve_top().unwrap();
    check(&g, false);
    g.add_card_to_zone(One, PlayerZone::Battlefield, card("Savannah Lions"));
    let extra = target(&g, One, 3);
    check(&g, true);
    g.phase_out(extra).unwrap();
    check(&g, false);
    g.phase_in(extra).unwrap();
    check(&g, true);
    g.move_from_battlefield(One, extra.id, Destination::Hand)
        .unwrap();
    check(&g, false);
    g.move_from_battlefield(One, god.id, Destination::Hand)
        .unwrap();
    assert!(g.player(One).hand[1].has_type("God"));
    g.cast_without_paying(One, 1, Target::None).unwrap();
    assert!(g.stack_cards_of(One).next().unwrap().has_type("Creature"));
    g.resolve_top().unwrap();
    let returned = g.player(One).battlefield.last().unwrap();
    assert_ne!(returned.id, god.id);
    assert_eq!(returned.plus_one_counters, 0);
    assert!(!returned.card.has_type("Creature"));
}

#[test]
fn separate_life_gains_choose_separate_targets_and_locks_survive_zone_changes() {
    let mut g = Game::new([
        player(&[
            "Heliod, Sun-Crowned",
            "Grizzly Bears",
            "Plains",
            "Doubling Season",
        ]),
        player(&["Runeclaw Bear"]),
    ]);
    g.phase = Phase::Main1;
    let bear = target(&g, One, 1);
    let enchantment = target(&g, One, 3);
    g.set_life_total(One, 24);
    for invalid in [target(&g, Two, 0), target(&g, One, 2)] {
        assert!(g.choose_life_gain_counter_target(invalid).is_err());
    }
    g.choose_life_gain_counter_target(enchantment).unwrap();
    g.set_life_total(One, 25);
    g.choose_life_gain_counter_target(bear).unwrap();
    assert_eq!(g.stack_size(), 2);
    g.move_from_battlefield(One, bear.id, Destination::Hand)
        .unwrap();
    g.cast_without_paying(One, 0, Target::None).unwrap();
    g.resolve_stack().unwrap();
    let board = &g.player(One).battlefield;
    assert_eq!(
        board
            .iter()
            .find(|b| b.card.name == "Doubling Season")
            .unwrap()
            .plus_one_counters,
        2
    );
    assert_eq!(
        board
            .iter()
            .find(|b| b.card.name == "Grizzly Bears")
            .unwrap()
            .plus_one_counters,
        0
    );
    g.set_life_total(Two, 21);
    assert_eq!(g.stack_size(), 0);
}
