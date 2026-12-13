use super::{installed_card, player};
use forge_native::game::{
    CastFrom, Game, GraveyardKeyword, Phase,
    Seat::{One, Two},
    Target,
    depths::PermanentRef,
};

fn fixture(creatures: &[&str]) -> Game<'static> {
    let mut p = player();
    for _ in 0..3 {
        p.put_in_play(installed_card("Island"));
    }
    for name in creatures {
        p.put_in_play(installed_card(name));
    }
    p.graveyard.push(installed_card("Open Communications"));
    p.library.push(installed_card("Forest"));
    let mut game = Game::with_starting_player([p, player()], One);
    game.phase = Phase::Main1;
    game
}
fn casts(g: &Game) -> Vec<CastFrom> {
    let id = g
        .player(One)
        .graveyard
        .iter()
        .find(|c| c.name == "Open Communications")
        .unwrap()
        .graveyard_id
        .unwrap();
    g.graveyard_casts_for(One, One, id)
        .filter(|s| s.graveyard_keyword() == Some(GraveyardKeyword::BeamMeUp))
        .collect()
}
fn maroon_bears(g: &mut Game) {
    let id = g
        .player(One)
        .battlefield
        .iter()
        .find(|b| b.card.name == "Grizzly Bears")
        .unwrap()
        .id;
    g.add_card_to_zone(
        One,
        forge_native::game::card_identity::PlayerZone::Hand,
        installed_card("Marooned"),
    );
    g.cast_without_paying(
        One,
        0,
        Target::Creature {
            controller: One,
            id,
        },
    )
    .unwrap();
    g.resolve_top().unwrap();
    g.resolve_aura_tap(false).unwrap();
    assert_eq!(
        g.player(One).battlefield.last().unwrap().enchanted,
        Some(PermanentRef {
            controller: One,
            id
        })
    );
}
#[test]
fn beamsUpFromTheGraveyardForItsOwnCost() {
    let mut g = fixture(&["Grizzly Bears"]);
    let options = casts(&g);
    assert_eq!(options.len(), 1);
    let card = options[0].card_in(&g, One).unwrap();
    assert_eq!(
        card.graveyard_keyword_cost(GraveyardKeyword::BeamMeUp)
            .unwrap()
            .remaining(),
        3
    );
    assert_eq!(card.cost.remaining(), 1);
    assert!(
        card.exile_replacements()
            .any(|k| k.description() == "Beam me up")
    );
    g.cast_from(options[0], Target::None).unwrap();
    assert_eq!(g.player(One).hand[0].name, "Grizzly Bears");
    assert_eq!(
        g.player(One)
            .battlefield
            .iter()
            .filter(|b| b.tapped)
            .count(),
        3
    );
    g.resolve_top().unwrap();
    assert_eq!(g.player(One).exile[0].name, "Open Communications");
    assert_eq!(g.player(One).hand[1].name, "Forest");
}
#[test]
fn doesNotBeamUpWithNoCreature() {
    let g = fixture(&[]);
    assert!(casts(&g).is_empty());
}
#[test]
fn aMaroonedCreatureCannotBeBeamedUp() {
    let mut g = fixture(&["Grizzly Bears"]);
    let original = casts(&g)[0];
    maroon_bears(&mut g);
    assert!(casts(&g).is_empty());
    assert!(g.cast_from(original, Target::None).is_err());
    assert!(g.player(One).battlefield.iter().all(|b| !b.tapped));
}
#[test]
fn eachKeywordTargetsItsOwnSpellProperty() {
    let mut p = player();
    for name in [
        "Open Communications",
        "Deep Analysis",
        "Channeled Dragonfire",
    ] {
        p.graveyard.push(installed_card(name));
    }
    let g = Game::with_starting_player([p, player()], Two);
    for (c, expected) in g.player(One).graveyard.iter().zip([
        "Spell.BeamMeUp+castKeyword",
        "Spell.Flashback+castKeyword",
        "Spell.Harmonize+castKeyword",
    ]) {
        assert_eq!(
            c.exile_replacements()
                .map(|k| k.valid_stack_sa())
                .collect::<Vec<_>>(),
            [expected]
        );
    }
}
#[test]
fn anotherCreatureStillPaysTheCost() {
    let mut g = fixture(&["Grizzly Bears", "Runeclaw Bear"]);
    maroon_bears(&mut g);
    let choices = casts(&g);
    assert_eq!(choices.len(), 1);
    g.cast_from(choices[0], Target::None).unwrap();
    assert_eq!(g.player(One).hand[0].name, "Runeclaw Bear");
}
