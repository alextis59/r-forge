use super::{installed_card, madness_fixture::*};
use forge_native::game::{
    CastFrom,
    Seat::{One, Two},
    Target,
    card_identity::PlayerZone,
};

fn loot(lands: &[&str], name: &str) {
    let mut g = board(lands, Some("Merfolk Looter"), &[name]);
    let id = g.player(Two).battlefield.last().unwrap().id;
    g.activate_draw(Two, id).unwrap();
    g.resolve_stack().unwrap();
    resolved_creature(&g, name);
}
#[test]
fn looterDiscardsRootwallaAndItIsCastNotLost() {
    loot(&[], "Basking Rootwalla");
}
#[test]
fn arrogantWurmIsCastForItsMadnessCost() {
    loot(&["Forest"; 3], "Arrogant Wurm");
}
#[test]
fn mongrelCostDiscardAtTheEndStepIsCastNotLost() {
    let mut g = ready();
    end_step(&mut g);
    play_mongrel(&mut g);
    resolved_creature(&g, "Basking Rootwalla");
}
#[test]
fn theCastDecisionForAnAffordableMadnessCreatureIsYes() {
    let mut g = board(&[], None, &[]);
    let id = g.add_card_to_zone(Two, PlayerZone::Exile, installed_card("Basking Rootwalla"));
    assert_eq!(
        g.madness_cast_target(Two, g.card_by_id(id).unwrap().exile_id.unwrap()),
        Some(Target::None)
    );
}
#[test]
fn aCounterspellIsNeverDiscardedForMadnessWithNothingToCounter() {
    let mut g = board(&["Island"; 2], Some("Wild Mongrel"), &["Circular Logic"]);
    end_step(&mut g);
    assert!(g.madness_options(Two, mongrel(&g)).is_empty());
    assert!(g.preferred_madness_discards(Two, 1).is_none());
    assert!(g.sure_madness_play(Two, [mongrel(&g)]).is_none());
}
#[test]
fn aCounterspellIsAMadnessOptionWhenTheOpponentHasASpellOnTheStack() {
    let mut g = board(&["Island"; 2], Some("Wild Mongrel"), &["Circular Logic"]);
    for _ in 0..5 {
        g.add_card_to_zone(One, PlayerZone::Battlefield, installed_card("Plains"));
    }
    g.add_card_to_zone(One, PlayerZone::Hand, installed_card("Serra Angel"));
    g.active = One;
    g.cast_from(CastFrom::Hand(0), Target::None).unwrap();
    assert_eq!(g.madness_options(Two, mongrel(&g)), vec![0]);
}
#[test]
fn aMadnessCreatureNeedsNoTargetAndStaysAnOption() {
    let g = board(&["Forest"], Some("Wild Mongrel"), &["Basking Rootwalla"]);
    assert_eq!(g.madness_options(Two, mongrel(&g)), vec![0]);
}
#[test]
fn theCheckLeavesTheCardsAbilitiesUntouched() {
    let g = board(&["Island"; 2], Some("Wild Mongrel"), &["Circular Logic"]);
    let before = g.player(Two).hand[0].clone();
    assert!(g.madness_options(Two, mongrel(&g)).is_empty());
    assert_eq!(g.player(Two).hand[0], before);
    assert_eq!(g.stack_size(), 0);
}

#[test]
fn aSpellWithoutALegalTargetIsNeverDiscardedForMadness() {
    let mut g = board(&["Forest"; 3], Some("Wild Mongrel"), &["Violent Eruption"]);
    end_step(&mut g);
    assert!(g.madness_options(Two, mongrel(&g)).is_empty());
}
