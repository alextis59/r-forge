use forge_native::{
    catalog::Catalog,
    duel::parse_card,
    game::{
        Card, CastFrom, Destination, Game, Phase, Player,
        Seat::{One, Two},
        SpellMana, Target,
    },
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
fn player(lands: &[&str], hand: &[&str]) -> Player<'static> {
    let mut p = Player::default();
    for &land in lands {
        p.put_in_play(card(land));
    }
    p.hand = hand.iter().map(|n| card(n)).collect();
    p.library = vec![card("Mountain"); 12];
    p
}

#[test]
fn the_shepherd_reveals_one_eligible_card_and_shuffles_even_when_the_search_fails() {
    for name in [
        "Snow-Covered Plains",
        "Llanowar Elves",
        "Grizzly Bears",
        "Tundra",
    ] {
        let mut p = player(&["Plains", "Plains"], &["Starfield Shepherd"]);
        p.library.push(card(name));
        let mut g = Game::new([p, Player::default()]);
        g.phase = Phase::Main1;
        g.cast_from_with_mana(One, CastFrom::Hand(0), Target::None, 0, SpellMana::Warp)
            .unwrap();
        g.resolve_top().unwrap();
        assert_eq!(g.stack_size(), 1);
        assert!(g.decline_basic_land_search().is_err());
        let order = |game: &Game| {
            game.player(One)
                .library
                .iter()
                .map(|c| c.game_id)
                .collect::<Vec<_>>()
        };
        let original_order = order(&g);
        let legal = matches!(name, "Snow-Covered Plains" | "Llanowar Elves");
        assert_eq!(g.resolve_hand_search(Some(0)).is_ok(), legal);
        if legal {
            assert_eq!(g.player(One).hand[0].name, name);
            assert!(g.game_log(forge_native::game::GameLogVerbosity::High).any(|l| matches!(l, forge_native::game::GameLogEntry::Revealed {player:One,name:n} if n == name)));
        } else {
            assert_eq!(g.stack_size(), 1);
            g.resolve_hand_search(None).unwrap();
            assert!(g.player(One).hand.is_empty());
            assert_ne!(original_order, order(&g));
        }
    }
}

#[test]
fn a_warp_permission_belongs_to_the_owner_and_expires_as_soon_as_that_card_moves() {
    let mut p = player(&["Forest"; 6], &["Eusocial Engineering"]);
    p.hand[0].owner = Some(Two);
    let mut g = Game::new([p, player(&["Forest"; 6], &[])]);
    g.phase = Phase::Main1;
    g.cast_from_with_mana(One, CastFrom::Hand(0), Target::None, 0, SpellMana::Warp)
        .unwrap();
    g.resolve_stack().unwrap();
    g.phase = Phase::Main2;
    g.advance().unwrap();
    g.resolve_stack().unwrap();
    let exiled = &g.player(Two).exile[0];
    assert_eq!(exiled.name, "Eusocial Engineering");
    let source = CastFrom::GrantedExile {
        owner: Two,
        id: exiled.exile_id.unwrap(),
    };
    assert_eq!(g.granted_exile_sources(Two).count(), 0);
    g.turn += 1;
    g.active = Two;
    g.phase = Phase::Main1;
    assert_eq!(g.granted_exile_sources(One).count(), 0);
    assert_eq!(g.granted_exile_sources(Two).collect::<Vec<_>>(), [source]);
    assert!(
        g.cast_from_with_mana(Two, source, Target::None, 0, SpellMana::Warp)
            .is_err()
    );
    g.cast_from(source, Target::None).unwrap();
    assert!(g.player(Two).command_zone.is_empty());
    g.resolve_stack().unwrap();
    let id = g
        .player(Two)
        .battlefield
        .iter()
        .find(|b| b.card.name == "Eusocial Engineering")
        .unwrap()
        .id;
    g.move_from_battlefield(Two, id, Destination::Exile)
        .unwrap();
    assert!(g.granted_exile_sources(Two).next().is_none());
}

#[test]
fn countering_the_first_flying_spell_still_uses_momos_discount() {
    let p = player(
        &["Momo, Friendly Flier", "Island", "Island", "Island"],
        &["Storm Crow", "Storm Crow"],
    );
    let mut g = Game::new([p, player(&["Island", "Island"], &["Counterspell"])]);
    g.phase = Phase::Main1;
    g.cast_from(CastFrom::Hand(0), Target::None).unwrap();
    let lands = |g: &Game| {
        g.player(One)
            .battlefield
            .iter()
            .filter(|b| b.tapped && b.card.is_land())
            .count()
    };
    assert_eq!(lands(&g), 1);
    let spell = g.stack_targets().next_back().unwrap().1;
    g.cast_with_priority(Two, CastFrom::Hand(0), spell, 0)
        .unwrap();
    g.resolve_stack().unwrap();
    assert_eq!(g.player(One).battlefield[0].power_toughness(), Some((1, 1)));
    g.cast_from(CastFrom::Hand(0), Target::None).unwrap();
    assert_eq!(lands(&g), 3);
    g.resolve_stack().unwrap();
    assert_eq!(g.player(One).battlefield[0].power_toughness(), Some((2, 2)));
}

#[test]
fn warp_cost_can_include_x_or_life() {
    for (rule, x, expected_life, land_count) in [
        (
            "Name:X Test\nManaCost:4 G\nTypes:Creature Insect\nPT:1/1\nK:Warp:X G",
            2,
            20,
            3,
        ),
        (
            "Name:Life Test\nManaCost:4 B\nTypes:Creature Warlock\nPT:1/1\nK:Warp:B PayLife<2>",
            0,
            18,
            1,
        ),
    ] {
        let mut p = player(&["Forest", "Swamp", "Forest"], &[]);
        p.hand.push(parse_card(rule).unwrap());
        let mut g = Game::new([p, Player::default()]);
        g.phase = Phase::Main1;
        g.cast_from_with_mana(One, CastFrom::Hand(0), Target::None, x, SpellMana::Warp)
            .unwrap();
        assert_eq!(g.player(One).life, expected_life);
        assert_eq!(
            g.player(One)
                .battlefield
                .iter()
                .filter(|b| b.tapped)
                .count(),
            land_count
        );
    }
}
