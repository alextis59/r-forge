use forge_native::{
    catalog::Catalog,
    duel::parse_card,
    game::{
        Card, CastFrom, Destination, Game, InPlay, Phase, Player, Seat,
        Seat::{One, Two},
        SpellMana, Target,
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

fn player(board: &[&str]) -> Player<'static> {
    let mut player = Player::default();
    player.library = vec![card("Mountain"), card("Forest")];
    for name in ["Island"; 6]
        .into_iter()
        .chain(["Plains"; 5])
        .chain(board.iter().copied())
    {
        player.put_in_play(card(name));
    }
    player
}

fn fixture(spell: &str, own: &[&str], other: &[&str]) -> Game<'static> {
    let mut own = player(own);
    own.hand.push(card(spell));
    let mut game = Game::new([own, player(other)]);
    game.phase = Phase::Main1;
    game
}

fn find<'g>(game: &'g Game<'static>, seat: Seat, name: &str) -> Option<&'g InPlay<'static>> {
    game.player(seat)
        .battlefield
        .iter()
        .find(|b| b.card.name == name)
}

fn aim(game: &Game<'static>, seat: Seat, name: &str) -> Target {
    Target::Creature {
        controller: seat,
        id: find(game, seat, name).unwrap().id,
    }
}

fn cast(game: &mut Game<'static>, targets: &[Target]) {
    game.cast_target_clauses(One, CastFrom::Hand(0), &[targets])
        .unwrap();
}

fn trace(game: &Game<'static>, scenario: &str, step: &str) {
    let board = |seat| {
        let p = game.player(seat);
        let mut cards = p
            .battlefield
            .iter()
            .filter(|b| !matches!(b.card.name, "Plains" | "Island"))
            .map(|b| {
                format!(
                    "{}:{}:{}:{}",
                    b.card.name,
                    b.tapped,
                    b.plus_one_counters,
                    b.keywords().first_strike
                )
            })
            .collect::<Vec<_>>();
        cards.sort_unstable();
        format!("{}:{}:{}", p.life, p.hand.len(), cards.join(","))
    };
    println!(
        "TRACE spell-blink|{scenario}|{step}|{}|{}|{}",
        game.stack_size(),
        board(One),
        board(Two)
    );
}

#[test]
fn cloudshift_and_flicker_of_fate_return_stolen_permanents_to_different_players() {
    for spell in ["Cloudshift", "Flicker of Fate"] {
        let mut own = player(&[]);
        own.hand.push(card(spell));
        let mut bear = card("Grizzly Bears");
        bear.owner = Some(Two);
        own.put_in_play(bear);
        let subject = own.battlefield.last_mut().unwrap();
        subject.tapped = true;
        subject.plus_one_counters = 2;
        let mut game = Game::new([own, player(&[])]);
        game.phase = Phase::Main1;
        let old = find(&game, One, "Grizzly Bears").unwrap().card.game_id;
        let target = aim(&game, One, "Grizzly Bears");
        cast(&mut game, &[target]);
        trace(&game, spell, "announced");
        game.resolve_stack().unwrap();
        let receiver = if spell == "Cloudshift" { One } else { Two };
        let returned = find(&game, receiver, "Grizzly Bears").unwrap();
        assert_eq!(returned.card.game_id, old);
        assert_eq!(returned.card.owner, Some(Two));
        assert_ne!(aim(&game, receiver, "Grizzly Bears"), target);
        assert!(!returned.tapped);
        assert_eq!(returned.plus_one_counters, 0);
        trace(&game, spell, "resolved");
    }
}

#[test]
fn ghostly_flicker_returns_a_group_and_rechecks_individual_targets() {
    for scenario in ["all", "partial", "none", "new-visit"] {
        let mut game = fixture("Ghostly Flicker", &["Soul Warden", "Elvish Visionary"], &[]);
        let warden = aim(&game, One, "Soul Warden");
        let visionary = aim(&game, One, "Elvish Visionary");
        assert!(
            game.cast_target_clauses(One, CastFrom::Hand(0), &[&[warden]])
                .is_err()
        );
        assert!(
            game.cast_target_clauses(One, CastFrom::Hand(0), &[&[warden, warden]])
                .is_err()
        );
        cast(&mut game, &[warden, visionary]);
        trace(&game, scenario, "announced");
        for (index, t) in [warden, visionary].into_iter().enumerate() {
            if scenario == "none" || index == 1 && matches!(scenario, "partial" | "new-visit") {
                let Target::Creature { id, .. } = t else {
                    unreachable!()
                };
                game.move_from_battlefield(One, id, Destination::Hand)
                    .unwrap();
            }
        }
        let mut replacement = None;
        if scenario == "new-visit" {
            game.put_from_hand_onto_battlefield(One, 0).unwrap();
            while game.stack_size() > 1 {
                game.resolve_top().unwrap();
            }
            replacement = Some(aim(&game, One, "Elvish Visionary"));
        }
        game.resolve_top().unwrap();
        trace(&game, scenario, "returned");
        game.resolve_stack().unwrap();
        trace(&game, scenario, "done");
        if let Some(replacement) = replacement {
            assert_eq!(replacement, aim(&game, One, "Elvish Visionary"));
        }
        if scenario == "all" {
            assert_ne!(aim(&game, One, "Soul Warden"), warden);
            assert_ne!(aim(&game, One, "Elvish Visionary"), visionary);
            assert_eq!(game.player(One).life, 21);
            assert_eq!(game.player(One).hand.len(), 1);
        }
    }
}

#[test]
fn optional_and_invalidated_target_groups_have_different_draw_outcomes() {
    for scenario in ["zero-draw", "invalid-draw", "valid-draw"] {
        let mut game = fixture("Scrollshift", &["Grizzly Bears"], &[]);
        let target = aim(&game, One, "Grizzly Bears");
        cast(
            &mut game,
            if scenario == "zero-draw" {
                &[]
            } else {
                std::slice::from_ref(&target)
            },
        );
        if scenario == "invalid-draw" {
            let Target::Creature { id, .. } = target else {
                unreachable!()
            };
            game.move_from_battlefield(One, id, Destination::Graveyard)
                .unwrap();
        }
        game.resolve_stack().unwrap();
        assert_eq!(
            game.player(One).hand.len(),
            usize::from(scenario != "invalid-draw")
        );
        trace(&game, scenario, "done");
    }
    for (name, draws) in [("Storm Crow", 1), ("Grizzly Bears", 0)] {
        let mut game = fixture("Splash Portal", &[name], &[]);
        let target = aim(&game, One, name);
        cast(&mut game, &[target]);
        game.resolve_stack().unwrap();
        assert_eq!(game.player(One).hand.len(), draws);
        trace(&game, &format!("portal-{name}"), "done");
    }
}

#[test]
fn return_replacements_and_follow_ups_belong_to_the_returned_permanent() {
    for (spell, name, receiver, counters, tapped, first_strike) in [
        ("Planar Incision", "Grizzly Bears", One, 2, false, false),
        ("Planar Incision", "Ornithopter", One, 2, false, false),
        ("Planar Incision", "Darksteel Ingot", One, 1, false, false),
        ("Essence Flux", "Lantern Kami", One, 2, false, false),
        ("Essence Flux", "Grizzly Bears", One, 0, false, false),
        ("Hallowed Respite", "Grizzly Bears", One, 2, false, false),
        ("Hallowed Respite", "Grizzly Bears", Two, 0, true, false),
        ("Justiciar's Portal", "Grizzly Bears", One, 0, false, true),
    ] {
        let mut game = if receiver == One {
            fixture(spell, &["Conclave Mentor", name], &[])
        } else {
            fixture(spell, &["Conclave Mentor"], &[name])
        };
        let target = aim(&game, receiver, name);
        cast(&mut game, &[target]);
        game.resolve_stack().unwrap();
        let returned = find(&game, receiver, name).unwrap();
        assert_eq!(returned.plus_one_counters, counters, "{spell} on {name}");
        assert_eq!(returned.tapped, tapped);
        assert_eq!(returned.keywords().first_strike, first_strike);
        trace(&game, &format!("{spell}-{name}-{receiver:?}"), "done");
    }
}

#[test]
fn copies_keep_the_number_of_targets_and_new_targets_are_independent() {
    let mut own = player(&["Grizzly Bears", "Silvercoat Lion"]);
    own.hand = [card("Cloudshift"), card("Twincast")].to_vec();
    let mut game = Game::new([own, player(&[])]);
    game.phase = Phase::Main1;
    let bear = aim(&game, One, "Grizzly Bears");
    let lion = aim(&game, One, "Silvercoat Lion");
    cast(&mut game, &[bear]);
    let spell = game.top_spell_id().unwrap();
    game.cast_with_priority(One, CastFrom::Hand(0), Target::Spell(spell), 0)
        .unwrap();
    game.resolve_copy_spell_targets(&[lion]).unwrap();
    game.resolve_stack().unwrap();
    assert_ne!(aim(&game, One, "Grizzly Bears"), bear);
    assert_ne!(aim(&game, One, "Silvercoat Lion"), lion);
}

#[test]
fn tokens_and_ineligible_permanents_are_handled_independently() {
    let mut own = player(&["Azorius Guildgate"]);
    own.hand.push(card("Ghostly Flicker"));
    let mut token = card("Grizzly Bears");
    token.is_token = true;
    own.put_in_play(token);
    let mut game = Game::new([own, player(&[])]);
    game.phase = Phase::Main1;
    let land = aim(&game, One, "Azorius Guildgate");
    let token = aim(&game, One, "Grizzly Bears");
    cast(&mut game, &[land, token]);
    game.resolve_stack().unwrap();
    assert!(find(&game, One, "Grizzly Bears").is_none());
    assert!(game.player(One).exile.is_empty());
    assert!(find(&game, One, "Azorius Guildgate").unwrap().tapped);
    assert_ne!(aim(&game, One, "Azorius Guildgate"), land);
}

#[test]
fn target_selection_values_a_new_entry_trigger() {
    let game = fixture("Cloudshift", &["Wall of Omens", "Grizzly Bears"], &[]);
    let choices = game.choose_hand_modes(One, 0).unwrap();
    assert_eq!(
        choices[0].targets,
        vec![(aim(&game, One, "Wall of Omens"), 1)]
    );
}

#[test]
fn flashback_and_adventure_use_the_same_target_and_return_rules() {
    let mut own = player(&["Grizzly Bears"]);
    own.graveyard.push(card("Momentary Blink"));
    own.hand.push(card("Pegasus Guardian"));
    let mut game = Game::new([own, player(&[])]);
    game.phase = Phase::Main1;
    let before = aim(&game, One, "Grizzly Bears");
    game.cast_target_clauses(One, CastFrom::ManaFlashback(0), &[&[before]])
        .unwrap();
    game.resolve_stack().unwrap();
    let after_flashback = aim(&game, One, "Grizzly Bears");
    assert_ne!(before, after_flashback);
    assert_eq!(game.player(One).exile[0].name, "Momentary Blink");
    game.cast_adventure(One, CastFrom::Hand(0), Target::None, 0, SpellMana::Printed)
        .unwrap();
    game.resolve_stack().unwrap();
    assert_ne!(after_flashback, aim(&game, One, "Grizzly Bears"));
    let guardian = &game.player(One).exile[1];
    assert_eq!(guardian.name, "Pegasus Guardian");
    assert_eq!(
        game.adventure_caster(One, guardian.exile_id.unwrap()),
        Some(One)
    );
}
