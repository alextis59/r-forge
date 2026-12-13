use super::*;
use forge_native::game::{depths::PermanentRef, rooms::Door};

#[test]
fn endlessMandatoryTriggersDrawTheGame() {
    let mut p = player();
    for name in ["Gremlin Tamer", "Secret Arcade", "Night of Souls' Betrayal"] {
        p.put_in_play(installed_card(name));
    }
    p.hand.push(installed_card("Sterling Grove"));
    let mut g = Game::new([p, player()]);
    g.phase = Phase::Main1;
    let room = PermanentRef {
        controller: One,
        id: g.player(One).battlefield[1].id,
    };
    // AITest.addCard inserts the printed split card directly with no door designations.
    g.set_room_snapshot(room, &[Door::Left, Door::Right], &[])
        .unwrap();
    g.check_state_effects();
    g.put_from_hand_onto_battlefield(One, 0).unwrap();
    for _ in 0..1000 {
        if g.outcome != Outcome::InProgress {
            break;
        }
        if g.stack_size() == 0 {
            g.advance().unwrap();
        } else {
            g.resolve_top().unwrap();
        }
    }
    assert_eq!(g.outcome, Outcome::Draw);
}
