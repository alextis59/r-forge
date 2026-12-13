use forge_native::{
    catalog::Catalog,
    duel::parse_card,
    game::{
        Card, CastFrom, Destination, Game, Phase, Player,
        Seat::{One, Two},
        Target,
    },
};
use std::sync::OnceLock;
const CHAMPION: &str = "Champion of the Weird";
fn card(name: &str) -> Card<'static> {
    static DB: OnceLock<Catalog> = OnceLock::new();
    parse_card(
        DB.get_or_init(|| Catalog::installed().unwrap())
            .get(name)
            .unwrap(),
    )
    .unwrap()
}
fn player(lands: usize, board: &[&str], hand: &[&str]) -> Player<'static> {
    let mut p = Player::default();
    for _ in 0..lands {
        p.put_in_play(card("Swamp"));
    }
    for &name in board {
        p.put_in_play(card(name));
    }
    p.hand = hand.iter().map(|name| card(name)).collect();
    p
}

#[test]
fn beholding_cannot_exile_the_spell_and_failed_casts_preserve_the_selected_goblin() {
    let mut g = Game::new([
        player(3, &[], &[CHAMPION, "Raging Goblin"]),
        Player::default(),
    ]);
    g.phase = Phase::Main1;
    let ids = g
        .player(One)
        .hand
        .iter()
        .map(|c| c.game_id.unwrap())
        .collect::<Vec<_>>();
    for chosen in ids.iter().copied() {
        assert!(
            g.cast_beholding(One, CastFrom::Hand(0), Target::None, chosen)
                .is_err()
        );
        assert_eq!(g.player(One).hand.len(), 2);
        assert!(g.player(One).exile.is_empty());
        assert!(g.player(One).battlefield.iter().all(|b| !b.tapped));
    }
    g.add_card_to_zone(
        One,
        forge_native::game::card_identity::PlayerZone::Battlefield,
        card("Swamp"),
    );
    assert!(
        g.cast_beholding(One, CastFrom::Hand(0), Target::None, ids[0])
            .is_err()
    );
    g.cast_beholding(One, CastFrom::Hand(0), Target::None, ids[1])
        .unwrap();
    assert_eq!(g.player(One).exile[0].game_id, Some(ids[1]));
    assert_eq!(g.stack_cards().next().unwrap().game_id, Some(ids[0]));
}

#[test]
fn casting_without_paying_mana_still_requires_another_goblin_to_exile() {
    let mut g = Game::new([player(0, &[], &[CHAMPION]), Player::default()]);
    g.phase = Phase::Main1;
    assert!(g.cast_without_paying(One, 0, Target::None).is_err());
    assert_eq!(g.player(One).hand.len(), 1);
    assert_eq!(g.stack_size(), 0);
    g.add_card_to_zone(
        One,
        forge_native::game::card_identity::PlayerZone::Hand,
        card("Raging Goblin"),
    );
    let goblin = g.player(One).hand[1].game_id;
    g.cast_without_paying(One, 0, Target::None).unwrap();
    assert_eq!(g.player(One).exile[0].game_id, goblin);
    g.resolve_top().unwrap();
    let champion = g.player(One).battlefield[0].id;
    g.move_from_battlefield(One, champion, Destination::Hand)
        .unwrap();
    g.resolve_top().unwrap();
    assert!(g.player(One).hand.iter().any(|c| c.game_id == goblin));
}

#[test]
fn a_borrowed_goblin_is_exiled_and_returned_to_its_owner_even_if_the_champion_leaves() {
    let mut p = player(4, &[], &[CHAMPION]);
    let mut borrowed = card("Raging Goblin");
    borrowed.owner = Some(Two);
    p.put_in_play(borrowed);
    let mut g = Game::new([p, Player::default()]);
    g.phase = Phase::Main1;
    let original = g.player(One).battlefield[4].card.game_id.unwrap();
    g.cast_beholding(One, CastFrom::Hand(0), Target::None, original)
        .unwrap();
    assert_eq!(g.player(Two).exile[0].game_id, Some(original));
    g.resolve_top().unwrap();
    let champion = g.player(One).battlefield.last().unwrap().id;
    g.move_from_battlefield(One, champion, Destination::Hand)
        .unwrap();
    assert_eq!(g.stack_size(), 1);
    g.resolve_top().unwrap();
    assert_eq!(g.player(Two).hand[0].game_id, Some(original));
    assert!(g.player(Two).exile.is_empty());
}

#[test]
fn blight_chooses_a_creature_at_resolution_and_doubles_only_the_effect_counters() {
    let mut g = Game::new([
        player(0, &[CHAMPION, "Doubling Season", "Hill Giant"], &[]),
        player(0, &["Doubling Season", "Hill Giant", "Deadly Insect"], &[]),
    ]);
    g.phase = Phase::Main1;
    let champion = g.player(One).battlefield[0].id;
    let cost = g.player(One).battlefield[2].id;
    let insect = g.player(Two).battlefield[2].id;
    let giant = g.player(Two).battlefield[1].id;
    g.activate_player_ability_blighting(One, champion, Two, cost)
        .unwrap();
    assert_eq!(g.player(One).battlefield[2].minus_one_counters, 2);
    assert!(!g.player(One).battlefield[0].tapped);
    assert!(
        g.activate_player_ability_blighting(One, champion, Two, champion)
            .is_err()
    );
    g.move_from_battlefield(Two, giant, Destination::Hand)
        .unwrap();
    assert!(g.resolve_player_blight(giant).is_err());
    assert_eq!(g.stack_size(), 1);
    g.resolve_player_blight(insect).unwrap();
    assert!(
        g.player(Two)
            .graveyard
            .iter()
            .any(|c| c.name == "Deadly Insect")
    );
    let mut doubled = Game::new([
        player(0, &[CHAMPION], &[]),
        player(0, &["Doubling Season", "Hill Giant"], &[]),
    ]);
    doubled.phase = Phase::Main1;
    let source = doubled.player(One).battlefield[0].id;
    let target = doubled.player(Two).battlefield[1].id;
    doubled
        .activate_player_ability_blighting(One, source, Two, source)
        .unwrap();
    doubled.resolve_player_blight(target).unwrap();
    assert!(
        doubled
            .player(Two)
            .graveyard
            .iter()
            .any(|c| c.name == "Hill Giant")
    );
}

#[test]
fn counter_prohibition_prevents_paying_blight_and_sorcery_timing_applies_even_to_an_untapped_source()
 {
    let mut g = Game::new([
        player(0, &[CHAMPION, "Melira, Sylvok Outcast"], &[]),
        player(0, &["Blooming Stinger"], &[]),
    ]);
    let source = g.player(One).battlefield[0].id;
    for phase in [Phase::Combat, Phase::Main1] {
        g.phase = phase;
        assert!(
            g.activate_player_ability_blighting(One, source, Two, source)
                .is_err()
        );
        assert_eq!(g.player(One).life, 20);
        assert_eq!(g.stack_size(), 0);
    }
    let melira = g.player(One).battlefield[1].id;
    g.move_from_battlefield(One, melira, Destination::Hand)
        .unwrap();
    g.phase = Phase::Combat;
    assert!(
        g.activate_player_ability_blighting(One, source, Two, source)
            .is_err()
    );
    g.phase = Phase::Main1;
    g.activate_player_ability_blighting(One, source, Two, source)
        .unwrap();
    assert_eq!(g.player(One).life, 19);
}
