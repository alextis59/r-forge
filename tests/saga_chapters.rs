use forge_native::{
    catalog::Catalog,
    duel::parse_card,
    game::{
        Card, CastFrom, Destination, Game, Phase, Player, Seat,
        Seat::{Four, One, Three, Two},
        Target,
        card_identity::PlayerZone,
        cauldron::GraveyardCard,
        depths::PermanentRef,
    },
};
use std::sync::OnceLock;

const SAGA: &str = "The Eldest Reborn";

fn card(name: &str) -> Card<'static> {
    static DB: OnceLock<Catalog> = OnceLock::new();
    parse_card(
        DB.get_or_init(|| Catalog::installed().unwrap())
            .get(name)
            .unwrap(),
    )
    .unwrap()
}

fn chapter(game: &mut Game) {
    game.phase = Phase::Draw;
    game.advance().unwrap();
}

fn duel(victim: Option<&str>) -> Game<'static> {
    let (mut active, mut opponent) = (Player::default(), Player::default());
    for _ in 0..5 {
        active.put_in_play(card("Swamp"));
    }
    active.hand.push(card(SAGA));
    opponent.hand.push(card("Forest"));
    opponent.put_in_play(card("Island"));
    if let Some(name) = victim {
        opponent.put_in_play(card(name));
    }
    let mut game = Game::new([active, opponent]);
    game.phase = Phase::Main1;
    game.cast_main(0, Target::None).unwrap();
    game.resolve_top().unwrap();
    game
}

fn grave(game: &Game, seat: Seat, name: &str) -> GraveyardCard {
    let card = game
        .player(seat)
        .graveyard
        .iter()
        .find(|c| c.name == name)
        .unwrap();
    GraveyardCard {
        owner: seat,
        id: card.graveyard_id.unwrap(),
    }
}

fn names<'a>(cards: impl Iterator<Item = &'a str>) -> String {
    let mut names: Vec<_> = cards.collect();
    names.sort_unstable();
    names.join(",")
}

fn trace(game: &Game, mode: &str, step: &str) {
    let active = game.player(One);
    let opponent = game.player(Two);
    let lore = active
        .battlefield
        .iter()
        .find(|b| b.card.name == SAGA)
        .map_or(0, |b| b.lore_counters);
    let returned = active
        .battlefield
        .iter()
        .find(|b| b.card.owner == Some(Two));
    println!(
        "TRACE eldest-chapters|{mode}|{step}|{}|{lore}|{}|{}|{}|{}|{}|{}",
        game.stack_size(),
        returned.map_or("", |b| b.card.name),
        returned.map_or(0, |b| b.loyalty_counters),
        names(
            opponent
                .battlefield
                .iter()
                .filter(|b| !b.card.is_land())
                .map(|b| b.card.name)
        ),
        names(active.graveyard.iter().map(|c| c.name)),
        names(opponent.graveyard.iter().map(|c| c.name)),
        opponent.hand.len(),
    );
}

#[test]
fn each_chapter_resolves_and_reanimation_preserves_ownership() {
    for (mode, victim) in [
        ("creature", Some("Grizzly Bears")),
        ("walker", Some("Jace Beleren")),
        ("empty", None),
        ("countered", Some("Jace Beleren")),
    ] {
        let mut game = duel(victim);
        trace(&game, mode, "first");
        let island = game.player(Two).battlefield[0].id;
        assert!(game.resolve_saga_sacrifices([None, Some(island)]).is_err());
        let id = game.player(Two).battlefield.get(1).map(|body| body.id);
        game.resolve_saga_sacrifices([None, id]).unwrap();
        trace(&game, mode, "after-first");
        chapter(&mut game);
        trace(&game, mode, "second");
        assert!(game.resolve_saga_discards(|_, _, _| vec![1]).is_err());
        assert_eq!(game.stack_size(), 1);
        game.resolve_top_choosing_discards(|hand, n| {
            assert_eq!(n, 1);
            assert_eq!(hand[0].name, "Forest");
            vec![0]
        })
        .unwrap();
        trace(&game, mode, "after-second");
        chapter(&mut game);
        trace(&game, mode, "third");
        if let Some(victim) = victim {
            let target = grave(&game, Two, victim);
            assert_eq!(game.saga_graveyard_target(), Some(target));
            let forest = grave(&game, Two, "Forest");
            assert!(game.choose_saga_graveyard_target(forest).is_err());
            game.choose_saga_graveyard_target(target).unwrap();
            if mode == "countered" {
                game.add_card_to_zone(Two, PlayerZone::Hand, card("Stifle"));
                let chapter = game.abilities_on_stack().next_back().unwrap().id;
                game.cast_with_priority(Two, CastFrom::Hand(0), Target::Ability(chapter), 0)
                    .unwrap();
                assert!(game.choose_saga_graveyard_target(target).is_err());
                game.resolve_top().unwrap();
            } else {
                game.resolve_top().unwrap();
                let returned = game
                    .player(One)
                    .battlefield
                    .iter()
                    .find(|b| b.card.name == victim)
                    .unwrap();
                assert_eq!(returned.card.owner, Some(Two));
                assert_eq!(
                    returned.loyalty_counters,
                    if mode == "walker" { 3 } else { 0 }
                );
            }
        } else {
            assert_eq!(game.stack_size(), 0);
        }
        assert_eq!(game.player(One).graveyard.last().unwrap().name, SAGA);
        trace(&game, mode, "after-third");
    }
}

#[test]
fn a_chapter_keeps_its_graveyard_visit_when_the_saga_leaves_or_the_target_is_exiled() {
    let mut game = duel(Some("Grizzly Bears"));
    game.resolve_top().unwrap();
    chapter(&mut game);
    game.resolve_top().unwrap();
    let target = grave(&game, Two, "Grizzly Bears");
    game.add_card_to_zone(One, PlayerZone::Graveyard, card("Serra Angel"));
    let own = grave(&game, One, "Serra Angel");
    let cauldron =
        game.add_card_to_zone(Two, PlayerZone::Battlefield, card("Agatha's Soul Cauldron"));
    chapter(&mut game);
    game.choose_saga_graveyard_target(target).unwrap();
    let mut lost_target = game.clone();
    let host = lost_target
        .player(Two)
        .battlefield
        .iter()
        .find(|b| b.card.game_id == Some(cauldron))
        .unwrap()
        .id;
    lost_target
        .activate_cauldron_exile(
            PermanentRef {
                controller: Two,
                id: host,
            },
            target,
        )
        .unwrap();
    lost_target.resolve_top().unwrap();
    assert!(lost_target.choose_saga_graveyard_target(own).is_err());
    lost_target.resolve_top().unwrap();
    assert_eq!(lost_target.player(One).graveyard.last().unwrap().name, SAGA);
    assert_eq!(lost_target.player(Two).exile[0].name, "Grizzly Bears");

    let saga = game.player(One).battlefield.last().unwrap().id;
    game.move_from_battlefield(One, saga, Destination::Hand)
        .unwrap();
    game.resolve_top().unwrap();
    assert_eq!(game.player(One).hand[0].name, SAGA);
    assert_eq!(
        game.player(One).battlefield.last().unwrap().card.name,
        "Grizzly Bears"
    );
}

#[test]
fn group_chapters_affect_all_opponents_and_leave_a_teammate_alone() {
    let mut active = Player::default();
    active.hand.push(card(SAGA));
    let mut other = Player::default();
    other.put_in_play(card("Grizzly Bears"));
    other.hand.push(card("Forest"));
    let mut game = Game::before_table_play(
        vec![active, other.clone(), other.clone(), other],
        One,
        &[Some(0), Some(0), Some(1), Some(1)],
    )
    .unwrap();
    game.put_from_hand_onto_battlefield(One, 0).unwrap();
    let choices = [
        None,
        None,
        Some(game.player(Three).battlefield[0].id),
        Some(game.player(Four).battlefield[0].id),
    ];
    game.resolve_saga_sacrifices(choices).unwrap();
    assert_eq!(game.player(Two).battlefield.len(), 1);
    assert!(game.player(Three).battlefield.is_empty());
    assert!(game.player(Four).battlefield.is_empty());
    chapter(&mut game);
    let mut asked = Vec::new();
    assert!(
        game.resolve_saga_discards(|seat, _, _| {
            asked.push(seat);
            if seat == Three { vec![0] } else { vec![1] }
        })
        .is_err()
    );
    assert_eq!(asked, [Three, Four]);
    assert_eq!(game.player(Three).hand.len(), 1);
    game.resolve_saga_discards(|_, _, _| vec![0]).unwrap();
    assert!(game.player(Three).hand.is_empty());
    assert!(game.player(Four).hand.is_empty());
    assert_eq!(game.player(Two).hand.len(), 1);
}

#[test]
fn a_skipped_final_chapter_waits_for_the_earlier_chapters_already_on_the_stack() {
    let mut active = Player::default();
    active.hand.push(card(SAGA));
    active.put_in_play(card("Doubling Season"));
    active.put_in_play(card("Doubling Season"));
    let mut opponent = Player::default();
    opponent.hand.push(card("Forest"));
    opponent.put_in_play(card("Grizzly Bears"));
    let mut game = Game::new([active, opponent]);
    game.phase = Phase::Main1;
    game.put_from_hand_onto_battlefield(One, 0).unwrap();
    assert_eq!(game.player(One).battlefield[2].lore_counters, 4);
    assert_eq!(game.stack_size(), 2);
    game.resolve_top().unwrap();
    assert!(game.player(One).graveyard.is_empty());
    game.resolve_top().unwrap();
    assert_eq!(game.stack_size(), 0);
    assert_eq!(game.player(One).graveyard[0].name, SAGA);
    assert_eq!(game.player(Two).graveyard.len(), 2);
}
