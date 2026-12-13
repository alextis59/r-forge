use super::{Game, One, Phase, Two, card_database, player};
use forge_native::{
    duel::{main_phase_with_limit, parse_card},
    game::{
        Card, Outcome,
        card_identity::PlayerZone,
        depths::PermanentRef,
        rooms::Door::{self, Left, Right},
    },
};

fn card(name: &str) -> Card<'static> {
    parse_card(card_database().get(name).unwrap()).unwrap_or_else(|e| panic!("{name}: {e}"))
}
fn position(room: &str, doors: &[Door], life: i32) -> Game<'static> {
    let mut ai = player();
    ai.life = life;
    ai.put_in_play(card(room));
    ai.put_in_play(card("Keys to the House"));
    for _ in 0..5 {
        ai.put_in_play(card("Island"));
    }
    let mut game = Game::before_first_upkeep([player(), ai], Two);
    game.phase = Phase::Main1;
    game.set_room_snapshot(
        PermanentRef {
            controller: Two,
            id: 0,
        },
        &[Left, Right],
        doors,
    )
    .unwrap();
    game
}
fn play(g: &mut Game) {
    main_phase_with_limit(g, Default::default(), 1).unwrap();
}
fn opened(g: &Game, door: Door) -> bool {
    g.player(Two).battlefield[0].card.door_is_open(door)
}

#[test]
fn doesNotSacrificeItselfJustToLockItsOwnRoom() {
    let mut g = position("Bottomless Pool", &[Left, Right], 20);
    play(&mut g);
    assert_eq!(
        g.player(Two)
            .battlefield
            .iter()
            .filter(|b| b.card.name == "Keys to the House")
            .count(),
        1
    );
    assert!(opened(&g, Left) && opened(&g, Right));
}
#[test]
fn unlocksARoomWhenADoorIsStillLocked() {
    let mut g = position("Bottomless Pool", &[Left], 20);
    play(&mut g);
    assert!(opened(&g, Right));
}
#[test]
fn prefersTheDoorWithAnUnlockTrigger() {
    let mut g = position("Bottomless Pool", &[], 20);
    g.add_card_to_zone(One, PlayerZone::Battlefield, card("Grizzly Bears"));
    play(&mut g);
    assert!(opened(&g, Left));
}
#[test]
fn doesNotOpenADoorWhoseTriggerWouldKillIt() {
    let mut g = position("Derelict Attic", &[], 2);
    for _ in 0..20 {
        g.add_card_to_zone(Two, PlayerZone::Library, card("Swamp"));
    }
    play(&mut g);
    assert!(!opened(&g, Left));
    assert!(opened(&g, Right));
    assert!(g.player(Two).life > 0);
    assert_eq!(g.outcome, Outcome::InProgress);
}
