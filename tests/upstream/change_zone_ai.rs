use super::{installed_card, player};
use forge_native::{
    duel::choose_main_cast,
    game::{
        CastFrom, Game, Phase,
        Seat::{One, Two},
        Target,
    },
};

fn exhume(own: Option<&str>, theirs: Option<&str>) -> Game<'static> {
    let (mut ai, mut opp) = (player(), player());
    for _ in 0..2 {
        ai.put_in_play(installed_card("Swamp"));
    }
    ai.hand.push(installed_card("Exhume"));
    ai.graveyard.extend(own.map(installed_card));
    opp.graveyard.extend(theirs.map(installed_card));
    let mut g = Game::with_starting_player([opp, ai], Two);
    g.phase = Phase::Main1;
    g
}
#[test]
fn testExhumeWithEmptyOpponentGraveyard() {
    let mut g = exhume(Some("Akroma, Angel of Wrath"), None);
    let source = choose_main_cast(&g).expect("Exhume should return the AI's creature");
    assert_eq!(source, CastFrom::Hand(0));
    g.cast_from(source, Target::None).unwrap();
    g.resolve_top().unwrap();
    assert!(
        g.player(Two)
            .battlefield
            .iter()
            .any(|b| b.card.name == "Akroma, Angel of Wrath")
    );
    assert!(g.player(One).battlefield.is_empty());
}
#[test]
fn testExhumeRequiresAnOwnCreature() {
    for own in [None, Some("Swamp")] {
        assert_eq!(choose_main_cast(&exhume(own, Some("Grizzly Bears"))), None);
    }
}

#[test]
fn testXTargetCountIgnoresTheAisOwnPermanents() {
    use forge_native::game::Effect;
    let (mut ai, mut opponent) = (player(), player());
    for _ in 0..12 {
        ai.put_in_play(installed_card("Island"));
    }
    for card in ["Ornithopter", "Sol Ring", "Runeclaw Bear"] {
        ai.put_in_play(installed_card(card));
    }
    for card in ["Colossal Dreadmaw", "Ancient Brontodon"] {
        opponent.put_in_play(installed_card(card));
    }
    ai.hand.push(installed_card("Distorting Wake"));
    let mut g = Game::with_starting_player([opponent, ai], Two);
    g.phase = Phase::Main2;
    g.check_state_effects();
    let source = CastFrom::Hand(0);
    assert!(
        g.player(Two).hand[0]
            .spell
            .contains(&Effect::ReturnXNonlands)
    );
    assert_eq!(choose_main_cast(&g), Some(source));
    assert_eq!(g.ai_x(source, Target::None), 2);
    let targets = g.preferred_bounce_targets(Two, source);
    assert_eq!(targets.len(), 2);
    assert!(targets.iter().all(|t| t.controller == One));
    g.try_ai_cast(source, |_| Target::None).unwrap();
    g.resolve_top().unwrap();
    assert_eq!(g.player(One).hand.len(), 2);
    let mana_spent: usize = g
        .player(Two)
        .battlefield
        .iter()
        .filter(|b| b.tapped)
        .map(|b| if b.card.name == "Sol Ring" { 2 } else { 1 })
        .sum();
    assert_eq!(mana_spent, 5);
}
