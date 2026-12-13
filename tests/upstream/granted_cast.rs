use super::{installed_card, player};
use forge_native::game::{
    Game, Phase,
    Seat::{One, Two},
    Target,
};

#[test]
fn aGrantThatReachesTheZoneStillWorks() {
    let mut me = player();
    let mut opp = player();
    for _ in 0..10 {
        me.put_in_play(installed_card("Island"));
    }
    me.hand.push(installed_card("Mnemonic Betrayal"));
    opp.graveyard.push(installed_card("Lightning Bolt"));
    let mut g = Game::with_starting_player([me, opp], One);
    g.phase = Phase::Main1;
    let prize = g.player(Two).graveyard[0].game_id;
    g.cast_without_paying(One, 0, Target::None).unwrap();
    g.resolve_top().unwrap();
    let abilities: Vec<_> = g
        .granted_exile_sources(One)
        .filter(|s| s.card_in(&g, One).is_some_and(|c| c.game_id == prize))
        .collect();
    assert_eq!(
        abilities.len(),
        1,
        "Mnemonic Betrayal grants one cast of this card"
    );
    assert!(g.granted_exile_sources(Two).next().is_none());
    g.cast_from(abilities[0], Two).unwrap();
    g.resolve_top().unwrap();
    assert_eq!(g.player(Two).life, 17);
    assert_eq!(g.player(Two).graveyard[0].game_id, prize);
    assert_eq!(
        g.player(One)
            .battlefield
            .iter()
            .filter(|p| p.tapped)
            .count(),
        1
    );
}

fn hand_grants(enchantment: &str, controller: forge_native::game::Seat) -> Game<'static> {
    let mut sides = [player(), player()];
    for _ in 0..8 {
        sides[0].put_in_play(installed_card("Island"));
    }
    for side in &mut sides {
        side.hand.push(installed_card("Lightning Bolt"));
    }
    let mut g = Game::with_starting_player(sides, One);
    g.add_card_to_zone(
        controller,
        forge_native::game::card_identity::PlayerZone::Battlefield,
        installed_card(enchantment),
    );
    if enchantment == "As Foretold" {
        let id = g.player(controller).battlefield.last().unwrap().id;
        g.put_time_counters(controller, id, 5);
    }
    g.phase = Phase::Main1;
    g
}

#[test]
fn aCostReductionAloneDoesNotReachAnotherHand() {
    use forge_native::game::CastFrom;
    let g = hand_grants("As Foretold", One);
    assert_eq!(g.spell_mana_options(One, One, CastFrom::Hand(0)).len(), 2);
    assert!(g.spell_mana_options(One, Two, CastFrom::Hand(0)).is_empty());
}

#[test]
fn aCostReductionRidesOnTopOfAGrant() {
    let mut me = player();
    me.put_in_play(installed_card("Grenzo, Crooked Jailer"));
    for _ in 0..8 {
        me.put_in_play(installed_card("Mountain"));
    }
    let mut opp = player();
    opp.library = vec![installed_card("Lightning Bolt"); 6];
    let mut g = Game::with_starting_player([me, opp], One);
    g.resolve_top().unwrap();
    g.phase = Phase::Main1;
    let heisted = g.granted_exile_sources(One).next().unwrap();
    assert_eq!(
        g.player(Two).exile[0].game_id,
        heisted.card_in(&g, One).unwrap().game_id
    );
    assert_eq!(
        g.spell_mana_options(One, Two, heisted).len(),
        2,
        "Grenzo's discount survives alongside Heist's grant"
    );
}

#[test]
fn aCostReductionGrantedToTheActivePlayerReachesOnlyTheirOwnCards() {
    use forge_native::game::CastFrom;
    let g = hand_grants("Weftwalking", Two);
    assert_eq!(g.spell_mana_options(One, One, CastFrom::Hand(0)).len(), 2);
    assert!(g.spell_mana_options(One, Two, CastFrom::Hand(0)).is_empty());
}
