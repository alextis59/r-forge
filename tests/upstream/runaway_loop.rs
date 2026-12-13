use super::{installed_card, player};
use forge_native::game::{Game, Seat::Two, runaway::Activation};

#[test]
fn anAbilityThatKeepsComingBackIsStoppedAfterTheLimit() {
    let mut ai = player();
    ai.put_in_play(installed_card("Saheeli Rai"));
    let mut g = Game::new([player(), ai]);
    let card = &g.player(Two).battlefield[0].card;
    let ability = card
        .loyalty_abilities
        .iter()
        .find(|a| a.effect == forge_native::game::loyalty::Effect::CopyAsArtifact)
        .expect("Saheeli's copy ability");
    let copy = Activation {
        card: card.name,
        description: ability.description,
    };
    for _ in 0..39 {
        g.note_ai_activation(Two, copy);
    }
    assert!(!g.ai_activation_limit_reached(Two, copy, 40));
    g.note_ai_activation(Two, copy);
    assert!(g.ai_activation_limit_reached(Two, copy, 40));
    assert!(g.prevent_runaway_activation(Two, copy));
}
