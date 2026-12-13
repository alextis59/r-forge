use forge_native::{
    catalog::Catalog,
    duel::{AiPolicy, parse_card, read_deck_list_with},
    game::{
        Card, CastFrom, Destination, Game, GameLogEntry, GameLogVerbosity, Phase, Player,
        Seat::{One, Two},
        Target,
        depths::PermanentRef,
        loyalty::{Play, Targets},
        modal::ModeChoice,
        stickers::Placement,
    },
    printing::PrintDb,
    sticker::{Kind, Sheet},
};
use std::sync::{Arc, OnceLock};

fn catalog() -> &'static Catalog {
    static CATALOG: OnceLock<Catalog> = OnceLock::new();
    CATALOG.get_or_init(|| Catalog::installed().unwrap())
}

fn card(name: &str) -> Card<'static> {
    parse_card(catalog().get(name).unwrap()).unwrap_or_else(|error| panic!("{name}: {error}"))
}

fn player() -> Player<'static> {
    let mut player = Player::default();
    player.library.extend([card("Island"), card("Forest")]);
    player
}

fn attraction(name: &str, variant: &str) -> Card<'static> {
    let mut card = card(name);
    card.set_attraction_variant(variant).unwrap();
    card
}

#[test]
fn command_performance_opens_before_rolling_even_with_modes_announced_in_reverse() {
    let mut one = player();
    one.put_in_play(card("Island"));
    one.put_in_play(card("Island"));
    one.hand.push(card("Command Performance"));
    one.attraction_deck = vec![
        attraction("Concession Stand", "B"),
        attraction("Information Booth", "A"),
    ];
    let mut game = Game::new([one, player()]);
    game.phase = Phase::Main1;
    game.set_random_seed(0);
    let roll = ModeChoice::untargeted(1);
    assert!(
        game.cast_modal(One, CastFrom::Hand(0), &[roll.clone(), roll.clone()])
            .is_err()
    );
    game.cast_modal(One, CastFrom::Hand(0), &[roll, ModeChoice::untargeted(0)])
        .unwrap();
    game.resolve_top().unwrap();
    assert_eq!(game.player(One).attraction_deck.len(), 1);
    assert_eq!(game.stack_size(), 1);
    assert_eq!(
        game.player(One).battlefield[2].card.name,
        "Information Booth"
    );
    game.resolve_top().unwrap();
    assert_eq!(game.player(One).hand[0].name, "Forest");
    println!("TRACE attraction|command-open-roll|1|1|1");
}

#[test]
fn precombat_visits_use_lights_and_keep_the_trigger_after_the_source_leaves() {
    let mut one = player();
    one.put_in_play(attraction("Costume Shop", "A"));
    one.put_in_play(attraction("Concession Stand", "B"));
    one.put_in_play(card("Grizzly Bears"));
    let sheet = Sheet::parse(catalog().get("Ancestral Hot Dog Minotaur").unwrap()).unwrap();
    one.reveal_sticker_sheets(vec![Arc::new(sheet)], 0);
    let mut two = player();
    two.put_in_play(attraction("Information Booth", "A"));
    let mut game = Game::new([one, two]);
    game.phase = Phase::Draw;
    game.set_random_seed(0);
    game.advance().unwrap();
    assert_eq!(game.phase, Phase::Main1);
    assert_eq!(game.stack_size(), 1);
    assert!(matches!(
        game.game_log(GameLogVerbosity::Medium).next(),
        Some(GameLogEntry::DieRolled {
            player: One,
            result: 2,
            to_visit: true
        })
    ));
    println!("TRACE attraction|light-match|1");
    let one = game.player(One);
    let shop = &one.battlefield[0];
    let stand = &one.battlefield[1];
    let bear = PermanentRef {
        controller: One,
        id: one.battlefield[2].id,
    };
    let shop_id = shop.card.game_id;
    let stand_id = stand.id;
    game.move_from_battlefield(One, shop.id, Destination::Hand)
        .unwrap();
    assert!(game.player(One).graveyard.is_empty());
    assert!(game.player(One).hand.is_empty());
    assert_eq!(game.player(One).junkyard[0].game_id, shop_id);
    let sticker = game
        .available_stickers(One, 0)
        .into_iter()
        .find(|(_, s)| s.kind == Kind::Name)
        .unwrap()
        .0;
    game.resolve_sticker_entry(
        &[Some(Placement {
            id: sticker,
            target: bear,
            position: 0,
        })],
        None,
    )
    .unwrap();
    assert!(
        game.player(One)
            .battlefield
            .iter()
            .any(|b| b.id == bear.id && b.card.stickers().len() == 1)
    );
    game.move_from_battlefield(One, stand_id, Destination::Exile)
        .unwrap();
    assert_eq!(game.player(One).exile[0].name, "Concession Stand");
    println!("TRACE attraction|departure|1|0|0|1|1");
}

#[test]
fn entry_and_spell_opening_handle_fewer_cards_than_requested() {
    let mut one = player();
    one.hand = vec![
        card("Deadbeat Attendant"),
        card("Step Right Up"),
        card("Step Right Up"),
    ];
    one.attraction_deck = vec![card("Fortune Teller"), card("Costume Shop")];
    let mut game = Game::new([one, player()]);
    game.phase = Phase::Main1;
    game.cast_without_paying(One, 0, Target::None).unwrap();
    game.resolve_top().unwrap();
    assert_eq!(game.stack_size(), 1);
    assert_eq!(game.player(One).attraction_deck.len(), 2);
    game.resolve_top().unwrap();
    assert_eq!(game.player(One).battlefield[1].card.name, "Costume Shop");
    game.cast_without_paying(One, 0, Target::None).unwrap();
    game.resolve_top().unwrap();
    assert_eq!(game.player(One).battlefield[2].card.name, "Fortune Teller");
    assert!(game.player(One).attraction_deck.is_empty());
    game.cast_without_paying(One, 0, Target::None).unwrap();
    game.resolve_top().unwrap();
    assert_eq!(game.player(One).battlefield.len(), 3);
    assert_eq!(game.stack_size(), 0);
    println!("TRACE attraction|opening|1|2|2");
}

#[test]
fn an_ordinary_die_roll_does_not_visit_an_attraction() {
    let mut one = player();
    one.put_in_play(card("Information Booth"));
    one.put_in_play(card("Comet, Stellar Pup"));
    let mut game = Game::new([one, player()]);
    game.phase = Phase::Main1;
    game.set_random_seed(0);
    let source = game.player(One).battlefield[1].id;
    game.activate_loyalty(
        One,
        Play {
            source,
            ability: 0,
            targets: Targets::None,
            x: 0,
        },
    )
    .unwrap();
    game.resolve_top().unwrap();
    assert_eq!(game.stack_size(), 0);
    assert!(game.player(One).hand.is_empty());
    assert!(matches!(
        game.game_log(GameLogVerbosity::Medium).next(),
        Some(GameLogEntry::DieRolled {
            player: One,
            result: 2,
            to_visit: false
        })
    ));
    println!("TRACE attraction|ordinary-roll|0|0");
}

#[test]
fn visits_announce_targets_then_recheck_them_on_resolution() {
    let mut one = player();
    one.put_in_play(card("Foam Weapons Kiosk"));
    one.put_in_play(card("Spinny Ride"));
    one.put_in_play(card("Grizzly Bears"));
    let mut two = player();
    two.put_in_play(card("Grizzly Bears"));
    let mut game = Game::new([one, two]);
    game.phase = Phase::Draw;
    game.set_random_seed(1);
    game.advance().unwrap();
    assert_eq!(game.stack_size(), 2);
    let visit_target = game.phase_trigger_targets().unwrap()[0];
    let mut removed = game.clone();
    removed
        .move_from_battlefield(visit_target.controller, visit_target.id, Destination::Exile)
        .unwrap();
    removed.resolve_stack().unwrap();
    assert_eq!(removed.stack_size(), 0);
    game.resolve_stack().unwrap();
    assert!(game.player(Two).battlefield[0].tapped);
    let bear = &game.player(One).battlefield[2];
    assert_eq!(bear.plus_one_counters, 1);
    assert!(bear.keywords().vigilance);
}

#[test]
fn a_constructed_deck_preserves_variant_printings_in_its_shuffled_attraction_deck() {
    let prints = PrintDb::installed(catalog()).unwrap();
    let printing = prints.request("Costume Shop|UNF|[206f]").unwrap();
    let mut printed = card("Costume Shop");
    printed
        .set_attraction_variant(&printing.print.variant)
        .unwrap();
    assert_eq!(printed.attraction_lights().collect::<Vec<_>>(), [4, 5, 6]);
    let list = "[Main]\n12 Island\n[Attractions]\n1 Costume Shop|UNF|[206f]\n1 Concession Stand\n1 Clown Extruder\n1 Information Booth\n1 Fortune Teller\n1 Kiddie Coaster\n1 Roller Coaster\n1 Merry-Go-Round\n1 Foam Weapons Kiosk\n1 Spinny Ride\n";
    let resolve = |request: &str| {
        if request.starts_with("Costume Shop|") {
            Ok(printed.clone())
        } else {
            Ok(card(request))
        }
    };
    let one = read_deck_list_with(list, resolve).unwrap();
    let two = read_deck_list_with("[Main]\n12 Island\n", resolve).unwrap();
    assert!(
        read_deck_list_with(
            &list.replace("1 Foam Weapons Kiosk", "1 Costume Shop"),
            resolve
        )
        .is_err()
    );
    assert!(read_deck_list_with(&list.replace("1 Foam Weapons Kiosk\n", ""), resolve).is_err());
    let game =
        forge_native::duel::prepare_deck_match([one, two], 42, [AiPolicy::default(); 2]).unwrap();
    let player = game.player(One);
    assert_eq!(player.attraction_deck.len(), 10);
    assert!(player.attraction_deck.iter().all(|c| c.game_id.is_some()));
    assert!(
        player
            .attraction_deck
            .iter()
            .all(|c| game.all_card_ids().contains(&c.game_id.unwrap()))
    );
    let shop = player
        .attraction_deck
        .iter()
        .find(|c| c.name == "Costume Shop")
        .unwrap();
    assert_eq!(shop.attraction_lights().collect::<Vec<_>>(), [4, 5, 6]);
}
