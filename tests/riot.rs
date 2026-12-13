use forge_native::{
    catalog::Catalog,
    duel::parse_card,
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
fn each_riot_entry_makes_new_choices_and_an_impossible_counter_choice_rolls_back() {
    use forge_native::game::{cast_restriction::EntryChoice, depths::PermanentRef};
    let mut p = Player::default();
    for n in [
        "Rhythm of the Wild",
        "Mountain",
        "Forest",
        "Island",
        "Island",
        "Island",
        "Island",
    ] {
        p.put_in_play(card(n));
    }
    p.hand = vec![card("Zhur-Taa Goblin"), card("Clone")];
    let mut g = Game::new([p, Player::default()]);
    g.phase = Phase::Main1;
    g.cast_main(0, Target::None).unwrap();
    g.with_entry_choices(
        &[
            (One, EntryChoice::RiotHaste(true)),
            (One, EntryChoice::RiotHaste(true)),
        ],
        |g| g.resolve_top(),
    )
    .unwrap();
    let goblin = g.player(One).battlefield.last().unwrap();
    assert!(goblin.has_haste());
    assert_eq!(goblin.plus_one_counters, 0);
    let source = PermanentRef {
        controller: One,
        id: goblin.id,
    };
    g.cast_main(0, Target::None).unwrap();
    g.with_entry_choices(&[(One, EntryChoice::RiotHaste(false)); 2], |g| {
        g.resolve_clone(Some(source))
    })
    .unwrap();
    let clone = g.player(One).battlefield.last().unwrap();
    assert!(!clone.has_haste());
    assert_eq!(clone.plus_one_counters, 2);

    let mut p = Player::default();
    for n in ["Mountain", "Forest", "Rhythm of the Wild"] {
        p.put_in_play(card(n));
    }
    p.hand.push(card("Zhur-Taa Goblin"));
    let mut q = Player::default();
    q.put_in_play(card("Solemnity"));
    let mut g = Game::new([p, q]);
    g.phase = Phase::Main1;
    g.cast_main(0, Target::None).unwrap();
    assert!(
        g.with_entry_choices(&[(One, EntryChoice::RiotHaste(false))], |g| g.resolve_top())
            .is_err()
    );
    assert_eq!(g.stack_size(), 1);
    g.resolve_top().unwrap();
    let creature = g.player(One).battlefield.last().unwrap();
    assert!(creature.has_haste());
    assert_eq!(creature.plus_one_counters, 0);
}

#[test]
fn counter_protection_is_checked_at_resolution_for_the_spell_and_its_controller() {
    use forge_native::game::CastFrom;
    for (guard, owner, spell, protected) in [
        ("Gaea's Herald", Two, "Grizzly Bears", true),
        ("Surrak Dragonclaw", Two, "Grizzly Bears", false),
        ("Surrak Dragonclaw", One, "Grizzly Bears", true),
        ("Rhythm of the Wild", Two, "Great Sable Stag", true),
    ] {
        let mut players = [Player::default(), Player::default()];
        for _ in 0..3 {
            players[0].put_in_play(card("Forest"));
        }
        for _ in 0..2 {
            players[1].put_in_play(card("Island"));
        }
        players[owner as usize].put_in_play(card(guard));
        players[0].hand.push(card(spell));
        players[1].hand.push(card("Counterspell"));
        let mut g = Game::new(players);
        g.phase = Phase::Main1;
        g.cast_main(0, Target::None).unwrap();
        let target = g.stack_targets().next_back().unwrap().1;
        g.cast_with_priority(Two, CastFrom::Hand(0), target, 0)
            .unwrap();
        g.resolve_stack().unwrap();
        assert_eq!(
            g.player(One)
                .battlefield
                .iter()
                .any(|b| b.card.name == spell),
            protected,
            "{guard} under {owner:?}"
        );
    }
}
