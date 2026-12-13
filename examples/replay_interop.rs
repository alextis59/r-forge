use forge_native::{
    netplay::{
        Event, JavaString,
        gui::{
            Arguments, GuiEvent, InlineArguments,
            views::{HostView, ViewArg, ViewKey, ViewTracker},
        },
        object_stream::Value,
        read_wire,
    },
    replay::{ReplayReader, ReplayRecorder},
};
use std::fs::File;
use std::io::{BufReader, BufWriter, Write};

fn events() -> Vec<Event> {
    let shared = Some("même\0🃏".into());
    let unpaired = JavaString("lone".encode_utf16().chain([0xd800]).collect());
    let host = ViewTracker::<()>::default();
    let mut card = HostView::new(ViewKey::Card(17));
    card.register_consumer(0);
    let player = HostView::new(ViewKey::Player(1));
    let gui = |id, method, views| {
        Event::Gui(
            GuiEvent::with_view_refs(id, method, &host, Some(0), views)
                .unwrap()
                .unwrap(),
        )
    };
    vec![
        Event::Heartbeat,
        Event::Login {
            avatar: -4,
            mobile: true,
            sleeve: 17,
            username: Some("André".into()),
            version: Some("2.0.16".into()),
        },
        Event::Message {
            message: shared.clone(),
            source: shared,
            kind: None,
        },
        Event::SeatLost,
        Event::Message {
            message: Some("島🃏 forêt\n".repeat(9000).as_str().into()),
            source: None,
            kind: Some("WARNING".into()),
        },
        Event::Logout { username: None },
        Event::DraftSeatPicked {
            seat: 3,
            queue_depths: vec![0, 3, 0, 2, 1, 0],
        },
        Event::Logout {
            username: Some(unpaired),
        },
        Event::Gui(GuiEvent {
            id: 0,
            method: "showErrorDialog".into(),
            arguments: Arguments::Inline(
                InlineArguments::from_text(&[Some("même\0🃏".into()), Some("même\0🃏".into())])
                    .unwrap(),
            ),
        }),
        Event::Gui(GuiEvent {
            id: 1,
            method: "showCombat".into(),
            arguments: Arguments::Inline(InlineArguments::from_text(&[]).unwrap()),
        }),
        gui(2, "setCard", ViewArg::Single(&card)),
        gui(3, "showManaPool", ViewArg::Single(&player)),
        gui(4, "showRevealedCards", ViewArg::List(vec![&card])),
    ]
}

fn check(event: &Event, decoded: Event) {
    if let (Event::Gui(expected), Event::Gui(actual)) = (event, &decoded)
        && expected.method == "showErrorDialog"
    {
        assert_eq!((actual.id, &actual.method), (expected.id, &expected.method));
        assert_eq!(
            expected.text_arguments().unwrap(),
            actual.text_arguments().unwrap()
        );
    } else {
        assert_eq!(&decoded, event);
    }
}

fn wrapped(input: &str, output: &str) -> std::io::Result<()> {
    use forge_native::netplay::card_events::{CardEvent, CardView, Change, WrappedEvent};
    use forge_native::netplay::event_forwarder::{EventForwarder, EventKind};
    use std::{fs, path::Path, sync::Arc};
    let card = |name: &str, image: &str| {
        Arc::new(CardView {
            id: 7,
            name: Some(name.into()),
            image_key: Some(image.into()),
        })
    };
    let source = card("Delver of Secrets", "c:Delver");
    let changed = card("Insectile Aberration", "c:Insectile");
    let current = card("Client's new view", "c:Client");
    let mut host = ViewTracker::default();
    let mut client = ViewTracker::default();
    let mut rebuilt = Vec::new();
    for (i, change) in [
        Change::Tapped(true),
        Change::Tapped(false),
        Change::Phased(true),
        Change::Sacrificed,
    ]
    .into_iter()
    .enumerate()
    {
        let name = format!("wrapped-{i}");
        host.put(
            ViewKey::Card(7),
            Arc::clone(if i == 1 { &changed } else { &source }),
        );
        if i >= 1 {
            client.put(ViewKey::Card(7), Arc::clone(&current));
        }
        let java = WrappedEvent(fs::read(Path::new(input).join(&name))?);
        let received = java.resolve(&client)?;
        assert_eq!(received.change, change);
        let actual = received.card.unwrap();
        if i >= 2 {
            assert!(Arc::ptr_eq(&actual, &current));
        } else {
            assert_eq!(actual, source);
        }
        let event = CardEvent {
            change,
            card: Some(Arc::clone(&source)),
        };
        let wrapped_event = event.wrap(&host)?;
        fs::write(Path::new(output).join(name), &wrapped_event.0)?;
        rebuilt.push(wrapped_event);
    }
    let [tapped, untapped, phased, sacrificed]: [WrappedEvent; 4] = rebuilt.try_into().unwrap();
    let control = |name| fs::read(Path::new(input).join(name)).map(WrappedEvent);
    let redraw = control("redraw.stream")?;
    let priority = control("priority.stream")?;
    let turn_ended = control("turn-ended.stream")?;
    let events = [
        redraw.clone(),
        priority.clone(),
        tapped,
        priority.clone(),
        untapped,
        phased,
        turn_ended,
        sacrificed,
        priority,
        redraw,
    ];
    let mut forwarder = EventForwarder::default();
    let mut batches = Vec::new();
    for event in events {
        let kind = EventKind::from_class(&event.class_name()?);
        batches.extend(forwarder.push(kind, event));
    }
    assert!(forwarder.has_pending_events());
    batches.extend(forwarder.flush());
    assert!(!forwarder.has_pending_events());
    assert_eq!(
        batches.iter().map(Vec::len).collect::<Vec<_>>(),
        [4, 2, 3, 1]
    );
    let mut wire = File::create(Path::new(output).join("batched.wire"))?;
    for (index, batch) in batches.into_iter().enumerate() {
        let packet = GuiEvent::with_event_batch(41 + index as i32, batch)?;
        let decoded = packet.decoded_delta()?;
        assert_eq!(decoded.sequence, -1);
        assert!(decoded.updates.is_empty() && decoded.new_objects.is_empty());
        Event::Gui(packet).write_wire(&mut wire)?;
    }
    Ok(())
}

fn rewrite_game(input: &str, output: &str, rebuild_snapshots: bool) -> std::io::Result<()> {
    use std::{io, sync::Arc};
    let reader = ReplayReader::open(input)?;
    let mut recorder = ReplayRecorder::new(File::create(output)?, &reader.header)?;
    let mut rebuilt = 0;
    for frame in reader {
        let Event::Gui(call) = Event::decode_payload(&frame.payload)? else {
            return Err(io::Error::other("expected a replay GUI message"));
        };
        let event = if rebuild_snapshots && call.method == "setGameView" {
            let snapshot = call.game_snapshot()?;
            let mut tracker = ViewTracker::default();
            snapshot.install_views(&mut tracker)?;
            for player in snapshot.players()? {
                let Some(Value::TrackedView(player)) = player.as_deref() else {
                    return Err(io::Error::other("expected a decoded player"));
                };
                assert!(Arc::ptr_eq(player, &tracker.get(player.key()).unwrap()));
            }
            rebuilt += 1;
            Event::Gui(GuiEvent::with_game_snapshot(call.id, &snapshot)?)
        } else {
            Event::Gui(call)
        };
        recorder.append(frame.time_ms, &event.replay_payload()?);
    }
    if rebuild_snapshots {
        assert!(rebuilt > 0, "missing a full match snapshot");
        println!("Rust rebuilt {rebuilt} match snapshots from decoded views.");
    }
    recorder.finish().map(|_| ())
}

fn benchmark() -> std::io::Result<()> {
    use std::time::Instant;
    let all = events();
    let workload = [&all[0], &all[1], &all[2], &all[3], &all[6]];
    let mut times = Vec::new();
    for round in 0..9 {
        let start = Instant::now();
        for i in 0..1000 {
            let expected = workload[i % workload.len()];
            let mut wire = Vec::new();
            expected.write_wire(&mut wire)?;
            let event =
                read_wire(&mut wire.as_slice(), 16 * 1024 * 1024)?.expect("missing message");
            assert_eq!(expected, &event);
        }
        if round >= 2 {
            times.push(start.elapsed());
        }
    }
    times.sort();
    println!(
        "Rust median for 1000 wire round trips: {:.3} ms",
        times[3].as_secs_f64() * 1000.
    );
    Ok(())
}

fn main() -> std::io::Result<()> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if let [flag, input, output] = args.as_slice()
        && matches!(flag.as_str(), "--game" | "--snapshots")
    {
        return rewrite_game(input, output, flag == "--snapshots");
    }
    if args == ["--bench"] {
        return benchmark();
    }
    if let [flag, input, output] = args.as_slice()
        && flag == "--wrapped"
    {
        return wrapped(input, output);
    }
    let [java_replay, java_wire, rust_replay, rust_wire, copy_path] = args.as_slice() else {
        panic!("expected input, wire, output, wire and copy paths")
    };
    let mut reader = ReplayReader::open(java_replay)?;
    assert_eq!(reader.header.title, "Zoë\0🃏 vs 龍".into());
    assert!(reader.header.start_millis > 0);
    assert_eq!(
        reader.header.version,
        forge_native::replay::Header::new("").version
    );
    let mut copy = ReplayRecorder::new(File::create(copy_path)?, &reader.header)?;
    let mut recorder = ReplayRecorder::create(rust_replay, "Zoë\0🃏 vs 龍")?;
    let mut inbound = BufReader::new(File::open(java_wire)?);
    let mut outbound = BufWriter::new(File::create(rust_wire)?);
    let mut previous = -1;
    for event in events() {
        let frame = reader.next().expect("missing Java replay event");
        assert!(frame.time_ms >= previous);
        previous = frame.time_ms;
        check(
            &event,
            read_wire(&mut inbound, 16 * 1024 * 1024)?.expect("missing Java wire event"),
        );
        check(&event, Event::decode_payload(&frame.payload)?);
        copy.append(frame.time_ms, &frame.payload);
        recorder.send(&event);
        event.write_wire(&mut outbound)?;
    }
    assert!(read_wire(&mut inbound, 16 * 1024 * 1024)?.is_none());
    let gui = reader.next().expect("missing Java GUI message");
    let delta = Event::decode_payload(&gui.payload)?;
    let Event::Gui(call) = &delta else {
        panic!("expected GUI envelope")
    };
    assert_eq!(call.method, "applyDelta");
    assert!(matches!(&call.arguments, Arguments::Inline(args) if args.len() == 1));
    recorder.send(&delta);
    copy.append(gui.time_ms, &gui.payload);
    assert!(reader.next().is_none());
    recorder.finish()?;
    copy.finish()?;
    outbound.flush()
}
