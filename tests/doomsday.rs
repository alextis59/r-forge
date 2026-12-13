use forge_native::{
    catalog::Catalog,
    duel::parse_card,
    game::{
        Card, Game, Outcome, Phase, Player,
        Seat::{One, Two},
        Target,
        doomsday::PileCard,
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
fn cut(life: i32, library: &[&str], graveyard: &[&str]) -> Game<'static> {
    let mut p = Player::default();
    p.life = life;
    p.library = library.iter().rev().map(|s| card(s)).collect();
    p.graveyard = graveyard.iter().map(|s| card(s)).collect();
    p.hand.push(card("Doomsday"));
    for _ in 0..3 {
        p.put_in_play(card("Swamp"));
    }
    let mut g = Game::new([p, Player::default()]);
    g.phase = Phase::Main1;
    g.cast_main(0, Target::None).unwrap();
    g
}
#[test]
fn the_player_chooses_physical_cards_from_both_zones_and_sets_every_draw_in_order() {
    let mut g = cut(
        19,
        &["Island", "Forest", "Plains", "Mountain"],
        &["Poxwalkers", "Island", "Grizzly Bears"],
    );
    let ids: Vec<_> = g
        .player(One)
        .graveyard
        .iter()
        .map(|c| c.graveyard_id.unwrap())
        .collect();
    let choice = [
        PileCard::Graveyard(ids[0]),
        PileCard::Library(0),
        PileCard::Graveyard(ids[1]),
        PileCard::Library(2),
        PileCard::Library(3),
    ];
    for bad in [
        &choice[..4],
        &[choice[0], choice[0], choice[1], choice[2], choice[3]],
        &[
            choice[0],
            choice[1],
            choice[2],
            choice[3],
            PileCard::Library(8),
        ],
    ] {
        assert!(g.resolve_doomsday_choosing(bad).is_err());
        assert_eq!(g.stack_size(), 1);
        assert_eq!(g.player(One).life, 19);
        assert!(g.player(One).exile.is_empty());
    }
    g.resolve_doomsday_choosing(&choice).unwrap();
    assert_eq!(g.player(One).life, 9);
    let p = g.player(One);
    assert_eq!(
        p.library.iter().rev().map(|c| c.name).collect::<Vec<_>>(),
        ["Poxwalkers", "Island", "Island", "Plains", "Mountain"]
    );
    assert!(p.library.iter().all(|c| c.graveyard_id.is_none()));
    assert_eq!(p.graveyard.len(), 1);
    assert_eq!(p.graveyard[0].name, "Doomsday");
    assert_eq!(
        p.exile.iter().map(|c| c.name).collect::<Vec<_>>(),
        ["Forest", "Grizzly Bears"]
    );
    g.draw_cards(One, 2);
    assert_eq!(g.player(One).hand[0].name, "Poxwalkers");
}
#[test]
fn an_empty_or_short_search_keeps_every_card_and_still_loses_life() {
    let mut g = cut(1, &[], &[]);
    g.resolve_doomsday_choosing(&[]).unwrap();
    assert_eq!(g.outcome, Outcome::Win(Two));
    let mut g = cut(20, &["Island"], &["Swamp"]);
    let id = g.player(One).graveyard[0].graveyard_id.unwrap();
    assert!(
        g.resolve_doomsday_choosing(&[PileCard::Library(0)])
            .is_err()
    );
    g.resolve_doomsday_choosing(&[PileCard::Library(0), PileCard::Graveyard(id)])
        .unwrap();
    assert_eq!(g.player(One).life, 10);
    assert!(g.player(One).exile.is_empty());
}
#[test]
fn a_countered_doomsday_leaves_its_casters_life_and_library_intact() {
    let mut p = Player::default();
    p.hand.push(card("Doomsday"));
    p.library = vec![card("Island"); 8];
    for _ in 0..3 {
        p.put_in_play(card("Swamp"));
    }
    let mut opp = Player::default();
    opp.hand.push(card("Counterspell"));
    for _ in 0..2 {
        opp.put_in_play(card("Island"));
    }
    let mut g = Game::new([p, opp]);
    g.phase = Phase::Main1;
    g.cast_main(0, Target::None).unwrap();
    g.resolve_with_responses().unwrap();
    let p = g.player(One);
    assert_eq!(p.library.len(), 8);
    assert_eq!(p.life, 20);
    assert!(p.exile.is_empty());
    assert_eq!(p.graveyard[0].name, "Doomsday");
}
#[test]
fn targeted_draw_can_deck_an_opponent_and_rejects_nonplayer_targets() {
    let mut p = Player::default();
    p.hand.push(card("Ancestral Recall"));
    p.put_in_play(card("Island"));
    let mut opp = Player::default();
    opp.put_in_play(card("Grizzly Bears"));
    opp.library = vec![card("Mountain"); 2];
    let id = opp.battlefield[0].id;
    let mut g = Game::new([p, opp]);
    g.phase = Phase::Main1;
    for target in [
        Target::None,
        Target::Creature {
            controller: Two,
            id,
        },
    ] {
        assert!(g.cast_main(0, target).is_err());
    }
    g.cast_main(0, Two).unwrap();
    g.resolve_top().unwrap();
    assert_eq!(g.outcome, Outcome::Win(One));
    assert_eq!(g.player(Two).hand.len(), 2);
}

#[test]
fn black_lotus_produces_one_batch_of_the_chosen_color_and_the_ai_conserves_it() {
    use forge_native::game::CastFrom;
    let mut p = Player::default();
    p.put_in_play(card("Black Lotus"));
    p.hand = vec![card("Runeclaw Bear"), card("Wind Drake")];
    let mut g = Game::new([p, Player::default()]);
    g.phase = Phase::Main1;
    let mut manual = g.clone();
    assert!(g.try_ai_cast(CastFrom::Hand(0), |_| Target::None).is_err());
    assert!(g.player(One).graveyard.is_empty());
    manual.cast_main(0, Target::None).unwrap();
    assert_eq!(manual.player(One).mana_pool, [16]);
    assert_eq!(manual.player(One).graveyard[0].name, "Black Lotus");
    g.try_ai_cast(CastFrom::Hand(1), |_| Target::None).unwrap();
    g.resolve_top().unwrap();
    assert_eq!(g.player(One).battlefield[0].card.name, "Wind Drake");
    assert!(g.player(One).mana_pool.is_empty());
}
