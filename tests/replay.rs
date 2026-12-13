use forge_native::{
    netplay::{
        Event, JavaString,
        card_events::{CardEvent, CardView, Change},
        gui::{
            GuiEvent,
            views::{HostView, ReceivedViews, ViewArg, ViewKey, ViewTracker, read_gui_views},
        },
        read_wire, write_wire_payload,
    },
    replay::{Header, ReplayReader, ReplayRecorder},
};
use std::io::{self, Write};
use std::sync::Arc;

#[test]
fn recover_at_every_byte_boundary_and_reject_bad_headers() {
    let header = Header {
        version: "2.0.16".into(),
        start_millis: -43,
        title: JavaString(vec![0, 0xd800, 0x7f, 0x800].into()),
    };
    let mut recorder = ReplayRecorder::new(Vec::new(), &header).unwrap();
    let header_len = ReplayRecorder::new(Vec::new(), &header)
        .unwrap()
        .finish()
        .unwrap()
        .len();
    recorder.append(100, &[]);
    recorder.append(i32::MAX, &[0x30, 0x40]);
    let bytes = recorder.finish().unwrap();
    for cut in 0..=bytes.len() {
        let reader = ReplayReader::new(&bytes[..cut]);
        if cut < header_len {
            assert!(reader.is_err());
            continue;
        }
        let reader = reader.unwrap();
        assert_eq!(reader.header, header);
        let times: Vec<_> = reader.map(|f| f.time_ms).collect();
        let expected = if cut < header_len + 8 {
            &[][..]
        } else if cut < bytes.len() {
            &[100][..]
        } else {
            &[100, i32::MAX][..]
        };
        assert_eq!(times, expected);
    }
    let mut wrong = bytes.clone();
    wrong[7] = 3;
    assert!(ReplayReader::new(&wrong[..]).is_err());
    let mut wrong = bytes;
    wrong[header_len + 4..header_len + 8].copy_from_slice(&u32::MAX.to_be_bytes());
    assert_eq!(ReplayReader::new(&wrong[..]).unwrap().count(), 0);
    for (count, valid) in [(65535, true), (65536, false)] {
        let header = Header::new("x".repeat(count).as_str());
        assert_eq!(ReplayRecorder::new(Vec::new(), &header).is_ok(), valid);
    }
}

#[test]
fn recorder_stops_after_a_partial_write_and_returns_the_error() {
    struct Fails {
        remaining: usize,
    }
    impl Write for Fails {
        fn write(&mut self, data: &[u8]) -> io::Result<usize> {
            if self.remaining == 0 {
                return Err(io::Error::other("disk full"));
            }
            let n = self.remaining.min(data.len());
            self.remaining -= n;
            Ok(n)
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }
    let mut recorder =
        ReplayRecorder::new(Fails { remaining: 2048 }, &Header::new("test")).unwrap();
    recorder.append(0, &vec![0; 65536]);
    assert!(recorder.has_failed());
    recorder.send(&Event::Heartbeat);
    assert_eq!(recorder.finish().err().unwrap().to_string(), "disk full");
}

#[test]
fn wire_frame_limits_checksums_and_fragmented_input() {
    let msg = Event::Message {
        message: Some("🃏\0ab".repeat(9000).as_str().into()),
        source: None,
        kind: None,
    };
    let mut wire = vec![];
    msg.write_wire(&mut wire).unwrap();
    assert!(read_wire(&mut wire.as_slice(), wire.len() - 1).is_err());
    struct Fragments<'a>(&'a [u8]);
    impl io::Read for Fragments<'_> {
        fn read(&mut self, bytes: &mut [u8]) -> io::Result<usize> {
            let len = bytes.len().min(2);
            self.0.read(&mut bytes[..len])
        }
    }
    let mut fragments = Fragments(&wire);
    assert_eq!(read_wire(&mut fragments, wire.len()).unwrap(), Some(msg));
    assert!(read_wire(&mut fragments, wire.len()).unwrap().is_none());
    wire[4 + 17] ^= 0x01; // checksum of the first compressed block
    assert!(read_wire(&mut wire.as_slice(), wire.len()).is_err());
    assert!(read_wire(&mut &wire[..2], wire.len()).is_err());
}

#[test]
fn receiver_knowledge_is_per_card_visit_and_per_consumer() {
    let key = ViewKey::Card(12);
    let mut host = ViewTracker::default();
    let mut src = HostView::new(key);
    src.register_consumer(3);
    host.put(key, Arc::new(()));
    let build = |consumer, method, view| {
        GuiEvent::with_view_refs(2, method, &host, consumer, ViewArg::Single(view)).unwrap()
    };
    assert!(build(Some(2), "setCard", &src).is_none());
    assert!(build(Some(3), "openView", &src).is_none());
    let next_visit = HostView::new(key);
    assert!(build(Some(3), "setCard", &next_visit).is_none());
    assert!(build(None, "setCard", &next_visit).is_some());
    let mut second = HostView::new(ViewKey::Card(13));
    second.register_consumer(3);
    let list = ViewArg::List(vec![&src, &second, &src]);
    let call = GuiEvent::with_view_refs(1, "showRevealedCards", &host, Some(3), list)
        .unwrap()
        .unwrap();
    let mut wire = vec![];
    write_wire_payload(&mut wire, &Event::Gui(call).replay_payload().unwrap()).unwrap();
    let mut client = ViewTracker::default();
    let rec = read_gui_views(&mut wire.as_slice(), wire.len(), &client)
        .unwrap()
        .unwrap();
    assert!(matches!(rec.argument, ReceivedViews::Deferred(_)));
    let replacement = Arc::new("current");
    client.put(key, Arc::clone(&replacement));
    let ViewArg::List(views) = rec.argument.resolve(&client).unwrap() else {
        panic!("expected list")
    };
    assert_eq!(views.len(), 3);
    assert!(views[1].is_none());
    assert!(Arc::ptr_eq(views[0].as_ref().unwrap(), &replacement));
    assert!(Arc::ptr_eq(views[2].as_ref().unwrap(), &replacement));
}

#[test]
fn wrapped_events_reuse_current_views_and_preserve_both_name_and_image_in_detached_views() {
    let key = ViewKey::Card(7);
    let card = Arc::new(CardView {
        id: 7,
        name: Some("Delver of Secrets".into()),
        image_key: Some("c:Delver".into()),
    });
    let new = Arc::new(CardView {
        id: 7,
        name: Some("Insectile Aberration".into()),
        image_key: Some("c:Insectile".into()),
    });
    let mut host = ViewTracker::default();
    let mut client = ViewTracker::default();
    client.put(key, Arc::clone(&new));
    for change in [
        Change::Tapped(false),
        Change::Phased(true),
        Change::Sacrificed,
    ] {
        let event = CardEvent {
            change,
            card: Some(Arc::clone(&card)),
        };
        host.put(key, Arc::clone(&card));
        let current = event.wrap(&host).unwrap().resolve(&client).unwrap();
        assert!(Arc::ptr_eq(current.card.as_ref().unwrap(), &new));
        host.put(key, Arc::clone(&new));
        let detached = event.wrap(&host).unwrap().resolve(&client).unwrap();
        assert_eq!(detached, event);
        let empty = CardEvent { change, card: None };
        assert_eq!(empty.wrap(&host).unwrap().resolve(&client).unwrap(), empty);
    }
}

#[test]
fn wire_metrics_track_complete_compressed_frames_and_exclude_failed_writes() {
    use forge_native::netplay::{
        gui::{Arguments, InlineArguments},
        metrics::{WireByteTracker, WireStats},
    };
    let gui = |method: &str| {
        Event::Gui(GuiEvent {
            id: 0,
            method: method.into(),
            arguments: Arguments::Inline(InlineArguments::from_text(&[]).unwrap()),
        })
    };
    let tracker = WireByteTracker::default();
    let mut wire = Vec::new();
    let delta = gui("applyDelta");
    delta.write_wire_tracked(&mut wire, &tracker).unwrap();
    let delta_bytes = wire.len() as u64;
    gui("setGameView")
        .write_wire_tracked(&mut wire, &tracker)
        .unwrap();
    let full_state_bytes = wire.len() as u64 - delta_bytes;
    Event::Heartbeat
        .write_wire_tracked(&mut wire, &tracker)
        .unwrap();

    let mut truncated = [0; 5];
    assert!(
        delta
            .write_wire_tracked(&mut &mut truncated[..], &tracker)
            .is_err()
    );
    assert_eq!(
        tracker.stats(),
        WireStats {
            total_bytes: wire.len() as u64,
            delta_bytes,
            delta_frames: 1,
            full_state_bytes,
            full_state_frames: 1,
        }
    );

    let mut input = wire.as_slice();
    assert_eq!(read_wire(&mut input, wire.len()).unwrap(), Some(delta));
    assert_eq!(
        read_wire(&mut input, wire.len()).unwrap(),
        Some(gui("setGameView"))
    );
    assert_eq!(
        read_wire(&mut input, wire.len()).unwrap(),
        Some(Event::Heartbeat)
    );
    assert_eq!(read_wire(&mut input, wire.len()).unwrap(), None);

    tracker.set_enabled(false);
    tracker.reset();
    Event::Heartbeat
        .write_wire_tracked(&mut wire, &tracker)
        .unwrap();
    assert_eq!(tracker.stats(), WireStats::default());
}

#[test]
fn remote_text_uses_java_utf16_bounds_and_keeps_raw_recordings_round_trippable() {
    use forge_native::netplay::text::{DEFAULT_MAX_UNITS, for_display, for_log};
    let text = JavaString::from("龍\ta\u{7f}\u{9f}🧪b");
    let display = for_display(Some(&text), DEFAULT_MAX_UNITS).unwrap();
    let log = for_log(Some(&text), DEFAULT_MAX_UNITS).unwrap();
    assert_eq!(display.to_string(), "龍a🧪b");
    assert_eq!(log.to_string(), "龍\\ta\\u007f\\u009f🧪b");

    let clipped = for_display(Some(&text), 6).unwrap();
    let mut expected = vec![0x9f8d, u16::from(b'a'), 0xd83e];
    expected.extend("…[truncated]".encode_utf16());
    assert_eq!(clipped, JavaString(expected.into()));
    let empty = JavaString::default();
    assert_eq!(for_display(Some(&empty), 0).unwrap(), empty);
    assert_eq!(for_log(Some(&text), 0).unwrap().to_string(), "…[truncated]");

    let lonesome = JavaString(vec![0xd800, 0x1b, u16::from(b'X')].into());
    let event = Event::Message {
        message: Some(lonesome.clone()),
        source: Some(text),
        kind: None,
    };
    let mut recorder = ReplayRecorder::new(Vec::new(), &Header::new("remote text")).unwrap();
    recorder.send(&event);
    let bytes = recorder.finish().unwrap();
    let frame = ReplayReader::new(&bytes[..]).unwrap().next().unwrap();
    assert_eq!(Event::decode_payload(&frame.payload).unwrap(), event);
    assert_eq!(
        for_display(Some(&lonesome), DEFAULT_MAX_UNITS)
            .unwrap()
            .0
            .as_ref(),
        &[0xd800, u16::from(b'X')]
    );
}

#[test]
fn replay_message_output_escapes_remote_text_and_preserves_ordinary_event_metadata() {
    use std::{fs, process::Command};
    let path =
        std::env::temp_dir().join(format!("forge-replay-messages-{}.frp", std::process::id()));
    let source = "龍\u{009b}Alice";
    let header = "Match\u{009b}\u{2028}test";
    let mut recorder = ReplayRecorder::create(&path, header).unwrap();
    recorder.send(&Event::Heartbeat);
    recorder.send(&Event::Message {
        message: Some("first\nsecond\r\u{001b}[0m".into()),
        source: Some(source.into()),
        kind: None,
    });
    recorder.send(&Event::Login {
        avatar: 0,
        mobile: false,
        sleeve: 0,
        username: Some("Dā\u{0007}nä".into()),
        version: Some("2.0.16".into()),
    });
    recorder.send(&Event::Logout { username: None });
    recorder.finish().unwrap();

    let run = |flags: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_forge-native"))
            .arg("--replay-info")
            .arg(&path)
            .args(flags)
            .output()
            .unwrap()
    };
    let metadata = run(&["--events"]);
    let messages = run(&["--messages"]);
    let combined = run(&["--messages", "--events"]);
    fs::remove_file(path).unwrap();

    let read = |result: std::process::Output| {
        assert!(result.status.success());
        let output = String::from_utf8(result.stdout).unwrap();
        assert!(!output.contains(['\u{009b}', '\u{2028}', '\u{001b}', '\r']));
        output
            .lines()
            .map(|line| serde_json::from_str::<serde_json::Value>(line).unwrap())
            .collect::<Vec<_>>()
    };
    let metadata = read(metadata);
    assert_eq!(metadata.len(), 5);
    assert_eq!(metadata[1]["event"], "MessageEvent");
    assert!(metadata[1].get("text").is_none());
    assert_eq!(metadata[4]["title"], header);

    let messages = read(messages);
    assert_eq!(messages.len(), 4);
    assert_eq!(messages[0]["frame"], 2);
    assert_eq!(
        messages[0]["text"]["message"],
        "first\\nsecond\\r\\u001b[0m"
    );
    assert_eq!(messages[0]["text"]["source"], "龍\\u009bAlice");
    assert!(messages[0]["text"]["kind"].is_null());
    assert_eq!(messages[1]["text"]["username"], "Dā\\u0007nä");
    assert!(messages[2]["text"]["username"].is_null());
    assert_eq!(messages[3]["frames"], 4);

    let combined = read(combined);
    assert_eq!(combined[0], metadata[0]);
    assert_eq!(&combined[1..], messages.as_slice());
}

#[test]
fn remote_lobby_updates_follow_the_current_host_binding() {
    use forge_native::netplay::lobby::{
        AiOption, ConnectionId, HostSlot, SlotSettings, SlotType, Update,
    };
    let original = Update {
        slot_type: Some(SlotType::Remote),
        ai_profile: Some("assigned-by-host".into()),
        ai_options: Some([AiOption::FullSimulation].into()),
        settings: SlotSettings {
            name: Some("Seated player".into()),
            team: Some(1),
            avatar: Some(10),
            ready: Some(true),
            ..Default::default()
        },
    };
    let peer = ConnectionId(5);
    let stale = ConnectionId(12);
    let mut host = HostSlot::new(original.clone(), Some(stale));
    host.rebind(Some(peer));

    let update = Update {
        slot_type: Some(SlotType::Open),
        ai_options: Some([AiOption::HybridSimulation].into()),
        ai_profile: Some("remote-request".into()),
        settings: SlotSettings {
            name: Some("Zo\në\u{9b}".into()),
            avatar: Some(4),
            team: Some(3),
            dev_mode: Some(true),
            archenemy: Some(true),
            ready: Some(false),
            deck_name: Some("Local deck list".into()),
            ..Default::default()
        },
    };
    let mut wire = Vec::new();
    Event::LobbyUpdate(Box::new(update.clone()))
        .write_wire(&mut wire)
        .unwrap();
    let Event::LobbyUpdate(parsed) = read_wire(&mut wire.as_slice(), wire.len())
        .unwrap()
        .unwrap()
    else {
        panic!("expected a lobby update");
    };
    assert_eq!(*parsed, update);
    assert!(
        host.apply_remote_update(stale, (*parsed).clone(), 32)
            .is_err()
    );
    assert_eq!(host.state(), &original);

    let result = host
        .apply_remote_update(peer, (*parsed).clone(), 32)
        .unwrap();
    assert!(result.cleared_server_fields);
    assert!(result.changed);
    let mut expected = original;
    expected.settings = SlotSettings {
        name: Some("Zoë".into()),
        ..parsed.settings.clone()
    };
    assert_eq!(host.state(), &expected);
    assert!(
        !host
            .apply_remote_update(peer, (*parsed).clone(), 32)
            .unwrap()
            .changed
    );

    host.rebind(None);
    assert!(host.apply_remote_update(peer, *parsed, 32).is_err());
    assert_eq!(host.state(), &expected);
}
