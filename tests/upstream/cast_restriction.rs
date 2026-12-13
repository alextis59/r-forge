use super::{installed_card, player};
use forge_native::{
    ai_timeout::Sessions,
    duel::{AiPolicy, PriorityPlay, choose_priority_play, play_ai_phase},
    game::{
        CastFrom, Game, Outcome, Phase,
        Seat::{One, Two},
        Target,
    },
    mana::Color,
};

fn bolt_game(restriction: Option<&str>) -> Game<'static> {
    let mut ai = player();
    ai.put_in_play(installed_card("Mountain"));
    ai.hand.push(installed_card("Lightning Bolt"));
    ai.library = vec![installed_card("Mountain"); 10];
    let mut opponent = player();
    opponent.life = 3;
    opponent.library = vec![installed_card("Plains"); 10];
    if let Some(spell) = restriction {
        opponent.hand.push(installed_card(spell));
        if spell == "Orim's Chant" {
            opponent.put_in_play(installed_card("Plains"));
        }
    }
    let mut g = Game::with_starting_player([opponent, ai], Two);
    g.phase = Phase::Main1;
    match restriction {
        Some("Iona, Shield of Emeria") => {
            g.cast_without_paying(One, 0, Target::None).unwrap();
            g.resolve_choosing_color(Color::Red).unwrap();
        }
        Some("Meddling Mage") => {
            g.cast_without_paying(One, 0, Target::None).unwrap();
            g.resolve_top_naming(Some(&installed_card("Lightning Bolt")))
                .unwrap();
        }
        Some("Orim's Chant") => {
            g.cast_with_priority(One, CastFrom::Hand(0), Two.into(), 0)
                .unwrap();
            assert_eq!(g.stack_size(), 1);
            g.resolve_stack().unwrap();
        }
        None => {}
        _ => unreachable!(),
    }
    g
}

fn run_turn(g: &mut Game, restricted: bool) {
    let policy = AiPolicy {
        spell_search: Some(Default::default()),
        ..Default::default()
    };
    let sessions = Sessions::default();
    assert_eq!(
        policy.spell_mode(),
        forge_native::deck_ai::AiMode::FlatMonteCarlo
    );
    let original = g.player(Two).hand[0].game_id;
    if restricted {
        let action = choose_priority_play(g, Two, policy);
        assert!(!matches!(
            action,
            Some(PriorityPlay::Cast(CastFrom::Hand(0), _))
        ));
    }
    while g.active == Two && g.outcome == Outcome::InProgress {
        play_ai_phase(g, &sessions, &[policy; 2], 42).unwrap();
    }
    assert_eq!(g.stack_size(), 0);
    assert_eq!(
        g.player(Two).hand.iter().any(|c| c.game_id == original),
        restricted
    );
    assert_eq!(
        g.player(Two)
            .graveyard
            .iter()
            .filter(|c| c.name == "Lightning Bolt")
            .count(),
        usize::from(!restricted)
    );
    if !restricted {
        assert_eq!(g.outcome, Outcome::Win(Two));
    }
}

#[test]
fn flatMcAiCastsLightningBoltWhenNoRestrictionApplies() {
    run_turn(&mut bolt_game(None), false);
}
#[test]
fn flatMcAiDoesNotCastRedSpellWhileIonaIsOnBattlefield() {
    run_turn(&mut bolt_game(Some("Iona, Shield of Emeria")), true);
}
#[test]
fn flatMcAiDoesNotCastNamedSpellWhileMeddlingMageIsOnBattlefield() {
    run_turn(&mut bolt_game(Some("Meddling Mage")), true);
}
#[test]
fn flatMcAiDoesNotCastSpellsAfterOrimsChantResolvesAgainstIt() {
    run_turn(&mut bolt_game(Some("Orim's Chant")), true);
}
