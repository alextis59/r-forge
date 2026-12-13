use forge_native::{
    ai_timeout::Sessions,
    catalog::Catalog,
    duel::{
        AiPolicy, PriorityPlay, choose_attackers, choose_priority_play, parse_card, play_ai_phase,
    },
    game::{
        Card, CastFrom, Destination, Game, Phase, Player, Seat, Target,
        board_ability::{Play, Targets},
        card_identity::PlayerZone,
        depths::PermanentRef,
        imprint::Cast,
    },
};
use std::sync::OnceLock;

use Seat::{One, Two};
const SCEPTER: &str = "Isochron Scepter";
const CHANT: &str = "Orim's Chant";

fn card(name: &str) -> Card<'static> {
    static CATALOG: OnceLock<Catalog> = OnceLock::new();
    parse_card(
        CATALOG
            .get_or_init(|| Catalog::installed().unwrap())
            .get(name)
            .unwrap(),
    )
    .unwrap_or_else(|error| panic!("{name}: {error}"))
}

fn fixture(imprint: &str, extra: &[&str]) -> Game<'static> {
    let mut actor = Player::default();
    for name in ["Forest", "Forest"]
        .into_iter()
        .chain(extra.iter().copied())
    {
        actor.put_in_play(card(name));
    }
    actor.hand = vec![card(SCEPTER), card(imprint)];
    let mut opponent = Player::default();
    for name in ["Juggernaut", "Mountain", "Island", "Island"] {
        opponent.put_in_play(card(name));
    }
    opponent.hand = vec![card("Shock"), card("Counterspell")];
    opponent.library = vec![card("Forest"); 4];
    let mut game = Game::new([actor, opponent]);
    game.phase = Phase::Main1;
    game.cast_main(0, Target::None).unwrap();
    game.resolve_top().unwrap();
    game
}

fn scepter(game: &Game, seat: Seat) -> Play {
    Play {
        source: PermanentRef {
            controller: seat,
            id: game
                .player(seat)
                .battlefield
                .iter()
                .find(|body| body.card.name == SCEPTER)
                .unwrap()
                .id,
        },
        ability: 0,
        targets: Targets::All,
    }
}

fn add_mana(game: &mut Game, white: bool) {
    for name in ["Forest", "Forest"] {
        game.add_card_to_zone(One, PlayerZone::Battlefield, card(name));
    }
    if white {
        game.add_card_to_zone(One, PlayerZone::Battlefield, card("Plains"));
    }
}

fn remove_one_island(game: &mut Game) {
    let island = game
        .player(Two)
        .battlefield
        .iter()
        .find(|body| body.card.name == "Island")
        .unwrap()
        .id;
    game.move_from_battlefield(Two, island, Destination::Graveyard)
        .unwrap();
}

#[test]
fn scepter_and_chant_trace() {
    for label in [
        "free",
        "kick",
        "decline",
        "leave-source",
        "counter",
        "no-imprint",
    ] {
        let mut game = fixture(CHANT, &[]);
        let original = game.player(One).hand[0].game_id.unwrap();
        game.resolve_imprint_from_hand((label != "no-imprint").then_some(0))
            .unwrap();
        add_mana(&mut game, label == "kick" || label == "counter");
        let play = scepter(&game, One);
        game.activate_board_ability(play).unwrap();
        if label == "leave-source" {
            game.move_from_battlefield(One, play.source.id, Destination::Graveyard)
                .unwrap();
        }
        let mut cast = Cast::new(original, Target::Player(Two));
        cast.kicks = u16::from(matches!(label, "kick" | "counter"));
        if matches!(label, "decline" | "no-imprint") {
            game.resolve_imprinted_copies(&[]).unwrap();
        } else {
            game.resolve_imprinted_copies(&[cast]).unwrap();
        }
        let spell = game.top_spell_id();
        let copies = game.stack_cards_of(One).count();
        let original_exiled = game
            .player(One)
            .exile
            .iter()
            .any(|c| c.game_id == Some(original));
        let tapped = game
            .player(One)
            .battlefield
            .iter()
            .filter(|b| b.card.is_land() && b.tapped)
            .count();
        println!("TRACE scepter|{label}|copy|{copies}|{original_exiled}|{tapped}");
        assert_eq!(
            copies,
            usize::from(!matches!(label, "decline" | "no-imprint"))
        );
        assert_eq!(original_exiled, label != "no-imprint");
        assert_eq!(tapped, 4 + usize::from(cast.kicks));
        if label == "counter" {
            game.cast_with_priority(Two, CastFrom::Hand(1), Target::Spell(spell.unwrap()), 0)
                .unwrap();
        }
        game.resolve_stack().unwrap();
        assert_eq!(
            game.player(One)
                .exile
                .iter()
                .any(|c| c.game_id == Some(original)),
            original_exiled
        );
        let can_cast = game
            .clone()
            .cast_with_priority(Two, CastFrom::Hand(0), Target::Player(One), 0)
            .is_ok();
        game.phase = Phase::End;
        // Use the active player's restrictions on the current turn, before cleanup.
        let mut turn = game.clone();
        turn.active = Two;
        turn.phase = Phase::Combat;
        let can_attack = !choose_attackers(&turn, Two).is_empty();
        println!("TRACE scepter|{label}|permissions|{can_cast}|{can_attack}");
        assert_eq!(
            can_cast,
            matches!(label, "decline" | "counter" | "no-imprint")
        );
        assert_eq!(can_attack, label != "kick");
    }
}

#[test]
fn imprint_and_cast_choices_validate_before_committing() {
    let mut game = fixture(CHANT, &[]);
    let original = game.player(One).hand[0].game_id.unwrap();
    game.add_card_to_zone(One, PlayerZone::Hand, card("Doom Blade"));
    game.add_card_to_zone(One, PlayerZone::Hand, card("Cancel"));
    game.add_card_to_zone(One, PlayerZone::Hand, card("Lava Spike"));
    for bad in [2, 3, 4] {
        assert!(game.resolve_imprint_from_hand(Some(bad)).is_err());
        assert!(game.player(One).exile.is_empty());
        assert_eq!(game.stack_size(), 1);
    }
    game.resolve_imprint_from_hand(Some(0)).unwrap();
    add_mana(&mut game, false);
    game.activate_board_ability(scepter(&game, One)).unwrap();
    let cast = Cast::new(original, Target::Player(Two));
    assert!(game.resolve_imprinted_copies(&[cast, cast]).is_err());
    assert!(
        game.resolve_imprinted_copies(&[Cast { kicks: 1, ..cast }])
            .is_err()
    );
    assert!(
        game.resolve_imprinted_copies(&[Cast {
            target: Target::None,
            ..cast
        }])
        .is_err()
    );
    assert_eq!(game.stack_size(), 1);
    assert_eq!(game.player(One).exile.len(), 1);
    game.resolve_imprinted_copies(&[cast]).unwrap();
    let spell = game.stack_cards_of(One).next().unwrap();
    assert_ne!(spell.game_id, Some(original));
    game.resolve_top().unwrap();
    assert_eq!(game.player(One).exile[0].game_id, Some(original));
    assert!(game.player(One).graveyard.is_empty());
}

#[test]
fn dramatic_reversal_can_be_copied_again_after_it_untaps_the_scepter() {
    let mut game = fixture("Dramatic Reversal", &[]);
    let original = game.player(One).hand[0].game_id.unwrap();
    game.resolve_imprint_from_hand(Some(0)).unwrap();
    let ring = game.add_card_to_zone(One, PlayerZone::Battlefield, card("Sol Ring"));
    let ring = game
        .player(One)
        .battlefield
        .iter()
        .find(|b| b.card.game_id == Some(ring))
        .unwrap()
        .id;
    for _ in 0..3 {
        game.activate_board_ability(scepter(&game, One)).unwrap();
        assert!(
            game.player(One)
                .battlefield
                .iter()
                .find(|b| b.id == ring)
                .unwrap()
                .tapped
        );
        game.resolve_imprinted_copies(&[Cast::new(original, Target::None)])
            .unwrap();
        game.resolve_stack().unwrap();
        assert!(
            !game
                .player(One)
                .battlefield
                .iter()
                .find(|b| b.id == ring)
                .unwrap()
                .tapped
        );
        assert!(
            game.player(One).battlefield[..2]
                .iter()
                .all(|body| body.tapped)
        );
        assert_eq!(game.player(One).exile[0].game_id, Some(original));
    }
}

#[test]
fn an_extra_entry_trigger_links_a_second_instant_to_the_same_scepter() {
    let mut game = fixture("Lightning Bolt", &["Panharmonicon"]);
    assert_eq!(game.stack_size(), 2);
    game.add_card_to_zone(One, PlayerZone::Hand, card("Shock"));
    let bolt = game.player(One).hand[0].game_id.unwrap();
    let shock = game.player(One).hand[1].game_id.unwrap();
    game.resolve_imprint_from_hand(Some(0)).unwrap();
    game.resolve_imprint_from_hand(Some(0)).unwrap();
    add_mana(&mut game, false);
    game.activate_board_ability(scepter(&game, One)).unwrap();
    game.resolve_imprinted_copies(&[
        Cast::new(shock, Target::Player(Two)),
        Cast::new(bolt, Target::Player(Two)),
    ])
    .unwrap();
    let copies: Vec<_> = game.stack_cards_of(One).map(|c| c.name).collect();
    assert_eq!(copies, ["Shock", "Lightning Bolt"]);
    game.resolve_stack().unwrap();
    assert_eq!(game.player(Two).life, 15);
    assert_eq!(game.player(One).exile.len(), 2);
}

#[test]
fn the_ai_reuses_the_imprint_in_upkeep_and_in_response_to_a_spell() {
    let mut chant = fixture(CHANT, &[]);
    chant.resolve_top().unwrap();
    add_mana(&mut chant, true);
    remove_one_island(&mut chant);
    chant.active = Two;
    chant.phase = Phase::Upkeep;
    let mut preview = chant.clone();
    let Some(play @ PriorityPlay::BoardAbility(_)) =
        choose_priority_play(&mut preview, One, AiPolicy::default())
    else {
        panic!("AI should activate the imprinted Chant in the opposing upkeep");
    };
    preview.play_priority_action(One, play).unwrap();
    preview.resolve_top().unwrap();
    assert_eq!(
        preview.stack_cards_of(One).next().map(|c| c.name),
        Some(CHANT)
    );
    play_ai_phase(
        &mut chant,
        &Sessions::default(),
        &[AiPolicy::default(); 2],
        42,
    )
    .unwrap();
    assert!(
        chant
            .player(One)
            .battlefield
            .iter()
            .any(|b| b.card.name == SCEPTER && b.tapped)
    );
    assert!(chant.cast_from(CastFrom::Hand(0), One).is_err());

    let mut counter = fixture("Counterspell", &[]);
    counter.resolve_top().unwrap();
    add_mana(&mut counter, false);
    remove_one_island(&mut counter);
    counter
        .cast_with_priority(Two, CastFrom::Hand(0), Target::Player(One), 0)
        .unwrap();
    counter.resolve_with_responses().unwrap();
    assert_eq!(counter.player(One).life, 20);
    assert_eq!(counter.player(One).exile[0].name, "Counterspell");
    assert!(
        counter
            .player(Two)
            .graveyard
            .iter()
            .any(|c| c.name == "Shock")
    );
}

#[test]
#[ignore = "benchmark driven by tools/reference.sh"]
fn scepter_benchmark() {
    for batch in 0..9 {
        let mut game = fixture("Dramatic Reversal", &[]);
        let original = game.player(One).hand[0].game_id.unwrap();
        game.resolve_imprint_from_hand(Some(0)).unwrap();
        game.add_card_to_zone(One, PlayerZone::Battlefield, card("Sol Ring"));
        let activation = scepter(&game, One);
        let choice = [Cast::new(original, Target::None)];
        let start = std::time::Instant::now();
        for _ in 0..100 {
            game.activate_board_ability(activation).unwrap();
            game.resolve_imprinted_copies(&choice).unwrap();
            assert_eq!(game.stack_size(), 1);
            game.resolve_top().unwrap();
        }
        let elapsed = start.elapsed().as_nanos();
        assert!(
            game.player(One)
                .battlefield
                .iter()
                .filter(|b| !b.card.is_land())
                .all(|b| !b.tapped)
        );
        assert_eq!(game.player(One).exile.len(), 1);
        assert_eq!(game.player(One).exile[0].game_id, Some(original));
        assert_eq!(game.stack_size(), 0);
        if batch >= 2 {
            println!("BENCH {elapsed}");
        }
    }
}
