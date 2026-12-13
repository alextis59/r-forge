use Seat::{One, Two};
use forge_native::{
    catalog::Catalog,
    duel::parse_card,
    game::{
        Card, CastFrom, Destination, Game, Outcome, Phase, Player, Seat, SpellMana, Target,
        depths::PermanentRef,
        loyalty::{OptionalChoice, Play, Targets},
    },
};
use std::sync::OnceLock;

const WALKER: &str = "Ajani, Sleeper Agent";
fn card(n: &str) -> Card<'static> {
    static CATALOG: OnceLock<Catalog> = OnceLock::new();
    parse_card(
        CATALOG
            .get_or_init(|| Catalog::installed().unwrap())
            .get(n)
            .unwrap(),
    )
    .unwrap()
}
fn player(board: &[&str], hand: &[&str]) -> Player<'static> {
    let mut p = Player::default();
    for n in board {
        p.put_in_play(card(n));
    }
    p.hand = hand.iter().map(|n| card(n)).collect();
    p.library = vec![card("Island"); 8];
    p
}
fn game(p: Player<'static>, q: Player<'static>) -> Game<'static> {
    let mut g = Game::new([p, q]);
    g.phase = Phase::Main2;
    g
}
fn pay(g: &mut Game, shards: &str) -> Result<(), &'static str> {
    g.cast_paying_phyrexian(
        One,
        CastFrom::Hand(0),
        Target::None,
        0,
        SpellMana::Printed,
        shards.parse()?,
    )
}

#[test]
fn the_player_can_spend_mana_or_life_for_each_individual_phyrexian_symbol() {
    let original = game(
        player(
            &["Wastes", "Wastes", "Wastes", "Wastes", "Forest", "Forest"],
            &["Thundering Tanadon"],
        ),
        player(&[], &[]),
    );
    for (choice, life, taps) in [("0", 20, 6), ("GP", 18, 5), ("G/P GP", 16, 4)] {
        let mut g = original.clone();
        for bad in ["G", "1", "GP GP GP", "WP", "X"] {
            assert!(pay(&mut g, bad).is_err());
            assert_eq!(g.player(One).life, 20);
            assert!(g.player(One).battlefield.iter().all(|b| !b.tapped));
        }
        pay(&mut g, choice).unwrap();
        assert_eq!(g.player(One).life, life);
        assert_eq!(
            g.player(One)
                .battlefield
                .iter()
                .filter(|b| b.tapped)
                .count(),
            taps
        );
        assert_eq!(g.stack_size(), 1);
        g.resolve_stack().unwrap();
        assert_eq!(
            g.player(One).battlefield.last().unwrap().card.name,
            "Thundering Tanadon"
        );
    }
}
#[test]
fn mixed_phyrexian_shards_use_the_available_color_before_spending_life() {
    let mixed = parse_card(
        "Name:Mixed shards\nManaCost:WP UP\nTypes:Artifact Creature Construct\nPT:1/1\nOracle:",
    )
    .unwrap();
    let mut p = player(&["Plains"], &[]);
    p.hand.push(mixed);
    let mut g = game(p, player(&[], &[]));
    assert!(pay(&mut g, "WP").is_err());
    let mut explicit = g.clone();
    pay(&mut explicit, "U/P").unwrap();
    g.cast_main(0, Target::None).unwrap();
    for sim in [g, explicit] {
        assert_eq!(sim.player(One).life, 18);
        assert!(sim.player(One).battlefield[0].tapped);
        assert_eq!(sim.stack_size(), 1);
    }
}
#[test]
fn paying_with_life_is_a_cost_and_can_reduce_the_player_to_zero() {
    let mut g = game(player(&["Wastes"], &["Vault Skirge"]), player(&[], &[]));
    g.set_life_total(One, 1);
    assert!(pay(&mut g, "BP").is_err());
    assert_eq!(g.stack_size(), 0);
    assert!(!g.player(One).battlefield[0].tapped);
    g.set_life_total(One, 2);
    pay(&mut g, "BP").unwrap();
    assert_eq!(g.outcome, Outcome::Win(Two));
    assert_eq!(g.player(One).life, 0);
}
#[test]
fn compleated_tracks_the_cast_and_a_later_entry_gets_full_starting_loyalty() {
    let mut g = game(
        player(
            &["Forest", "Plains", "Wastes", "Doubling Season"],
            &[WALKER],
        ),
        player(&[], &[]),
    );
    pay(&mut g, "G/W/P").unwrap();
    assert_eq!(g.player(One).life, 18);
    g.resolve_top().unwrap();
    let walker = g.player(One).battlefield.last().unwrap();
    assert_eq!(walker.loyalty_counters, 6);
    g.move_from_battlefield(One, walker.id, Destination::Hand)
        .unwrap();
    g.put_from_hand_onto_battlefield(One, 0).unwrap();
    assert_eq!(
        g.player(One).battlefield.last().unwrap().loyalty_counters,
        8
    );
    assert_eq!(g.player(One).life, 18);
}
#[test]
fn a_revealed_land_can_stay_publicly_on_top_or_move_to_the_known_bottom() {
    for bottom in [false, true] {
        let mut p = player(&[WALKER], &[]);
        p.library = vec![card("Forest"), card("Island"), card("Mountain")];
        let mut g = game(p, player(&[], &[]));
        let source = g.player(One).battlefield[0].id;
        g.activate_loyalty(
            One,
            Play {
                source,
                ability: 0,
                x: 0,
                targets: Targets::None,
            },
        )
        .unwrap();
        g.resolve_optional_loyalty(OptionalChoice::BottomRevealed(bottom))
            .unwrap();
        let p = g.player(One);
        if bottom {
            assert_eq!(p.public_library_bottom()[0].name, "Mountain");
            assert!(p.public_library_top().is_none());
        } else {
            assert_eq!(p.public_library_top().unwrap().name, "Mountain");
            assert!(p.public_library_bottom().is_empty());
        }
    }
}
#[test]
fn divided_counters_and_vigilance_resolve_for_each_remaining_legal_recipient() {
    let p = player(
        &[WALKER, "Runeclaw Bear", "Grizzly Bears", "Solemnity"],
        &[],
    );
    let mut g = game(p, player(&[], &[]));
    let ids: Vec<_> = g.player(One).battlefield.iter().map(|b| b.id).collect();
    let shares = [
        Some((
            PermanentRef {
                controller: One,
                id: ids[1],
            },
            1,
        )),
        Some((
            PermanentRef {
                controller: One,
                id: ids[2],
            },
            2,
        )),
        None,
    ];
    g.activate_loyalty(
        One,
        Play {
            source: ids[0],
            ability: 1,
            x: 0,
            targets: Targets::Divided(shares),
        },
    )
    .unwrap();
    g.move_from_battlefield(One, ids[2], Destination::Hand)
        .unwrap();
    g.resolve_top().unwrap();
    assert_eq!(g.player(One).battlefield[1].plus_one_counters, 0);
    assert!(g.player(One).battlefield[1].has_vigilance());
    g.advance().unwrap();
    g.advance().unwrap();
    assert!(!g.player(One).battlefield[1].has_vigilance());
}
#[test]
fn countering_the_creature_does_not_counter_its_emblem_trigger() {
    for protected in [false, true] {
        let mut p = player(&[WALKER], &["Ornithopter"]);
        p.battlefield[0].loyalty_counters = 6;
        let mut q = player(&["Island", "Island"], &["Counterspell"]);
        q.protected_until_next_turn = protected;
        let mut g = game(p, q);
        g.activate_loyalty(
            One,
            Play {
                source: g.player(One).battlefield[0].id,
                ability: 2,
                x: 0,
                targets: Targets::None,
            },
        )
        .unwrap();
        g.resolve_top().unwrap();
        g.cast_main(0, Target::None).unwrap();
        assert_eq!(g.stack_size(), if protected { 1 } else { 2 });
        let spell = g.top_spell_id().unwrap();
        g.cast_with_priority(Two, CastFrom::Hand(0), Target::Spell(spell), 0)
            .unwrap();
        g.resolve_stack().unwrap();
        assert_eq!(g.player(Two).poison, if protected { 0 } else { 2 });
        assert!(g.player(One).battlefield.is_empty());
    }
}
