use super::installed_card;
use forge_native::{
    game::{
        Game, Phase, Player,
        Seat::{One, Two},
        card_identity::PlayerZone,
        madness::Outlet,
    },
    mana::Color,
};

pub(super) fn scenario(deck: &[(&str, usize)], board: &[&str], hand: &[&str]) -> Game<'static> {
    let mut ai = Player::default();
    for name in board {
        ai.put_in_play(installed_card(name));
        ai.battlefield.last_mut().unwrap().summoning_sick = false;
    }
    ai.hand = hand.iter().map(|n| installed_card(n)).collect();
    let mut g = Game::with_starting_player([Player::default(), ai], Two);
    for &(name, count) in deck {
        for _ in 0..count {
            g.add_card_to_zone(Two, PlayerZone::Library, installed_card(name));
        }
    }
    g.turn = 5;
    g.phase = Phase::Main1;
    g
}
pub(super) const DECK: &[(&str, usize)] = &[
    ("Basking Rootwalla", 2),
    ("Arrogant Wurm", 1),
    ("Wild Mongrel", 2),
    ("Aquamoeba", 1),
    ("Grizzly Bears", 8),
];
pub(super) fn board(lands: &[&str], outlet: Option<&str>, hand: &[&str]) -> Game<'static> {
    let mut names = lands.to_vec();
    names.extend(outlet);
    scenario(DECK, &names, hand)
}
pub(super) fn mongrel(g: &Game) -> Outlet {
    Outlet::Permanent(
        g.player(Two)
            .battlefield
            .iter()
            .find(|b| b.card.name == "Wild Mongrel")
            .unwrap()
            .id,
    )
}
pub(super) fn ready() -> Game<'static> {
    board(&["Forest"; 3], Some("Wild Mongrel"), &["Basking Rootwalla"])
}
pub(super) fn end_step(g: &mut Game) {
    g.phase = Phase::End;
    g.active = One;
}
pub(super) fn activate_mongrel(g: &mut Game) -> Result<(), &'static str> {
    let Outlet::Permanent(id) = mongrel(g) else {
        unreachable!()
    };
    let idx = g.preferred_madness_discards(Two, 1).unwrap()[0];
    g.activate_discard_pump(Two, id, idx, Color::Green)
}
pub(super) fn play_mongrel(g: &mut Game) {
    activate_mongrel(g).unwrap();
    g.resolve_stack().unwrap();
}
pub(super) fn resolved_creature(g: &Game, name: &str) {
    let p = g.player(Two);
    assert_eq!(
        p.battlefield.iter().filter(|b| b.card.name == name).count(),
        1
    );
    assert!(p.graveyard.iter().all(|c| c.name != name));
}

use forge_native::game::{CombatStep, Seat};
pub(super) const PHASES: [(Phase, CombatStep); 9] = [
    (Phase::Upkeep, CombatStep::Begin),
    (Phase::Draw, CombatStep::Begin),
    (Phase::Main1, CombatStep::Begin),
    (Phase::Combat, CombatStep::Begin),
    (Phase::Combat, CombatStep::DeclareAttackers),
    (Phase::Combat, CombatStep::DeclareBlockers),
    (Phase::Combat, CombatStep::Damage),
    (Phase::Main2, CombatStep::Begin),
    (Phase::End, CombatStep::Begin),
];
pub(super) fn at(g: &mut Game, timing: (Phase, CombatStep), seat: Seat) {
    (g.phase, g.combat_step) = timing;
    g.active = seat;
}
pub(super) const PLAIN: &[(&str, usize)] = &[("Grizzly Bears", 8), ("Giant Growth", 8)];
