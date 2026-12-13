use forge_native::{
    catalog::Catalog,
    duel::parse_card,
    game::{
        Card, CastFrom, Destination, Game, Phase, Player, Seat,
        Seat::{One, Two},
        Target,
        card_identity::PlayerZone,
        modal::ModeChoice,
        rebound::Choice,
    },
};
use std::sync::OnceLock;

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

fn player(board: &[&str], hand: &[&str]) -> Player<'static> {
    let mut p = Player::default();
    for name in ["Island"; 3]
        .into_iter()
        .chain(["Plains", "Mountain"])
        .chain(board.iter().copied())
    {
        p.put_in_play(card(name));
    }
    p.hand = hand.iter().map(|name| card(name)).collect();
    p.library = (0..5).map(|_| card("Forest")).collect();
    p
}

fn fixture(spell: &str, responses: &[&str]) -> Game<'static> {
    let mut game = Game::new([
        player(&["Grizzly Bears", "Wall of Omens"], &[spell]),
        player(&[], responses),
    ]);
    game.phase = Phase::Main1;
    game
}

fn aim(game: &Game, name: &str) -> Target {
    Target::Creature {
        controller: One,
        id: game
            .player(One)
            .battlefield
            .iter()
            .find(|body| body.card.name == name)
            .unwrap()
            .id,
    }
}

fn cast_blink(game: &mut Game<'static>) {
    let target = aim(game, "Grizzly Bears");
    game.cast_target_clauses(One, CastFrom::Hand(0), &[&[target]])
        .unwrap();
}

fn next_upkeep(game: &mut Game, seat: Seat) {
    game.phase = Phase::End;
    game.advance().unwrap();
    assert_eq!(game.phase, Phase::Upkeep);
    assert_eq!(game.active, seat);
}

fn trace(game: &Game, scenario: &str, step: &str) {
    let p = game.player(One);
    let list = |cards: &[Card]| {
        let mut names: Vec<_> = cards.iter().map(|c| c.name).collect();
        names.sort_unstable();
        names.join(",")
    };
    println!(
        "TRACE rebound|{scenario}|{step}|{}|{}|{}|{}|{}|{}|{}|{}",
        game.stack_size(),
        game.player(Two).life,
        list(&p.exile),
        list(&p.graveyard),
        usize::from(p.battlefield.iter().any(|b| b.card.name == "Grizzly Bears")),
        p.hand.iter().filter(|c| c.name == "Forest").count(),
        p.battlefield
            .iter()
            .any(|b| b.card.name == "Grizzly Bears" && b.tapped),
        p.battlefield
            .iter()
            .any(|b| b.card.name == "Wall of Omens" && b.tapped),
    );
}

#[test]
fn the_next_upkeep_cast_uses_new_targets_and_pays_no_mana() {
    let mut game = fixture("Ephemerate", &[]);
    let physical = game.player(One).hand[0].game_id;
    let original = aim(&game, "Grizzly Bears");
    let wall = aim(&game, "Wall of Omens");
    cast_blink(&mut game);
    game.resolve_top().unwrap();
    assert_ne!(aim(&game, "Grizzly Bears"), original);
    assert_eq!(game.player(One).exile[0].game_id, physical);
    trace(&game, "retarget", "first-resolution");
    next_upkeep(&mut game, Two);
    trace(&game, "retarget", "other-upkeep");
    next_upkeep(&mut game, One);
    trace(&game, "retarget", "next-upkeep");
    assert_eq!(
        game.rebound_card().map(|(seat, card)| (seat, card.game_id)),
        Some((One, physical))
    );
    assert!(
        game.resolve_rebound(Choice::CastModes(&[ModeChoice::targeted(
            0,
            Target::Player(Two)
        )]))
        .is_err()
    );
    assert_eq!(game.stack_size(), 1);
    let tapped = game
        .player(One)
        .battlefield
        .iter()
        .filter(|b| b.tapped)
        .count();
    game.resolve_rebound(Choice::CastModes(&[ModeChoice::targeted(0, wall)]))
        .unwrap();
    trace(&game, "retarget", "cast-from-exile");
    let (spell, _) = game.spell_on_stack(game.top_spell_id().unwrap()).unwrap();
    assert_eq!(spell.game_id, physical);
    assert_eq!(
        game.player(One)
            .battlefield
            .iter()
            .filter(|b| b.tapped)
            .count(),
        tapped
    );
    game.resolve_stack().unwrap();
    assert_ne!(aim(&game, "Wall of Omens"), wall);
    assert_eq!(game.player(One).graveyard[0].game_id, physical);
    trace(&game, "retarget", "second-resolution");
    next_upkeep(&mut game, Two);
    next_upkeep(&mut game, One);
    trace(&game, "retarget", "following-upkeep");
}

#[test]
fn a_declined_or_countered_trigger_gives_no_second_permission() {
    for scenario in ["declined", "stifled", "restricted"] {
        let responses: &[_] = if scenario == "stifled" {
            &["Stifle"]
        } else {
            &[]
        };
        let mut game = fixture("Ephemerate", responses);
        cast_blink(&mut game);
        game.resolve_stack().unwrap();
        next_upkeep(&mut game, Two);
        if scenario == "restricted" {
            game.add_card_to_zone(Two, PlayerZone::Battlefield, card("Drannith Magistrate"));
        }
        next_upkeep(&mut game, One);
        let id = game.abilities_on_stack().last().unwrap().id;
        match scenario {
            "declined" => game.resolve_rebound(Choice::Decline).unwrap(),
            "stifled" => {
                game.cast_with_priority(Two, CastFrom::Hand(0), Target::Ability(id), 0)
                    .unwrap();
                game.resolve_top().unwrap();
            }
            _ => game.resolve_stack().unwrap(),
        }
        assert_eq!(game.player(One).exile[0].name, "Ephemerate");
        trace(&game, scenario, "first-upkeep");
        next_upkeep(&mut game, Two);
        next_upkeep(&mut game, One);
        trace(&game, scenario, "following-upkeep");
    }
}

#[test]
fn a_spell_that_failed_to_resolve_does_not_rebound() {
    for scenario in ["countered", "illegal-target"] {
        let mut game = fixture("Ephemerate", &["Counterspell"]);
        cast_blink(&mut game);
        if scenario == "countered" {
            let spell = game.top_spell_id().unwrap();
            game.cast_with_priority(Two, CastFrom::Hand(0), Target::Spell(spell), 0)
                .unwrap();
        } else {
            let Target::Creature { id, .. } = aim(&game, "Grizzly Bears") else {
                unreachable!()
            };
            game.move_from_battlefield(One, id, Destination::Graveyard)
                .unwrap();
        }
        game.resolve_stack().unwrap();
        trace(&game, scenario, "initial-spell");
        next_upkeep(&mut game, Two);
        next_upkeep(&mut game, One);
        assert!(game.rebound_card().is_none());
        trace(&game, scenario, "next-upkeep");
    }
}

#[test]
fn a_nonmodal_rebound_spell_can_resolve_during_upkeep() {
    let mut game = fixture("Staggershock", &[]);
    game.cast_with_priority(One, CastFrom::Hand(0), Target::Player(Two), 0)
        .unwrap();
    game.resolve_top().unwrap();
    trace(&game, "staggershock", "first-resolution");
    next_upkeep(&mut game, Two);
    next_upkeep(&mut game, One);
    game.resolve_rebound(Choice::Cast(Target::Player(Two)))
        .unwrap();
    game.resolve_stack().unwrap();
    assert_eq!(game.player(Two).life, 16);
    trace(&game, "staggershock", "second-resolution");
}

#[test]
fn automatic_resolution_can_choose_blinks_targets_from_exile() {
    let mut game = fixture("Ephemerate", &[]);
    let wall = aim(&game, "Wall of Omens");
    cast_blink(&mut game);
    game.resolve_stack().unwrap();
    next_upkeep(&mut game, Two);
    next_upkeep(&mut game, One);
    game.resolve_stack().unwrap();
    assert_ne!(aim(&game, "Wall of Omens"), wall);
    assert_eq!(game.player(One).hand[0].name, "Forest");
    assert_eq!(game.player(One).graveyard[0].name, "Ephemerate");
}

#[test]
fn temporary_pumps_expire_before_the_next_cast() {
    for (name, expected_power, unblockable) in [
        ("Distortion Strike", 3, true),
        ("Taigam's Strike", 4, true),
        ("Virulent Swipe", 4, false),
    ] {
        let mut game = fixture(name, &[]);
        if name == "Virulent Swipe" {
            game.add_card_to_zone(One, PlayerZone::Battlefield, card("Swamp"));
        }
        let target = aim(&game, "Grizzly Bears");
        game.cast_with_priority(One, CastFrom::Hand(0), target, 0)
            .unwrap();
        game.resolve_stack().unwrap();
        let read = |g: &Game, name: &str| {
            let body = g
                .player(One)
                .battlefield
                .iter()
                .find(|b| b.card.name == name)
                .unwrap();
            (
                body.power_toughness().unwrap().0,
                body.keywords().unblockable,
                body.has_deathtouch(),
            )
        };
        assert_eq!(
            read(&game, "Grizzly Bears"),
            (expected_power, unblockable, !unblockable)
        );
        next_upkeep(&mut game, Two);
        assert_eq!(read(&game, "Grizzly Bears"), (2, false, false));
        next_upkeep(&mut game, One);
        let other_target = aim(&game, "Wall of Omens");
        game.resolve_rebound(Choice::Cast(other_target)).unwrap();
        game.resolve_stack().unwrap();
        assert_eq!(
            read(&game, "Wall of Omens"),
            (expected_power - 2, unblockable, !unblockable)
        );
    }
}

#[test]
fn ojutais_breath_affects_the_targets_next_untap_only() {
    let mut game = fixture("Ojutai's Breath", &[]);
    let bear = aim(&game, "Grizzly Bears");
    game.cast_with_priority(One, CastFrom::Hand(0), bear, 0)
        .unwrap();
    game.resolve_stack().unwrap();
    let tapped = |g: &Game, name: &str| {
        g.player(One)
            .battlefield
            .iter()
            .find(|b| b.card.name == name)
            .unwrap()
            .tapped
    };
    assert!(tapped(&game, "Grizzly Bears"));
    next_upkeep(&mut game, Two);
    next_upkeep(&mut game, One);
    assert!(tapped(&game, "Grizzly Bears"));
    trace(&game, "breath", "first-frozen");
    let wall = aim(&game, "Wall of Omens");
    game.resolve_rebound(Choice::Cast(wall)).unwrap();
    game.resolve_stack().unwrap();
    next_upkeep(&mut game, Two);
    next_upkeep(&mut game, One);
    assert!(!tapped(&game, "Grizzly Bears"));
    assert!(tapped(&game, "Wall of Omens"));
    trace(&game, "breath", "second-frozen");
    next_upkeep(&mut game, Two);
    next_upkeep(&mut game, One);
    assert!(!tapped(&game, "Wall of Omens"));
    trace(&game, "breath", "thawed");
}

#[test]
fn copy_and_original_have_separate_resolution_and_only_one_rebound() {
    let mut game = fixture("Ephemerate", &[]);
    game.add_card_to_zone(One, PlayerZone::Hand, card("Twincast"));
    cast_blink(&mut game);
    let id = game.top_spell_id().unwrap();
    game.cast_with_priority(One, CastFrom::Hand(0), Target::Spell(id), 0)
        .unwrap();
    let target = aim(&game, "Wall of Omens");
    game.resolve_copy_spell_targets(&[target]).unwrap();
    game.resolve_stack().unwrap();
    assert_eq!(game.player(One).exile.len(), 1);
    assert_ne!(aim(&game, "Wall of Omens"), target);
    let mut history = game.checkpoint_history();
    let mark = history.capture(&game).unwrap();
    next_upkeep(&mut game, Two);
    next_upkeep(&mut game, One);
    assert_eq!(game.stack_size(), 1);
    game.resolve_rebound(Choice::Decline).unwrap();
    assert!(history.restore(&mut game, &mark));
    next_upkeep(&mut game, Two);
    next_upkeep(&mut game, One);
    assert_eq!(game.stack_size(), 1);
}
