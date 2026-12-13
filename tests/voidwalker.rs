use forge_native::{
    catalog::Catalog,
    duel::{AiPolicy, PriorityPlay, choose_priority_play, parse_card},
    game::{
        Card, CastFrom, Destination, ExiledCard, Game, Phase, Player, Seat,
        Seat::{One, Three, Two},
        Target,
        board_ability::{Play, Targets},
        depths::PermanentRef,
    },
};
use std::sync::OnceLock;

const DAUTHI: &str = "Dauthi Voidwalker";

fn card(name: &str) -> Card<'static> {
    static CATALOG: OnceLock<Catalog> = OnceLock::new();
    let catalog = CATALOG.get_or_init(|| Catalog::installed().unwrap());
    parse_card(catalog.get(name).unwrap()).unwrap_or_else(|error| panic!("{name}: {error}"))
}

fn player(board: &[&str], hand: &[&str], top_first: &[&str]) -> Player<'static> {
    let mut player = Player::default();
    player.hand = hand.iter().map(|name| card(name)).collect();
    player.library = top_first.iter().rev().map(|name| card(name)).collect();
    for name in board {
        player.put_in_play(card(name));
        player.battlefield.last_mut().unwrap().summoning_sick = false;
    }
    player
}

fn game(one: Player<'static>, two: Player<'static>) -> Game<'static> {
    let mut game = Game::new([one, two]);
    game.phase = Phase::Main1;
    game
}

fn body(game: &Game, seat: Seat, name: &str) -> PermanentRef {
    let id = game
        .player(seat)
        .battlefield
        .iter()
        .find(|body| body.card.name == name)
        .unwrap()
        .id;
    PermanentRef {
        controller: seat,
        id,
    }
}

fn cast(game: &mut Game, seat: Seat, name: &str, target: Target) {
    let index = game
        .player(seat)
        .hand
        .iter()
        .position(|c| c.name == name)
        .unwrap();
    game.cast_with_priority(seat, CastFrom::Hand(index), target, 0)
        .unwrap();
}

fn exile(game: &Game, owner: Seat, name: &str) -> ExiledCard {
    let exile_id = game
        .player(owner)
        .exile
        .iter()
        .find(|c| c.name == name)
        .unwrap()
        .exile_id
        .unwrap();
    ExiledCard { owner, exile_id }
}

fn walker(game: &Game, controller: Seat) -> Play {
    Play {
        source: body(game, controller, DAUTHI),
        ability: 0,
        targets: Targets::All,
    }
}

fn free(card: ExiledCard) -> CastFrom {
    CastFrom::FreeExile {
        owner: card.owner,
        id: card.exile_id,
    }
}

#[test]
fn walker_marks_opponents_milled_and_countered_cards() {
    let mut game = game(
        player(
            &[DAUTHI, "Island", "Island"],
            &["Counterspell"],
            &["Forest"],
        ),
        player(&["Mountain"], &["Shock"], &["Grizzly Bears", "Island"]),
    );
    game.mill(One, 1);
    game.mill(Two, 2);
    cast(&mut game, Two, "Shock", Target::Player(One));
    let spell = game.top_spell_id().unwrap();
    cast(&mut game, One, "Counterspell", Target::Spell(spell));
    game.resolve_stack().unwrap();
    let opponent = game.player(Two);
    assert!(opponent.graveyard.is_empty());
    let marked = opponent
        .exile
        .iter()
        .filter(|c| c.void_counters == 1)
        .count();
    let own = game.player(One).graveyard.len();
    assert_eq!((marked, own), (3, 2));
    println!("TRACE voidwalker|mill-and-counter|{marked}|{own}");
}

#[test]
fn walker_uses_the_pre_move_battlefield_and_prevents_death_triggers() {
    let mut game = game(
        player(
            &[DAUTHI, "Plains", "Plains", "Plains", "Plains"],
            &["Wrath of God"],
            &[],
        ),
        player(&["Doomed Traveler"], &[], &[]),
    );
    cast(&mut game, One, "Wrath of God", Target::None);
    game.resolve_stack().unwrap();
    let own = game.player(One).graveyard.iter().any(|c| c.name == DAUTHI);
    let opponent = game.player(Two);
    assert!(opponent.battlefield.is_empty());
    assert!(opponent.graveyard.is_empty());
    let marked = opponent.exile[0].void_counters;
    assert_eq!(opponent.exile[0].name, "Doomed Traveler");
    assert_eq!((own, marked), (true, 1));
    println!("TRACE voidwalker|simultaneous-destruction|{own}|{marked}");
}

#[test]
fn walker_does_not_replace_an_opposing_token_death() {
    let mut game = game(
        player(&[DAUTHI, "Mountain"], &["Shock"], &[]),
        player(&["Doomed Traveler", "Kiki-Jiki, Mirror Breaker"], &[], &[]),
    );
    game.activate_board_ability(Play {
        source: body(&game, Two, "Kiki-Jiki, Mirror Breaker"),
        ability: 0,
        targets: Targets::One(body(&game, Two, "Doomed Traveler")),
    })
    .unwrap();
    game.resolve_stack().unwrap();
    let token = game
        .player(Two)
        .battlefield
        .iter()
        .find(|body| body.card.is_token)
        .unwrap()
        .id;
    cast(
        &mut game,
        One,
        "Shock",
        Target::Creature {
            controller: Two,
            id: token,
        },
    );
    game.resolve_stack().unwrap();
    let opponent = game.player(Two);
    let spirits = opponent
        .battlefield
        .iter()
        .filter(|body| body.card.has_type("Spirit"))
        .count();
    assert_eq!((spirits, opponent.exile.len()), (1, 0));
    println!(
        "TRACE voidwalker|token-dies|{spirits}|{}",
        opponent.exile.len()
    );
}

#[test]
fn walker_graveyard_replacement_can_compete_with_rest_in_peace() {
    for void_first in [false, true] {
        let mut game = game(
            player(&[DAUTHI, "Rest in Peace"], &[], &[]),
            player(&["Grizzly Bears"], &[], &[]),
        );
        game.prefer_void_counter_replacement(Two, void_first);
        let bear = body(&game, Two, "Grizzly Bears").id;
        game.move_from_battlefield(Two, bear, Destination::Graveyard)
            .unwrap();
        let marked = game.player(Two).exile[0].void_counters;
        assert_eq!(marked, u16::from(void_first));
        println!("TRACE voidwalker|competing-{void_first}|{marked}");
    }
}

#[test]
fn walker_chooses_on_resolution_and_can_cast_the_card_without_mana() {
    let mut game = game(
        player(&[DAUTHI], &[], &[]),
        player(&[], &[], &["Shock", "Grizzly Bears"]),
    );
    game.mill(Two, 2);
    let bolt = exile(&game, Two, "Shock");
    let other = exile(&game, Two, "Grizzly Bears");
    let ability = walker(&game, One);
    game.activate_board_ability(ability).unwrap();
    assert!(game.player(One).battlefield.is_empty());
    assert_eq!(game.player(One).graveyard[0].name, DAUTHI);
    let choices = game.void_exile_choices().count();
    assert_eq!(choices, 2);
    assert!(!game.can_pay_ai_spell(One, free(bolt), Target::Player(Two), 0));
    assert!(
        game.resolve_void_exile_choice(ExiledCard {
            owner: Two,
            exile_id: 999
        })
        .is_err()
    );
    assert_eq!(game.void_exile_choices().count(), 2);
    game.resolve_void_exile_choice(bolt).unwrap();
    assert!(!game.can_pay_ai_spell(One, free(other), Target::None, 0));
    game.cast_with_priority(One, free(bolt), Target::Player(Two), 0)
        .unwrap();
    let (spell, _) = game.spell_on_stack(game.top_spell_id().unwrap()).unwrap();
    assert_eq!(spell.void_counters, 0);
    game.resolve_stack().unwrap();
    let opponent = game.player(Two);
    let marked = opponent.exile[0].void_counters;
    let life = opponent.life;
    assert_eq!((life, marked), (18, 1));
    assert_eq!(
        (
            opponent.graveyard[0].name,
            opponent.graveyard[0].void_counters
        ),
        ("Shock", 0)
    );
    println!("TRACE voidwalker|choose-and-cast|{choices}|{life}|{marked}");
}

#[test]
fn countering_the_activation_leaves_the_card_exiled_and_the_source_sacrificed() {
    let mut game = game(
        player(&[DAUTHI], &[], &[]),
        player(&["Island"], &["Stifle"], &["Shock"]),
    );
    game.mill(Two, 1);
    let ability = walker(&game, One);
    game.activate_board_ability(ability).unwrap();
    let id = game.abilities_on_stack().next_back().unwrap().id;
    cast(&mut game, Two, "Stifle", Target::Ability(id));
    game.resolve_stack().unwrap();
    let available = game.granted_exile_sources(One).count();
    let marked = game
        .player(Two)
        .exile
        .iter()
        .filter(|c| c.void_counters == 1)
        .count();
    assert_eq!((available, marked), (0, 1));
    assert_eq!(game.player(Two).graveyard[0].name, "Stifle");
    assert!(game.player(One).battlefield.is_empty());
    println!("TRACE voidwalker|ability-countered|{available}|{marked}");
}

#[test]
fn walker_permission_does_not_follow_the_card_back_into_exile() {
    let mut game = game(
        player(&[DAUTHI, DAUTHI], &[], &[]),
        player(&[], &[], &["Shock"]),
    );
    game.mill(Two, 1);
    let first = exile(&game, Two, "Shock");
    let ability = walker(&game, One);
    game.activate_board_ability(ability).unwrap();
    game.resolve_void_exile_choice(first).unwrap();
    game.cast_with_priority(One, free(first), Target::Player(Two), 0)
        .unwrap();
    game.resolve_stack().unwrap();
    let returned = exile(&game, Two, "Shock");
    assert_ne!(returned, first);
    let available = game.granted_exile_sources(One).count();
    assert_eq!(available, 0);
    let ability = walker(&game, One);
    game.activate_board_ability(ability).unwrap();
    assert!(game.resolve_void_exile_choice(first).is_err());
    game.resolve_void_exile_choice(returned).unwrap();
    assert!(game.can_pay_ai_spell(One, free(returned), Target::Player(Two), 0));
    println!(
        "TRACE voidwalker|new-exile-visit|{available}|{}",
        game.player(Two).exile[0].void_counters
    );
}

#[test]
fn walker_allows_one_ordinary_land_play_or_expires_at_cleanup() {
    for play in [true, false] {
        let mut game = game(
            player(&[DAUTHI], &["Mountain"], &["Mountain"]),
            player(&[], &[], &["Forest"]),
        );
        game.mill(Two, 1);
        let forest = exile(&game, Two, "Forest");
        let ability = walker(&game, One);
        game.activate_board_ability(ability).unwrap();
        game.resolve_void_exile_choice(forest).unwrap();
        if play {
            let (land, _) = game.granted_exile_lands(One).next().unwrap();
            game.play_land_from_exile(land).unwrap();
            assert!(!game.can_play_land());
            assert!(game.play_land_from_exile(land).is_err());
            let forest = body(&game, One, "Forest").id;
            game.move_from_battlefield(One, forest, Destination::Graveyard)
                .unwrap();
            assert_eq!(game.player(Two).graveyard[0].name, "Forest");
            let counters = game.player(Two).graveyard[0].void_counters;
            println!(
                "TRACE voidwalker|land-played|{}|{counters}",
                game.can_play_land()
            );
        } else {
            game.phase = Phase::End;
            game.advance().unwrap();
            assert_eq!(game.granted_exile_lands(One).count(), 0);
            assert_eq!(game.player(Two).exile[0].void_counters, 1);
            println!(
                "TRACE voidwalker|land-expired|{}|{}",
                game.granted_exile_lands(One).count(),
                game.player(Two).exile[0].void_counters
            );
        }
    }
}

#[test]
fn another_walkers_counters_are_eligible_but_a_players_own_cards_are_not() {
    let mut game = Game::before_table_play(
        vec![
            player(&[DAUTHI], &[], &["Shock"]),
            player(&[DAUTHI], &[], &[]),
            player(&[], &[], &["Grizzly Bears"]),
        ],
        One,
        &[None; 3],
    )
    .unwrap();
    game.phase = Phase::Main1;
    game.mill(One, 1);
    game.mill(Three, 1);
    let self_owned = exile(&game, One, "Shock");
    let bear = exile(&game, Three, "Grizzly Bears");
    let second = walker(&game, Two).source.id;
    game.move_from_battlefield(Two, second, Destination::Hand)
        .unwrap();
    let ability = walker(&game, One);
    game.activate_board_ability(ability).unwrap();
    assert!(game.resolve_void_exile_choice(self_owned).is_err());
    game.resolve_void_exile_choice(bear).unwrap();
    game.cast_with_priority(One, free(bear), Target::None, 0)
        .unwrap();
    game.resolve_stack().unwrap();
    assert_eq!(game.player(One).battlefield[0].card.name, "Grizzly Bears");
    assert_eq!(game.player(One).battlefield[0].card.owner, Some(Three));
}

#[test]
fn heuristic_compares_the_walker_with_what_it_can_play_from_exile() {
    let mut game = game(
        player(&[DAUTHI], &[], &[]),
        player(&[], &[], &["Air Elemental"]),
    );
    game.mill(Two, 1);
    let ability = walker(&game, One);
    assert_eq!(
        choose_priority_play(&mut game, One, AiPolicy::default()),
        Some(PriorityPlay::BoardAbility(ability)),
    );
    game.activate_board_ability(ability).unwrap();
    game.resolve_stack().unwrap();
    let source = free(exile(&game, Two, "Air Elemental"));
    game.phase = Phase::Main2;
    assert_eq!(
        choose_priority_play(&mut game, One, AiPolicy::default()),
        Some(PriorityPlay::Cast(source, Target::None)),
    );
}
