use forge_native::{
    catalog::Catalog,
    duel::parse_card,
    game::{
        Card, CastFrom, Destination, Game, Phase, Player, Seat,
        Seat::{One, Two},
        Target,
        depths::PermanentRef,
    },
};
use std::sync::OnceLock;

fn card(name: &str) -> Card<'static> {
    static DATA: OnceLock<Catalog> = OnceLock::new();
    parse_card(
        DATA.get_or_init(|| Catalog::installed().unwrap())
            .get(name)
            .unwrap(),
    )
    .unwrap()
}
fn permanent(game: &Game, seat: Seat, name: &str) -> PermanentRef {
    let b = game
        .player(seat)
        .battlefield
        .iter()
        .find(|b| b.card.name == name)
        .unwrap();
    PermanentRef {
        controller: seat,
        id: b.id,
    }
}
fn enter(name: &str, subjects: &[Card<'static>]) -> Game<'static> {
    let mut p = Player::default();
    for _ in 0..4 {
        p.put_in_play(card("Plains"));
    }
    for c in subjects {
        p.put_in_play(c.clone());
    }
    p.hand.push(card(name));
    p.library.push(card("Forest"));
    let mut q = Player::default();
    q.put_in_play(card("Grizzly Bears"));
    q.put_in_play(card("Island"));
    q.hand.push(card("Stifle"));
    let mut g = Game::new([p, q]);
    g.phase = Phase::Main1;
    g.cast_with_priority(One, CastFrom::Hand(0), Target::None, 0)
        .unwrap();
    g.resolve_top().unwrap();
    g
}

#[test]
fn angel_targets_only_its_controllers_non_angel_creatures_and_returns_a_new_visit() {
    let mut g = enter(
        "Restoration Angel",
        &[card("Universal Automaton"), card("Grizzly Bears")],
    );
    for name in ["Restoration Angel", "Universal Automaton", "Plains"] {
        assert!(g.choose_blink_target(permanent(&g, One, name)).is_err());
    }
    assert!(
        g.choose_blink_target(permanent(&g, Two, "Grizzly Bears"))
            .is_err()
    );
    let old = permanent(&g, One, "Grizzly Bears");
    g.choose_blink_target(old).unwrap();
    let mut decline = g.clone();
    decline.resolve_blink(false).unwrap();
    assert_eq!(permanent(&decline, One, "Grizzly Bears"), old);
    g.resolve_blink(true).unwrap();
    assert_ne!(permanent(&g, One, "Grizzly Bears"), old);
    assert!(g.player(One).exile.is_empty());
    assert_eq!(g.left_battlefield_this_turn().count(), 1);
}

#[test]
fn blinking_a_land_uses_entry_replacements_and_a_token_cannot_return() {
    let mut token = card("Grizzly Bears");
    token.is_token = true;
    let mut g = enter("Felidar Guardian", &[token, card("Azorius Guildgate")]);
    let gate = permanent(&g, One, "Azorius Guildgate");
    assert!(
        g.choose_blink_target(permanent(&g, One, "Felidar Guardian"))
            .is_err()
    );
    let mut vanish = g.clone();
    vanish
        .choose_blink_target(permanent(&vanish, One, "Grizzly Bears"))
        .unwrap();
    vanish.resolve_blink(true).unwrap();
    assert!(
        vanish
            .player(One)
            .battlefield
            .iter()
            .all(|b| !b.card.is_token)
    );
    assert!(vanish.player(One).exile.is_empty());
    g.choose_blink_target(gate).unwrap();
    g.resolve_blink(true).unwrap();
    let returned = g
        .player(One)
        .battlefield
        .iter()
        .find(|b| b.card.name == "Azorius Guildgate")
        .unwrap();
    assert_ne!(returned.id, gate.id);
    assert!(returned.tapped);
}

#[test]
fn lost_and_countered_blinks_leave_the_new_object_alone_and_source_can_leave() {
    let mut g = enter("Felidar Guardian", &[card("Grizzly Bears")]);
    let bear = permanent(&g, One, "Grizzly Bears");
    g.choose_blink_target(bear).unwrap();
    let mut countered = g.clone();
    let top = countered.abilities_on_stack().last().unwrap().id;
    countered
        .cast_with_priority(Two, CastFrom::Hand(0), Target::Ability(top), 0)
        .unwrap();
    countered.resolve_stack().unwrap();
    assert_eq!(permanent(&countered, One, "Grizzly Bears"), bear);
    let mut lost = g.clone();
    lost.move_from_battlefield(One, bear.id, Destination::Hand)
        .unwrap();
    lost.put_from_hand_onto_battlefield(One, 0).unwrap();
    let replacement = permanent(&lost, One, "Grizzly Bears");
    lost.resolve_blink(true).unwrap();
    assert_eq!(permanent(&lost, One, "Grizzly Bears"), replacement);
    g.move_from_battlefield(
        One,
        permanent(&g, One, "Felidar Guardian").id,
        Destination::Hand,
    )
    .unwrap();
    g.resolve_blink(true).unwrap();
    assert_ne!(permanent(&g, One, "Grizzly Bears"), bear);
}

#[test]
fn stolen_card_returns_to_its_blink_controller_then_goes_to_its_owners_hand() {
    let mut stolen = card("Grizzly Bears");
    stolen.owner = Some(Two);
    for source in ["Felidar Guardian", "Restoration Angel"] {
        let mut g = enter(source, std::slice::from_ref(&stolen));
        g.choose_blink_target(permanent(&g, One, "Grizzly Bears"))
            .unwrap();
        g.resolve_blink(true).unwrap();
        let returned = permanent(&g, One, "Grizzly Bears");
        assert_eq!(
            g.player(One)
                .battlefield
                .iter()
                .find(|b| b.id == returned.id)
                .unwrap()
                .card
                .owner,
            Some(Two)
        );
        g.move_from_battlefield(One, returned.id, Destination::Hand)
            .unwrap();
        assert!(g.player(Two).hand.iter().any(|c| c.name == "Grizzly Bears"));
        assert!(g.player(Two).exile.is_empty());
    }
}

#[test]
fn looping_a_draw_creature_puts_its_new_trigger_on_the_stack() {
    let mut g = enter("Restoration Angel", &[card("Wall of Omens")]);
    g.resolve_top().unwrap();
    assert_eq!(g.stack_size(), 1);
    assert!(g.player(One).hand.is_empty());
    g.resolve_top().unwrap();
    assert_eq!(g.player(One).hand[0].name, "Forest");
    let g = enter("Restoration Angel", &[card("Universal Automaton")]);
    assert_eq!(g.stack_size(), 0);
}

#[test]
fn the_heuristic_builds_hasty_token_armies_and_wins_before_the_end_step() {
    use forge_native::{
        ai_timeout::Sessions,
        duel::{AiPolicy, play_ai_phase},
        game::Outcome,
    };
    for pieces in [
        ["Saheeli Rai", "Felidar Guardian"],
        ["Kiki-Jiki, Mirror Breaker", "Restoration Angel"],
    ] {
        let mut p = Player::default();
        for n in pieces {
            p.put_in_play(card(n));
        }
        let mut q = Player::default();
        q.put_in_play(card("Grizzly Bears"));
        let mut g = Game::new([p, q]);
        g.phase = Phase::Main1;
        let sessions = Sessions::default();
        while g.outcome == Outcome::InProgress && g.phase != Phase::End && g.active == One {
            play_ai_phase(&mut g, &sessions, &[AiPolicy::default(); 2], 42).unwrap();
        }
        assert_eq!(
            g.outcome,
            Outcome::Win(One),
            "{pieces:?}, phase {:?}, opposing life {}, tokens {}",
            g.phase,
            g.player(Two).life,
            g.player(One)
                .battlefield
                .iter()
                .filter(|b| b.card.is_token)
                .count()
        );
    }
}

#[test]
fn the_copy_activation_limit_follows_kiki_jiki_across_battlefield_visits() {
    use forge_native::{
        ai_timeout::Sessions,
        duel::{AiPolicy, play_ai_phase},
        game::runaway::Activation,
    };
    let mut p = Player::default();
    for n in ["Kiki-Jiki, Mirror Breaker", "Restoration Angel"] {
        p.put_in_play(card(n));
    }
    let mut q = Player::default();
    q.life = 1000;
    let mut g = Game::new([p, q]);
    g.phase = Phase::Main1;
    let kiki = card("Kiki-Jiki, Mirror Breaker");
    let copy = Activation::from_script(kiki.name, kiki.script, "CopyPermanent").unwrap();
    let sessions = Sessions::default();
    while g.phase == Phase::Main1 {
        play_ai_phase(&mut g, &sessions, &[AiPolicy::default(); 2], 42).unwrap();
    }
    assert!(g.ai_activation_limit_reached(One, copy, 40));
    assert!(!g.ai_activation_limit_reached(One, copy, 41));
    assert_eq!(
        g.player(One)
            .battlefield
            .iter()
            .filter(|b| b.card.is_token)
            .count(),
        40
    );
    assert_eq!(
        g.left_battlefield_this_turn()
            .filter(|(_, b)| b.card.name == kiki.name)
            .count(),
        40
    );
}
