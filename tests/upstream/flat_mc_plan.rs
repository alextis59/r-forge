use super::installed_card;
use forge_native::{
    deck_plan::{DeckPlan, Setting},
    duel::search_main_plays,
    game::{Card, CastFrom, Game, Phase, Player, Seat::Two, Target},
    monte_carlo::Config,
    opening_hand::Archetype,
};
use std::time::Duration;

fn deck(groups: &[(usize, &[&str])]) -> Vec<Card<'static>> {
    let mut cards = Vec::new();
    for (count, spells) in groups {
        for name in *spells {
            cards.extend(std::iter::repeat_n(installed_card(name), *count));
        }
        cards.extend(std::iter::repeat_n(installed_card("Mountain"), 20));
    }
    cards
}
fn auto(cards: &[Card]) -> DeckPlan {
    DeckPlan::read(cards.iter(), Setting::Auto)
}

#[test]
fn burnDeckIsRecognised() {
    let cards = deck(&[
        (4, &["Lightning Bolt", "Chain Lightning", "Shock"]),
        (1, &["Runeclaw Bear", "Hill Giant"]),
    ]);
    assert_eq!(auto(&cards).archetype, Archetype::Burn);
}
#[test]
fn counterspellDeckIsControl() {
    let cards = deck(&[
        (4, &["Counterspell", "Mana Leak", "Essence Scatter"]),
        (1, &["Serra Angel", "Divination"]),
    ]);
    assert_eq!(auto(&cards).archetype, Archetype::Control);
}
#[test]
fn cheapCreatureDeckIsAggro() {
    let cards = deck(&[
        (
            4,
            &[
                "Runeclaw Bear",
                "Goblin Piker",
                "Elite Vanguard",
                "Savannah Lions",
            ],
        ),
        (1, &["Shock"]),
    ]);
    assert_eq!(auto(&cards).archetype, Archetype::Aggro);
}
#[test]
fn aTinyOrMixedDeckIsMidrange() {
    assert_eq!(
        auto(&deck(&[(1, &["Hill Giant", "Divination"])])).archetype,
        Archetype::Midrange
    );
}
#[test]
fn theSettingCanForceOrSwitchOffThePlan() {
    let cards = deck(&[(4, &["Lightning Bolt", "Shock"])]);
    for setting in [Some("off"), None] {
        let plan = DeckPlan::read(cards.iter(), Setting::from_profile(setting));
        assert!(!plan.enabled);
        assert_eq!(plan, DeckPlan::read(cards.iter(), Setting::Off));
    }
    assert_eq!(
        DeckPlan::read(cards.iter(), Setting::parse("Control")).archetype,
        Archetype::Control
    );
}
#[test]
fn samePlanEveryTime() {
    let cards = deck(&[(4, &["Runeclaw Bear", "Goblin Piker", "Shock"])]);
    let first = auto(&cards);
    for _ in 0..5 {
        assert_eq!(auto(&cards).archetype, first.archetype);
    }
}
#[test]
fn lookaheadStillPicksTheBlockerWhenTheCrackBackIsLethal() {
    let (mut me, mut foe) = (Player::default(), Player::default());
    me.life = 5;
    for _ in 0..2 {
        for name in ["Mountain", "Island"] {
            me.put_in_play(installed_card(name));
        }
        foe.put_in_play(installed_card("Hill Giant"));
    }
    for b in me.battlefield.iter_mut().chain(&mut foe.battlefield) {
        b.summoning_sick = false;
    }
    me.hand = ["Hill Giant", "Divination"].map(installed_card).into();
    me.library = vec![installed_card("Mountain"); 10];
    foe.library = vec![installed_card("Plains"); 10];
    let mut g = Game::with_starting_player([foe, me], Two);
    g.phase = Phase::Main2;
    let cfg = Config {
        opponent_lookahead_percent: 60,
        budget: Duration::from_secs(8),
        ..Default::default()
    };
    let draw = (CastFrom::Hand(1), Target::None);
    let blocker = (CastFrom::Hand(0), Target::None);
    assert_eq!(
        search_main_plays(&g, &[draw, blocker], &cfg, 42)
            .unwrap()
            .action,
        Some(blocker)
    );
}
