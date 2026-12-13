use forge_native::{
    catalog::Catalog,
    duel::parse_card,
    game::{
        Card, CastFrom, Destination, Game, GraveyardAttackCast, Phase, Player, Seat,
        Seat::{Four, One, Three, Two},
        Target,
        board_ability::{Play, Targets},
        card_identity::PlayerZone,
        depths::PermanentRef,
        library_play::{Cast, SpellFace},
        split_card::Half,
    },
};
use std::sync::OnceLock;

const LANTERN: &str = "Soul-Guide Lantern";
const BILBO: &str = "Bilbo, Thief in the Night";

fn card(name: &str) -> Card<'static> {
    static CATALOG: OnceLock<Catalog> = OnceLock::new();
    let catalog = CATALOG.get_or_init(|| Catalog::installed().unwrap());
    parse_card(catalog.get(name).unwrap()).unwrap_or_else(|error| panic!("{name}: {error}"))
}

fn player(board: &[&str], hand: &[&str], graveyard: &[&str]) -> Player<'static> {
    let mut player = Player::default();
    player.library = vec![card("Island"); 6];
    player.hand = hand.iter().map(|name| card(name)).collect();
    player.graveyard = graveyard.iter().map(|name| card(name)).collect();
    for name in board {
        player.put_in_play(card(name));
        player.battlefield.last_mut().unwrap().summoning_sick = false;
    }
    player
}

fn graveyard_id(game: &Game, seat: Seat, name: &str) -> u64 {
    game.player(seat)
        .graveyard
        .iter()
        .find(|c| c.display_name() == name)
        .unwrap()
        .graveyard_id
        .unwrap()
}

fn enter_lantern(game: &mut Game<'static>, owner: Seat, name: &str) -> PermanentRef {
    let hand = game.player(One).hand.len();
    game.add_card_to_zone(One, PlayerZone::Hand, card(LANTERN));
    game.put_from_hand_onto_battlefield(One, hand).unwrap();
    game.choose_entry_card_target(Target::Graveyard {
        owner,
        first: graveyard_id(game, owner, name),
        second: None,
    })
    .unwrap();
    game.resolve_top().unwrap();
    PermanentRef {
        controller: One,
        id: game.player(One).battlefield.last().unwrap().id,
    }
}

#[test]
fn lantern_can_exile_one_card_then_sacrifice_itself_to_exile_opponents_graveyards() {
    let mut game = Game::new([
        player(&[], &[], &["Swamp"]),
        player(&[], &[], &["Forest", "Mountain"]),
    ]);
    game.phase = Phase::Main1;
    let lantern = enter_lantern(&mut game, Two, "Forest");
    let play = Play {
        source: lantern,
        ability: 0,
        targets: Targets::All,
    };
    assert!(
        game.activate_board_ability(Play {
            targets: Targets::Player(Two),
            ..play
        })
        .is_err()
    );
    game.activate_board_ability(play).unwrap();
    assert!(game.player(One).battlefield.is_empty());
    assert_eq!(game.player(Two).graveyard.len(), 1);
    game.add_card_to_zone(Two, PlayerZone::Graveyard, card("Plains"));
    game.resolve_top().unwrap();
    let own = game.player(One).graveyard.len();
    let opposing = game.player(Two).graveyard.len();
    let exiled = game.player(Two).exile.len();
    assert_eq!((own, opposing, exiled), (2, 0, 3));
    println!("TRACE lantern-bilbo|lantern-purge|{own}|{opposing}|{exiled}");
}

#[test]
fn lantern_preserves_allied_graveyards_and_exiles_through_player_protection() {
    let mut game = Game::before_table_play(
        vec![
            player(&[], &[], &["Swamp"]),
            player(&[], &["Teferi's Protection"], &["Forest"]),
            player(&[], &[], &["Mountain"]),
            player(&[], &[], &["Plains"]),
        ],
        One,
        &[Some(0), Some(1), Some(0), Some(1)],
    )
    .unwrap();
    game.phase = Phase::Main1;
    let lantern = enter_lantern(&mut game, One, "Swamp");
    game.cast_without_paying(Two, 0, Target::None).unwrap();
    game.resolve_top().unwrap();
    game.activate_board_ability(Play {
        source: lantern,
        ability: 0,
        targets: Targets::All,
    })
    .unwrap();
    game.resolve_top().unwrap();
    assert_eq!(game.player(One).graveyard[0].name, LANTERN);
    assert_eq!(game.player(Three).graveyard[0].name, "Mountain");
    assert!(game.player(Two).graveyard.is_empty());
    assert!(game.player(Four).graveyard.is_empty());
}

#[test]
fn lantern_draw_cost_includes_one_mana_and_sacrifices_it_before_the_draw() {
    let mut game = Game::new([
        player(&["Island"], &[], &["Forest"]),
        player(&[], &[], &["Swamp"]),
    ]);
    game.phase = Phase::Main1;
    let lantern = enter_lantern(&mut game, One, "Forest");
    game.activate_draw(One, lantern.id).unwrap();
    assert!(game.player(One).battlefield[0].tapped);
    assert_eq!(game.player(One).graveyard[0].name, LANTERN);
    assert!(game.player(One).hand.is_empty());
    game.resolve_top().unwrap();
    let hand = game.player(One).hand.len();
    let own_exile = game.player(One).exile.len();
    let opposing_yard = game.player(Two).graveyard.len();
    assert_eq!((hand, own_exile, opposing_yard), (1, 1, 1));
    println!("TRACE lantern-bilbo|lantern-draw|{hand}|{own_exile}|{opposing_yard}");
}

fn attack(lands: &[&str], yard: &[&str], defender_hand: &[&str]) -> Game<'static> {
    let board = [&[BILBO], lands].concat();
    let mut game = Game::new([
        player(&board, &[], yard),
        player(&["Island", "Island"], defender_hand, &["Lightning Strike"]),
    ]);
    game.phase = Phase::Combat;
    game.declare_attacks_at(&[0], &[], |_| true).unwrap();
    assert_eq!(game.stack_size(), 1);
    game
}

fn choice(game: &Game, name: &str, target: Target) -> GraveyardAttackCast<'static> {
    GraveyardAttackCast {
        id: graveyard_id(game, One, name),
        cast: Cast {
            target,
            ..Default::default()
        },
    }
}

#[test]
fn bilbo_pays_the_discounted_cost_and_exiles_a_resolved_or_countered_instant() {
    for (mode, counter) in [("resolved", false), ("countered", true)] {
        let mut game = attack(&["Mountain"], &["Lightning Strike"], &["Counterspell"]);
        let cast = choice(&game, "Lightning Strike", Target::Player(Two));
        game.resolve_attack_graveyard_cast(Some(cast)).unwrap();
        let paid = game.player(One).battlefield[1].tapped;
        if counter {
            let id = game.top_spell_id().unwrap();
            game.cast_with_priority(Two, CastFrom::Hand(0), Target::Spell(id), 0)
                .unwrap();
        }
        game.resolve_stack().unwrap();
        let life = game.player(Two).life;
        let exiled = game.player(One).exile.len();
        assert_eq!(
            (life, exiled, paid),
            (if counter { 20 } else { 17 }, 1, true)
        );
        assert!(game.player(One).graveyard.is_empty());
        println!("TRACE lantern-bilbo|bilbo-{mode}|{life}|{exiled}|{paid}");
    }
}

#[test]
fn bilbo_does_not_exile_a_spell_when_it_returns_to_hand() {
    let mut game = attack(&["Mountain"], &["Lightning Strike"], &["Remand"]);
    let cast = choice(&game, "Lightning Strike", Target::Player(Two));
    game.resolve_attack_graveyard_cast(Some(cast)).unwrap();
    let id = game.top_spell_id().unwrap();
    game.cast_with_priority(Two, CastFrom::Hand(0), Target::Spell(id), 0)
        .unwrap();
    game.resolve_stack().unwrap();
    let hand = &game.player(One).hand;
    let exile = &game.player(One).exile;
    assert_eq!(hand[0].name, "Lightning Strike");
    assert!(exile.is_empty());
    println!(
        "TRACE lantern-bilbo|bilbo-returned|{}|{}",
        hand.len(),
        exile.len()
    );
}

#[test]
fn bilbos_automatic_choice_skips_a_creature_and_casts_an_affordable_instant() {
    let mut game = attack(&["Mountain"], &["Grizzly Bears", "Lightning Strike"], &[]);
    game.resolve_stack().unwrap();
    assert_eq!(game.player(Two).life, 17);
    assert_eq!(game.player(One).graveyard[0].name, "Grizzly Bears");
    assert_eq!(game.player(One).exile[0].name, "Lightning Strike");
}

#[test]
fn bilbo_casts_an_artifact_after_its_own_source_leaves_the_battlefield() {
    let mut game = attack(&["Island", "Island"], &["Mind Stone"], &[]);
    let source = game.player(One).battlefield[0].id;
    let cast = choice(&game, "Mind Stone", Target::None);
    game.move_from_battlefield(One, source, Destination::Hand)
        .unwrap();
    game.resolve_attack_graveyard_cast(Some(cast)).unwrap();
    game.resolve_top().unwrap();
    let artifact = game
        .player(One)
        .battlefield
        .iter()
        .any(|b| b.card.name == "Mind Stone");
    let tapped = game
        .player(One)
        .battlefield
        .iter()
        .filter(|b| b.card.is_land() && b.tapped)
        .count();
    assert_eq!((artifact, tapped), (true, 2));
    assert!(game.player(One).exile.is_empty());
    println!("TRACE lantern-bilbo|bilbo-artifact|{artifact}|{tapped}");
}

#[test]
fn bilbo_leaves_a_countered_artifact_in_the_graveyard() {
    let mut game = attack(&["Island"], &["Mind Stone"], &["Counterspell"]);
    let cast = choice(&game, "Mind Stone", Target::None);
    game.resolve_attack_graveyard_cast(Some(cast)).unwrap();
    let id = game.top_spell_id().unwrap();
    game.cast_with_priority(Two, CastFrom::Hand(0), Target::Spell(id), 0)
        .unwrap();
    game.resolve_stack().unwrap();
    assert_eq!(game.player(One).graveyard[0].name, "Mind Stone");
    assert!(game.player(One).exile.is_empty());
}

#[test]
fn bilbo_reduces_the_generic_payment_for_a_sorcery_with_x() {
    let mut game = attack(&["Mountain", "Island"], &["Banefire"], &[]);
    let mut cast = choice(&game, "Banefire", Target::Player(Two));
    cast.cast.x = 2;
    game.resolve_attack_graveyard_cast(Some(cast)).unwrap();
    game.resolve_stack().unwrap();
    assert_eq!(game.player(Two).life, 18);
    assert_eq!(game.player(One).exile[0].name, "Banefire");
    assert!(
        game.player(One).battlefield[1..]
            .iter()
            .all(|body| body.tapped)
    );
}

#[test]
fn bilbo_can_decline_and_rejects_creatures_foreign_graveyard_visits_and_unpayable_spells() {
    let mut game = attack(&[], &["Grizzly Bears", "Lightning Strike"], &[]);
    let foreign = GraveyardAttackCast {
        id: graveyard_id(&game, Two, "Lightning Strike"),
        cast: Cast {
            target: Target::Player(Two),
            ..Default::default()
        },
    };
    for cast in [
        choice(&game, "Grizzly Bears", Target::None),
        foreign,
        choice(&game, "Lightning Strike", Target::Player(Two)),
    ] {
        assert!(game.resolve_attack_graveyard_cast(Some(cast)).is_err());
        assert_eq!(game.stack_size(), 1);
    }
    game.resolve_attack_graveyard_cast(None).unwrap();
    assert_eq!(game.stack_size(), 0);
    assert_eq!(game.player(One).graveyard.len(), 2);
}

#[test]
fn bilbo_can_pay_for_a_split_half_and_exiles_the_full_card() {
    let mut game = attack(&["Island"], &["Fire // Ice"], &[]);
    let island = game.player(Two).battlefield[0].id;
    let mut cast = choice(
        &game,
        "Fire // Ice",
        Target::Creature {
            controller: Two,
            id: island,
        },
    );
    cast.cast.face = SpellFace::Split(Half::Right);
    game.resolve_attack_graveyard_cast(Some(cast)).unwrap();
    game.resolve_top().unwrap();
    assert!(game.player(Two).battlefield[0].tapped);
    assert_eq!(game.player(One).exile[0].display_name(), "Fire // Ice");
    assert_eq!(game.player(One).hand.len(), 1);
}
