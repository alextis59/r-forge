use forge_native::netplay::{
    Event,
    client::{Client, Login, Notice, ReconnectState},
    gui::{
        GuiEvent,
        delta::{ChecksumMode, ChecksumStatus, CombatBand, DeltaKey, DeltaState, StateProperty},
        views::{ViewKey, ViewTracker},
    },
    object_stream::Value,
};
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::{Duration, Instant};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let port: u16 = std::env::args()
        .nth(1)
        .ok_or("expected the loopback server port")?
        .parse()?;
    let mut client = Client::connect(
        SocketAddr::from(([127, 0, 0, 1], port)),
        Login {
            username: "Fixture player".into(),
            version: Some("2.0.16".into()),
            avatar: 1,
            sleeve: 0,
            mobile: false,
        },
    )?;

    let mut seat = None;
    let mut saw_reconnect = false;
    let mut state = None;
    let mut opened = false;
    let mut views = ViewTracker::default();
    let until = Instant::now() + Duration::from_secs(8);
    while Instant::now() < until {
        match client.poll() {
            Some(Notice::Received(Event::LobbySnapshot(snapshot))) => {
                assert!(seat.is_none(), "lobby snapshot displayed during reconnect");
                seat = snapshot.seat();
            }
            Some(Notice::Received(Event::Gui(event))) if event.method == "setGameView" => {
                assert_eq!(seat, Some(1));
                assert!(saw_reconnect);
                assert_eq!(client.reconnect_state(), ReconnectState::Connected);
                let snapshot = event.game_snapshot()?;
                assert_eq!(snapshot.players()?.len(), 2);
                if opened {
                    assert_eq!(snapshot.sequence, 27);
                    client.send(&Event::Gui(GuiEvent::with_game_snapshot(
                        event.id, &snapshot,
                    )?))?;
                    state = Some(DeltaState::from_snapshot(snapshot)?);
                    continue;
                }
                assert_eq!(snapshot.sequence, 23);
                snapshot.install_views(&mut views)?;
                let card = views.get(ViewKey::Card(7)).ok_or("missing snapshot card")?;
                let player = views
                    .get(ViewKey::Player(1))
                    .ok_or("missing snapshot player")?;
                let Some(Value::Reference(owner)) = card.fields().property("Owner") else {
                    return Err("card is missing its reference back to the player".into());
                };
                let owner = owner.target().ok_or("owner link was lost")?;
                let Value::TrackedView(owner) = owner.as_ref() else {
                    return Err("owner link points outside the player views".into());
                };
                assert!(Arc::ptr_eq(owner, &player));
                state = Some(DeltaState::from_snapshot(snapshot)?);
            }
            Some(Notice::Received(Event::Gui(event))) if event.method == "openView" => {
                assert!(state.is_some(), "openView arrived before the resume state");
                event.receive_views(&mut views)?;
                opened = true;
            }
            Some(Notice::Received(Event::Gui(event))) if event.method == "applyDelta" => {
                assert!(opened, "delta arrived before the resumed view opened");
                let delta = event.decoded_delta()?;
                let state = state.as_mut().ok_or("missing game state")?;
                if delta.sequence == 28 {
                    assert_eq!(state.sequence(), 27);
                }
                let mode = if matches!(delta.sequence, 28 | 30 | 31) {
                    ChecksumMode::Stable
                } else {
                    ChecksumMode::Sampled
                };
                let (skipped, check) =
                    client.apply_game_delta(state, &delta, mode, delta.sequence.try_into()?)?;
                assert_eq!(skipped, 0);
                match (delta.sequence, check) {
                    (24 | 28..=31, ChecksumStatus::Match { .. }) => {}
                    (25 | 26 | 32, ChecksumStatus::Mismatch { expected, actual }) => {
                        assert_eq!(expected ^ actual, 1);
                    }
                    _ => {
                        return Err(format!(
                            "unexpected checksum at sequence {}: {check:?}",
                            delta.sequence
                        )
                        .into());
                    }
                }
                let game = state.game_key().ok_or("missing game key")?;
                if delta.sequence == 28 {
                    let Some(StateProperty::Combat(bands)) = state.property(game, "CombatView")
                    else {
                        return Err("missing combat in the rebuilt snapshot".into());
                    };
                    check_full_combat(bands);
                    check_full_stack(state, game);
                    assert_eq!(keyword_group_count(state)?, 2);
                } else if delta.sequence == 29 {
                    assert!(
                        matches!(state.property(DeltaKey::StackItem(42), "Description"),
                        Some(StateProperty::Data(value)) if matches!(value.as_ref(),
                            Value::Text(description) if description == &"Updated stack item".into()))
                    );
                    assert_eq!(keyword_group_count(state)?, 0);
                } else if delta.sequence == 30 {
                    let Some(StateProperty::Combat(bands)) = state.property(game, "CombatView")
                    else {
                        return Err("missing stable checksum combat bands".into());
                    };
                    assert_eq!(bands.len(), 1);
                    assert_eq!(bands[0].attackers, vec![DeltaKey::Card(7)]);
                    assert_eq!(bands[0].defender, DeltaKey::Player(2));
                } else if delta.sequence == 31 {
                    assert!(state.property(game, "CombatView").is_none());
                }
                if delta.sequence == 32 {
                    client.close();
                    println!(
                        "Rust retained seat 1, resolved the card owner, verified the updated state, and accepted the replacement snapshot."
                    );
                    return Ok(());
                }
            }
            Some(Notice::ConnectionClosed) => {
                return Err("client received a close notice during retry".into());
            }
            _ => {}
        }
        saw_reconnect |= client.reconnect_state() == ReconnectState::Reconnecting;
        std::thread::sleep(Duration::from_millis(5));
    }
    Err("client did not complete the resume and checksum verification".into())
}

fn check_full_combat(bands: &[CombatBand]) {
    assert_eq!(bands.len(), 3);
    let player = bands
        .iter()
        .find(|band| band.defender == DeltaKey::Player(2))
        .unwrap();
    assert_eq!(player.attackers, [DeltaKey::Card(7), DeltaKey::Card(8)]);
    assert_eq!(player.blockers, [DeltaKey::Card(10)]);
    assert_eq!(player.planned_blockers, [DeltaKey::Card(11)]);
    for (attacker, defender) in [(9, 12), (13, -1)] {
        let band = bands
            .iter()
            .find(|band| band.defender == DeltaKey::Card(defender))
            .unwrap();
        assert_eq!(band.attackers, [DeltaKey::Card(attacker)]);
        assert!(band.blockers.is_empty());
        assert!(band.planned_blockers.is_empty());
    }
}

fn keyword_group_count(state: &DeltaState) -> std::io::Result<usize> {
    let card = DeltaKey::Card(7);
    let Some(StateProperty::Reference(card_state)) = state.property(card, "CurrentState") else {
        return Err(std::io::Error::other("missing fixture card state"));
    };
    let Some(StateProperty::Data(value)) = state.property(*card_state, "Keywords") else {
        return Err(std::io::Error::other("missing fixture keyword collection"));
    };
    let Value::Record(collection) = value.as_ref() else {
        return Err(std::io::Error::other("expected decoded keyword collection"));
    };
    Ok(collection.keyword_groups()?.len())
}

fn check_full_stack(state: &DeltaState, game: DeltaKey) {
    let first = DeltaKey::StackItem(41);
    let top = DeltaKey::StackItem(42);
    let sub = DeltaKey::StackItem(43);
    assert!(matches!(state.property(game, "Stack"),
        Some(StateProperty::Collection(stack)) if stack == &[top, first]));
    assert!(matches!(state.property(top, "TargetStackItems"),
        Some(StateProperty::Collection(stack)) if stack == &[first]));
    assert!(matches!(state.property(first, "SubInstance"),
        Some(StateProperty::Reference(item)) if *item == sub));
    assert!(matches!(
        state.property(sub, "SourceCard"),
        Some(StateProperty::Reference(DeltaKey::Card(14)))
    ));
    assert!(matches!(state.property(DeltaKey::Card(14), "Zone"),
        Some(StateProperty::Data(value)) if matches!(value.as_ref(),
            Value::Enum(zone) if zone.name == "Stack".into())));
}
