use forge_native::{
    catalog::Catalog,
    duel::parse_card,
    game::{
        Card, CastFrom, Game, Outcome, Phase, Player,
        Seat::{One, Two},
        Target,
    },
    mana::{Color, ManaCost},
};
fn card(name: &str) -> Card<'static> {
    static DB: std::sync::OnceLock<Catalog> = std::sync::OnceLock::new();
    parse_card(
        DB.get_or_init(|| Catalog::installed().unwrap())
            .get(name)
            .unwrap(),
    )
    .unwrap()
}
fn cast_oracle(library: &[&str]) -> Game<'static> {
    let mut p = Player::default();
    p.library = library.iter().map(|name| card(name)).collect();
    p.put_in_play(card("Island"));
    p.put_in_play(card("Island"));
    p.hand.push(card("Thassa's Oracle"));
    let mut q = Player::default();
    q.put_in_play(card("Mountain"));
    q.hand.push(card("Lightning Bolt"));
    let mut g = Game::new([p, q]);
    g.phase = Phase::Main1;
    g.cast_main(0, Target::None).unwrap();
    g.resolve_top().unwrap();
    g
}
#[test]
fn devotion_counts_colored_symbols_including_hybrids_and_counts_each_shard_once() {
    let cost = "3 X U U W/U 2/U C/U U/R".parse::<ManaCost>().unwrap();
    assert_eq!(cost.devotion(Color::Blue), 6);
    assert_eq!(cost.devotion(Color::Red), 1);
    assert_eq!(cost.devotion(Color::White), 1);
    assert_eq!(cost.devotion(Color::Colorless), 0);
    assert_eq!(cost.devotion(Color::Green), 0);
}
#[test]
fn the_oracle_keeps_up_to_one_card_and_places_the_remaining_looked_at_cards_on_the_bottom() {
    for keep in [None, Some(0), Some(1)] {
        let mut g = cast_oracle(&["Forest", "Swamp", "Plains", "Island", "Mountain"]);
        assert_eq!(g.player(One).devotion(Color::Blue), 2);
        assert_eq!(
            g.devotion_look()
                .unwrap()
                .iter()
                .map(|c| c.name)
                .collect::<Vec<_>>(),
            ["Island", "Mountain"]
        );
        assert!(g.resolve_devotion_choosing(Some(2)).is_err());
        assert_eq!(g.stack_size(), 1);
        g.resolve_devotion_choosing(keep).unwrap();
        let names = g
            .player(One)
            .library
            .iter()
            .map(|c| c.name)
            .collect::<Vec<_>>();
        match keep {
            Some(0) => assert_eq!(names, ["Island", "Forest", "Swamp", "Plains", "Mountain"]),
            Some(1) => assert_eq!(names, ["Mountain", "Forest", "Swamp", "Plains", "Island"]),
            None => {
                assert!(names[..2].contains(&"Island") && names[..2].contains(&"Mountain"));
                assert_eq!(&names[2..], ["Forest", "Swamp", "Plains"]);
            }
            _ => unreachable!(),
        }
        assert_eq!(g.outcome, Outcome::InProgress);
    }
}
#[test]
fn removing_the_oracle_before_its_trigger_recounts_devotion_and_zero_still_wins_an_empty_library() {
    for (library, outcome) in [
        (&[][..], Outcome::Win(One)),
        (&["Forest"][..], Outcome::InProgress),
    ] {
        let mut g = cast_oracle(library);
        let id = g.player(One).battlefield.last().unwrap().id;
        g.cast_with_priority(
            Two,
            CastFrom::Hand(0),
            Target::Creature {
                controller: One,
                id,
            },
            0,
        )
        .unwrap();
        g.resolve_top().unwrap();
        assert_eq!(g.player(One).devotion(Color::Blue), 0);
        assert!(g.devotion_look().unwrap().is_empty());
        g.resolve_devotion_choosing(None).unwrap();
        assert_eq!(g.outcome, outcome);
    }
}
#[test]
fn three_creatures_are_sacrificed_together_and_stay_in_the_graveyard_if_the_spell_is_countered() {
    let mut p = Player::default();
    for name in ["Narcomoeba", "Narcomoeba", "Narcomoeba", "Swamp"] {
        p.put_in_play(card(name));
    }
    p.graveyard = vec![card("Thassa's Oracle"), card("Dread Return")];
    let mut q = Player::default();
    q.put_in_play(card("Island"));
    q.put_in_play(card("Island"));
    q.hand.push(card("Counterspell"));
    let mut g = Game::new([p, q]);
    g.phase = Phase::Main1;
    let p = g.player(One);
    let ids: Vec<_> = p.battlefield.iter().map(|b| b.id).collect();
    let target = Target::Graveyard {
        owner: One,
        first: p.graveyard[0].graveyard_id.unwrap(),
        second: None,
    };
    for sacrifices in [
        [ids[0], ids[1], ids[1]],
        [ids[0], ids[1], ids[3]],
        [ids[0], ids[1], u64::MAX],
    ] {
        assert!(
            g.cast_from(
                CastFrom::FlashbackThree {
                    index: 1,
                    sacrifices
                },
                target
            )
            .is_err()
        );
        assert_eq!(g.player(One).battlefield.len(), 4);
        assert_eq!(g.player(One).graveyard.len(), 2);
        assert_eq!(g.stack_size(), 0);
    }
    g.cast_from(
        CastFrom::FlashbackThree {
            index: 1,
            sacrifices: [ids[0], ids[1], ids[2]],
        },
        target,
    )
    .unwrap();
    g.resolve_with_responses().unwrap();
    assert_eq!(g.player(One).battlefield.len(), 1);
    assert_eq!(
        g.player(One)
            .graveyard
            .iter()
            .map(|c| c.name)
            .collect::<Vec<_>>(),
        ["Thassa's Oracle", "Narcomoeba", "Narcomoeba", "Narcomoeba"]
    );
    assert_eq!(g.player(One).exile[0].name, "Dread Return");
    assert_eq!(g.outcome, Outcome::InProgress);
}
