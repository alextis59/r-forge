use forge_native::{
    catalog::Catalog,
    duel::{main_phase_with_limit, parse_card},
    game::{
        Card, CastFrom, Destination, Game, InPlay, Outcome, Phase, Player, Seat,
        Seat::{One, Two},
        Target,
        aura::GraveyardAttachment,
        card_identity::PlayerZone,
        cauldron::GraveyardCard,
        depths::PermanentRef,
    },
    mana::Color,
};
use std::sync::OnceLock;

const DRAGON: &str = "Worldgorger Dragon";
const AURA: &str = "Animate Dead";
const BEAR: &str = "Grizzly Bears";

fn card(name: &str) -> Card<'static> {
    static CATALOG: OnceLock<Catalog> = OnceLock::new();
    let catalog = CATALOG.get_or_init(|| Catalog::installed().unwrap());
    parse_card(catalog.get(name).unwrap()).unwrap_or_else(|error| panic!("{name}: {error}"))
}

fn player(board: &[&str], hand: &[&str]) -> Player<'static> {
    let mut player = Player::default();
    for name in board {
        player.put_in_play(card(name));
    }
    player.hand = hand.iter().map(|name| card(name)).collect();
    player
}

fn fixture(outlet: bool) -> Game<'static> {
    let p = player(
        &["Swamp", "Swamp", "Island", "Island"],
        if outlet {
            &[AURA, "Stroke of Genius"]
        } else {
            &[AURA]
        },
    );
    let mut q = player(&["Forest", BEAR], &[]);
    q.graveyard.push(card(DRAGON));
    q.library = vec![card("Forest"); 6];
    let mut game = Game::new([p, q]);
    game.phase = Phase::Main1;
    game
}

fn permanent<'g>(game: &'g Game<'static>, seat: Seat, name: &str) -> &'g InPlay<'static> {
    game.player(seat)
        .battlefield
        .iter()
        .find(|body| body.card.name == name)
        .unwrap_or_else(|| panic!("{name} absent for {seat:?}"))
}

fn reference(game: &Game<'static>, seat: Seat, name: &str) -> PermanentRef {
    PermanentRef {
        controller: seat,
        id: permanent(game, seat, name).id,
    }
}

fn cast_aura(game: &mut Game<'static>) {
    let first = game
        .player(Two)
        .graveyard
        .iter()
        .find(|c| c.name == DRAGON)
        .unwrap()
        .graveyard_id
        .unwrap();
    game.cast_main(
        0,
        Target::Graveyard {
            owner: Two,
            first,
            second: None,
        },
    )
    .unwrap();
}

fn float_lands(game: &mut Game<'static>) {
    let lands: Vec<_> = game
        .player(One)
        .battlefield
        .iter()
        .filter(|b| b.card.is_land() && !b.tapped)
        .map(|b| {
            (
                b.id,
                if b.card.name == "Swamp" {
                    Color::Black
                } else {
                    Color::Blue
                },
            )
        })
        .collect();
    for (id, color) in lands {
        game.activate_mana(One, id, color, None).unwrap();
    }
}

fn trace(game: &Game<'static>, label: &str) {
    let p = game.player(One);
    let q = game.player(Two);
    let dragon = p.battlefield.iter().find(|b| b.card.name == DRAGON);
    let aura = p.battlefield.iter().find(|b| b.card.name == AURA);
    let enchanted = aura
        .and_then(|b| b.enchanted)
        .and_then(|host| {
            game.player(host.controller)
                .battlefield
                .iter()
                .find(|b| b.id == host.id)
                .map(|b| b.card.name)
        })
        .unwrap_or("-");
    println!(
        "TRACE worldgorger|{label}|{}|{}|{}|{}|{}|{}|{}|{}|{enchanted}|{}",
        p.battlefield
            .iter()
            .filter(|b| b.card.is_land() && !b.tapped)
            .count(),
        q.battlefield.len(),
        p.exile.len(),
        q.graveyard.iter().any(|c| c.name == DRAGON),
        dragon.is_some(),
        aura.is_some(),
        p.mana_pool.len(),
        game.stack_size(),
        dragon
            .and_then(InPlay::power_toughness)
            .map_or(0, |(power, _)| power),
    );
}

#[test]
fn worldgorger_trace() {
    let mut game = fixture(false);
    trace(&game, "initial");
    let physical = game.player(Two).graveyard[0].game_id;
    cast_aura(&mut game);
    game.resolve_top().unwrap();
    trace(&game, "aura-entered");
    game.resolve_top().unwrap();
    assert_eq!(permanent(&game, One, DRAGON).card.game_id, physical);
    trace(&game, "dragon-entered");
    float_lands(&mut game);
    game.resolve_top().unwrap();
    assert_eq!(game.player(One).exile.len(), 5);
    assert_eq!(
        permanent(&game, One, DRAGON).power_toughness(),
        Some((7, 7))
    );
    trace(&game, "exiled");
    game.resolve_top().unwrap();
    assert_eq!(game.player(Two).graveyard[0].game_id, physical);
    trace(&game, "sacrificed");
    game.resolve_top().unwrap();
    assert!(game.player(One).exile.is_empty());
    assert_eq!(game.player(One).battlefield.len(), 5);
    assert_eq!(game.player(One).mana_pool.len(), 2);
    trace(&game, "returned");
    game.resolve_top().unwrap();
    trace(&game, "reanimated");

    float_lands(&mut game);
    game.resolve_top().unwrap();
    game.resolve_top().unwrap();
    game.add_card_to_zone(One, PlayerZone::Graveyard, card("Runeclaw Bear"));
    game.resolve_stack().unwrap();
    assert!(game.player(Two).graveyard.iter().any(|c| c.name == DRAGON));
    assert_eq!(
        permanent(&game, One, AURA).enchanted,
        Some(reference(&game, One, "Runeclaw Bear"))
    );
    trace(&game, "escaped");

    let mut forced = fixture(false);
    cast_aura(&mut forced);
    for _ in 0..210 {
        if forced.outcome != Outcome::InProgress || forced.stack_size() == 0 {
            break;
        }
        forced.resolve_top().unwrap();
    }
    assert_eq!(forced.outcome, Outcome::Draw);
    println!("DIVERGENCE worldgorger|forced-loop|draw");
}

#[test]
fn a_departed_source_still_exiles_and_a_later_visit_does_not_return_that_group() {
    let mut game = Game::new([player(&["Forest", BEAR], &[DRAGON]), player(&[], &[])]);
    game.phase = Phase::Main1;
    game.put_from_hand_onto_battlefield(One, 0).unwrap();
    let first = reference(&game, One, DRAGON);
    game.move_from_battlefield(One, first.id, Destination::Hand)
        .unwrap();
    game.resolve_top().unwrap();
    assert!(game.player(One).exile.is_empty());
    game.resolve_top().unwrap();
    assert_eq!(game.player(One).exile.len(), 2);
    game.put_from_hand_onto_battlefield(One, 0).unwrap();
    game.resolve_top().unwrap();
    let second = reference(&game, One, DRAGON);
    assert_ne!(first, second);
    game.move_from_battlefield(One, second.id, Destination::Graveyard)
        .unwrap();
    game.resolve_stack().unwrap();
    assert_eq!(game.player(One).exile.len(), 2);
}

#[test]
fn the_return_follows_the_dragon_and_restores_permanents_to_their_owners() {
    let mut game = Game::new([
        player(
            &["Island", "Island", "Island", "Island", "Island"],
            &["Mind Control", DRAGON],
        ),
        player(
            &["Island", "Island", "Island", "Island", "Island", BEAR],
            &["Mind Control"],
        ),
    ]);
    game.phase = Phase::Main1;
    game.cast_main(0, reference(&game, Two, BEAR).target())
        .unwrap();
    game.resolve_stack().unwrap();
    assert_eq!(permanent(&game, One, BEAR).card.owner, Some(Two));
    game.put_from_hand_onto_battlefield(One, 0).unwrap();
    game.resolve_stack().unwrap();
    assert_eq!(game.player(Two).exile[0].name, BEAR);
    game.active = Two;
    game.cast_main(0, reference(&game, One, DRAGON).target())
        .unwrap();
    game.resolve_stack().unwrap();
    let dragon = reference(&game, Two, DRAGON);
    game.move_from_battlefield(Two, dragon.id, Destination::Graveyard)
        .unwrap();
    game.resolve_stack().unwrap();
    assert_eq!(game.player(One).battlefield.len(), 5);
    assert_eq!(game.player(Two).battlefield.len(), 6);
    assert_eq!(permanent(&game, Two, BEAR).card.owner, Some(Two));
    assert_eq!(game.player(One).exile[0].name, "Mind Control");
}

#[test]
fn an_outlet_can_spend_floating_mana_after_lands_return() {
    let mut game = fixture(true);
    cast_aura(&mut game);
    game.resolve_top().unwrap();
    game.resolve_top().unwrap();
    for _ in 0..3 {
        float_lands(&mut game);
        for _ in 0..4 {
            game.resolve_top().unwrap();
        }
    }
    assert_eq!(game.player(One).mana_pool.len(), 10);
    game.cast_from_x(CastFrom::Hand(0), Target::Player(Two), 7)
        .unwrap();
    game.resolve_top().unwrap();
    assert_eq!(game.outcome, Outcome::Win(One));
}

#[test]
fn a_returning_aura_can_continue_the_loop_with_a_choice_of_creatures() {
    let mut game = fixture(false);
    cast_aura(&mut game);
    for _ in 0..4 {
        game.resolve_top().unwrap();
    }
    game.add_card_to_zone(One, PlayerZone::Graveyard, card("Runeclaw Bear"));
    let aura = game
        .player(One)
        .exile
        .iter()
        .find(|c| c.name == AURA)
        .unwrap();
    let mut choice = GraveyardAttachment {
        owner: One,
        aura_exile_id: aura.exile_id.unwrap(),
        enchanted: GraveyardCard {
            owner: Two,
            id: u64::MAX,
        },
    };
    assert!(
        game.resolve_linked_exile_with_graveyard_attachments(&[choice])
            .is_err()
    );
    assert_eq!(game.player(One).exile.len(), 5);
    assert_eq!(game.stack_size(), 1);
    choice.enchanted.id = game.player(Two).graveyard[0].graveyard_id.unwrap();
    game.resolve_linked_exile_with_graveyard_attachments(&[choice])
        .unwrap();
    game.resolve_top().unwrap();
    assert_eq!(
        permanent(&game, One, AURA).enchanted,
        Some(reference(&game, One, DRAGON))
    );
    assert_eq!(game.player(One).graveyard[0].name, "Runeclaw Bear");
    for _ in 0..55 {
        game.resolve_top().unwrap();
        game.resolve_top().unwrap();
        choice.aura_exile_id = game
            .player(One)
            .exile
            .iter()
            .find(|c| c.name == AURA)
            .unwrap()
            .exile_id
            .unwrap();
        choice.enchanted.id = game.player(Two).graveyard[0].graveyard_id.unwrap();
        game.resolve_linked_exile_with_graveyard_attachments(&[choice])
            .unwrap();
        game.resolve_top().unwrap();
    }
    game.resolve_stack().unwrap();
    assert_eq!(game.outcome, Outcome::InProgress);
    assert_eq!(
        permanent(&game, One, AURA).enchanted,
        Some(reference(&game, One, "Runeclaw Bear"))
    );
}

#[test]
fn a_forced_loop_draws_but_the_ai_does_not_start_it_without_an_outlet() {
    let mut game = fixture(false);
    main_phase_with_limit(&mut game, Default::default(), 1).unwrap();
    assert_eq!(game.player(One).hand[0].name, AURA);
    assert_eq!(game.player(Two).graveyard[0].name, DRAGON);
    cast_aura(&mut game);
    game.resolve_stack().unwrap();
    assert_eq!(game.outcome, Outcome::Draw);
}

#[test]
#[ignore = "local warmed benchmark"]
fn worldgorger_benchmark() {
    for batch in 0..9 {
        let mut game = fixture(false);
        cast_aura(&mut game);
        game.resolve_top().unwrap();
        game.resolve_top().unwrap();
        let start = std::time::Instant::now();
        for _ in 0..25 {
            float_lands(&mut game);
            for _ in 0..4 {
                game.resolve_top().unwrap();
            }
        }
        let elapsed = start.elapsed().as_nanos();
        assert_eq!(game.player(One).mana_pool.len(), 98);
        assert_eq!(game.stack_size(), 1);
        assert_eq!(permanent(&game, One, DRAGON).card.name, DRAGON);
        assert!(game.player(One).exile.is_empty());
        if batch >= 2 {
            println!("BENCH {elapsed}");
        }
    }
}
