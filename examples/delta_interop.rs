use forge_native::{
    netplay::{
        Event,
        gui::{
            GuiEvent,
            delta::{
                ChecksumMode, ChecksumStatus, DecodedDelta, DecodedUpdate, DeltaChecksum, DeltaKey,
                DeltaState, PropertyValue, StateProperty, ViewUpdate,
            },
        },
        object_stream::Value,
        read_wire,
    },
    replay::{ReplayReader, ReplayRecorder},
};
use std::fs::{File, read_to_string};
use std::{
    io::{self, BufReader, BufWriter, Write},
    sync::Arc,
};

const NATIVE_UPDATE_ID: i32 = 999;
const NATIVE_CARD_ID: i32 = 15_000;

fn describe(objects: &[ViewUpdate], ordered: bool) -> String {
    let mut rows = Vec::new();
    for object in objects {
        let mut properties: Vec<_> = object
            .properties
            .iter()
            .map(|(key, value)| {
                let value = match value {
                    PropertyValue::Null => "null".into(),
                    PropertyValue::Boolean(value) => value.to_string(),
                    PropertyValue::Integer(value) => value.to_string(),
                    PropertyValue::Long(value) => value.to_string(),
                    PropertyValue::Text(value) => value.to_string(),
                };
                format!("{key}={value}")
            })
            .collect();
        properties.sort_unstable();
        rows.push(format!("{}[{}]", object.key, properties.join(",")));
    }
    if !ordered {
        rows.sort_unstable();
    }
    rows.join(";")
}

fn main() -> io::Result<()> {
    let paths = std::env::args().skip(1).collect::<Vec<_>>();
    if let [flag, input, checksums @ ..] = paths.as_slice()
        && flag == "--state"
    {
        let checksums = checksums.first().map(read_to_string).transpose()?;
        return replay_state(input, checksums.as_deref().unwrap_or_default());
    }
    if let [flag, input, output] = paths.as_slice()
        && matches!(flag.as_str(), "--rebuild" | "--native-update")
    {
        return rebuild_deltas(input, output, flag == "--native-update");
    }
    if let [flag, input, output] = paths.as_slice()
        && flag == "--snapshot-diff"
    {
        return derive_deltas(input, output);
    }
    let [input, output] = paths.as_slice() else {
        return Err(io::Error::other(
            "expected Java input and Rust output paths",
        ));
    };
    let mut input = BufReader::new(File::open(input)?);
    let mut output = BufWriter::new(File::create(output)?);
    let mut count = 0;
    while let Some(event) = read_wire(&mut input, 16 * 1024 * 1024)? {
        let Event::Gui(call) = &event else {
            return Err(io::Error::other("expected delta packet"));
        };
        match call.delta_packet() {
            Ok(packet) => {
                let checksum_properties = packet
                    .checksum_properties
                    .as_ref()
                    .map_or_else(|| "-".into(), |properties| format!("{properties:?}"));
                println!(
                    "{}|{}|{}|{}|{}|{}",
                    packet.sequence,
                    packet.checksum,
                    checksum_properties,
                    packet.approximate_size(),
                    describe(&packet.updates, false),
                    describe(&packet.new_objects, true)
                );
                if packet.sequence == 5 {
                    assert!(std::sync::Arc::ptr_eq(
                        &packet.new_objects[1].properties,
                        &packet.new_objects[2].properties
                    ));
                }
            }
            Err(error) if count == 4 && error.kind() == io::ErrorKind::Unsupported => {
                println!("delta carries events");
            }
            Err(error) => return Err(error),
        }
        let rebuilt = GuiEvent::with_delta(call.id, &call.decoded_delta()?)?;
        Event::Gui(rebuilt).write_wire(&mut output)?;
        count += 1;
    }
    assert_eq!(count, 5);
    output.flush()
}

fn derive_deltas(input: &str, output: &str) -> io::Result<()> {
    const SAMPLE: &[i32] = &[131, 148, 196, 198, 206]; // Life, Battlefield, Turn, Phase, Stack
    let mut reader = ReplayReader::open(input)?;
    let mut result = ReplayRecorder::new(File::create(output)?, &reader.header)?;
    let baseline = reader.next().expect("missing baseline snapshot");
    let Event::Gui(call) = Event::decode_payload(&baseline.payload)? else {
        return Err(io::Error::other("expected baseline snapshot"));
    };
    let snapshot = call.game_snapshot()?;
    let mut previous = DeltaState::from_snapshot(snapshot.clone())?;
    let mut receiver = DeltaState::from_snapshot(snapshot)?;
    result.append(baseline.time_ms, &baseline.payload);
    let mut packet_count = 0;
    for frame in reader {
        let Event::Gui(call) = Event::decode_payload(&frame.payload)? else {
            return Err(io::Error::other("expected a match snapshot"));
        };
        let current = DeltaState::from_snapshot(call.game_snapshot()?)?;
        let (checksum, mode) = if current.sequence() % 2 == 0 {
            (DeltaChecksum::Sampled(SAMPLE), ChecksumMode::Sampled)
        } else {
            (DeltaChecksum::Stable, ChecksumMode::Stable)
        };
        let call = GuiEvent::with_state_diff(call.id, &previous, &current, Some(checksum))?;
        let packet = call.decoded_delta()?;
        assert_eq!(receiver.apply(&packet)?, 0);
        assert_eq!(
            receiver.verify_checksum(&packet, mode)?,
            ChecksumStatus::Match {
                checksum: packet.checksum
            },
            "checksum at sequence {}",
            packet.sequence,
        );
        assert_eq!(describe_state(&receiver), describe_state(&current));
        let game = current.game_key().expect("expected game view");
        assert_eq!(
            receiver.property(game, "CombatView"),
            current.property(game, "CombatView")
        );
        if current.sequence() == 7 {
            assert!(
                packet.new_objects.is_empty() && packet.updates.is_empty(),
                "unchanged snapshot generated changes: {:?}",
                packet.updates
            );
        }
        result.append(frame.time_ms, &Event::Gui(call).replay_payload()?);
        previous = current;
        packet_count += 1;
    }
    result.finish()?;
    assert_eq!(packet_count, 7);
    println!("Rust derived {packet_count} state packets from full match snapshots.");
    Ok(())
}

fn rebuild_deltas(input: &str, output: &str, native_update: bool) -> io::Result<()> {
    let reader = ReplayReader::open(input)?;
    let mut result = ReplayRecorder::new(File::create(output)?, &reader.header)?;
    let mut rebuilt = 0;
    let mut latest_time = 0;
    let mut state = None;
    for frame in reader {
        latest_time = frame.time_ms;
        match Event::decode_payload(&frame.payload)? {
            Event::Gui(call) if call.method == "applyDelta" => {
                let delta = call.decoded_delta()?;
                if native_update {
                    let state = state
                        .as_mut()
                        .ok_or_else(|| io::Error::other("missing initial game view"))?;
                    assert_eq!(DeltaState::apply(state, &delta)?, 0);
                }
                let call = GuiEvent::with_delta(call.id, &delta)?;
                result.append(frame.time_ms, &Event::Gui(call).replay_payload()?);
                rebuilt += 1;
            }
            Event::Gui(call) if native_update && call.method == "setGameView" => {
                state = Some(DeltaState::from_snapshot(call.game_snapshot()?)?);
                result.append(frame.time_ms, &frame.payload);
            }
            _ => result.append(frame.time_ms, &frame.payload),
        }
    }
    assert!(rebuilt > 0, "no deltas in the recording");
    if let Some(mut state) = state {
        let call = author_delta(&mut state)?;
        result.append(latest_time, &Event::Gui(call).replay_payload()?);
    }
    result.finish()?;
    println!("Rust rebuilt {rebuilt} deltas, including their bundled event streams.");
    Ok(())
}

fn author_delta(state: &mut DeltaState) -> io::Result<GuiEvent> {
    fn update(key: DeltaKey, properties: Vec<(&str, Value)>) -> io::Result<DecodedUpdate> {
        Ok(DecodedUpdate {
            key: key.to_wire()?,
            properties: properties
                .into_iter()
                .map(|(name, value)| (name.to_owned(), Some(Arc::new(value))))
                .collect(),
        })
    }

    let game = state.game_key().expect("expected an initialized game");
    let player = members(state, game, "Players")[0];
    let DeltaKey::Player(owner) = player else {
        return Err(io::Error::other("expected a player in the game view"));
    };
    let card = DeltaKey::Card(NATIVE_CARD_ID);
    let card_state = DeltaKey::CardState {
        card: NATIVE_CARD_ID,
        ordinal: 0,
    };
    let mut battlefield = Vec::new();
    for member in members(state, player, "Battlefield")
        .iter()
        .copied()
        .chain([card])
    {
        let DeltaKey::Card(id) = member else {
            return Err(io::Error::other("expected a battlefield card"));
        };
        battlefield.push(Some(Arc::new(Value::Integer(id))));
    }
    let mut delta = DecodedDelta {
        sequence: state.sequence() + 1,
        checksum: 0,
        checksum_properties: Some(Vec::new()),
        new_objects: vec![
            update(
                card,
                vec![
                    ("Name", Value::Text("Native fixture".into())),
                    ("CurrentState", Value::Integer(0)),
                    ("Owner", Value::Integer(owner)),
                    ("Controller", Value::Integer(owner)),
                ],
            )?,
            update(
                card_state,
                vec![
                    ("Name", Value::Text("Native fixture".into())),
                    ("Power", Value::Integer(4)),
                    ("Toughness", Value::Integer(5)),
                ],
            )?,
        ],
        updates: vec![
            update(
                player,
                vec![
                    ("Life", Value::Integer(11)),
                    ("Battlefield", Value::List(battlefield)),
                ],
            )?,
            update(
                game,
                vec![("Turn", Value::Integer(number(state, game, "Turn") + 1))],
            )?,
        ],
        events: None,
    };
    assert_eq!(state.apply(&delta)?, 0);
    delta.checksum = state.stable_checksum()?;
    GuiEvent::with_delta(NATIVE_UPDATE_ID, &delta)
}

fn replay_state(path: &str, checksums: &str) -> io::Result<()> {
    let mut state = None;
    let mut applied = 0;
    for frame in ReplayReader::open(path)? {
        let Event::Gui(call) = Event::decode_payload(&frame.payload)? else {
            continue;
        };
        match call.method.as_str() {
            "setGameView" => state = Some(DeltaState::from_snapshot(call.game_snapshot()?)?),
            "applyDelta" => {
                let state = state
                    .as_mut()
                    .ok_or_else(|| io::Error::other("missing initial game view"))?;
                let packet = call.decoded_delta()?;
                let events = packet.event_classes()?;
                assert_eq!(
                    state.apply(&packet)?,
                    0,
                    "skipped an object in the Java recording"
                );
                println!(
                    "STATE {}|{}|{}",
                    packet.sequence,
                    describe_state(state),
                    events.join(",")
                );
                verify_checksums(state, &packet, checksums, applied)?;
                applied += 1;
            }
            _ => {}
        }
    }
    assert!(applied > 0, "no deltas in the recording");
    Ok(())
}

fn verify_checksums(
    state: &DeltaState,
    packet: &DecodedDelta,
    cases: &str,
    index: usize,
) -> io::Result<()> {
    let prefix = format!("CHECKSUM {index}|");
    for row in cases.lines().filter_map(|line| line.strip_prefix(&prefix)) {
        let (selection, expected) = row.split_once('|').expect("expected reference checksum");
        let checksum = expected.parse().expect("expected signed checksum");
        let (mode, properties) = if selection == "stable" {
            (ChecksumMode::Stable, Vec::new())
        } else {
            let ordinals = selection
                .split(',')
                .filter(|part| !part.is_empty())
                .map(|part| part.parse().expect("expected a property ordinal"))
                .collect();
            (ChecksumMode::Sampled, ordinals)
        };
        let packet = DecodedDelta {
            sequence: packet.sequence,
            checksum,
            checksum_properties: Some(properties),
            new_objects: Vec::new(),
            updates: Vec::new(),
            events: None,
        };
        let actual = match state.verify_checksum(&packet, mode)? {
            ChecksumStatus::Match { checksum } => checksum,
            ChecksumStatus::Mismatch { actual, .. } => actual,
            ChecksumStatus::NotSent => unreachable!("reference checksum was supplied"),
        };
        println!("{prefix}{selection}|{actual}");
    }
    Ok(())
}

fn data<'a>(state: &'a DeltaState, key: DeltaKey, name: &str) -> Option<&'a Value> {
    match state.property(key, name) {
        Some(StateProperty::Data(data)) => Some(data),
        _ => None,
    }
}

fn number(state: &DeltaState, key: DeltaKey, name: &str) -> i32 {
    match data(state, key, name) {
        Some(Value::Integer(number)) => *number,
        _ => 0,
    }
}

fn enum_name(state: &DeltaState, key: DeltaKey, name: &str) -> String {
    match data(state, key, name) {
        Some(Value::Enum(value)) => value.name.to_string(),
        _ => "-".into(),
    }
}

fn members<'a>(state: &'a DeltaState, key: DeltaKey, name: &str) -> &'a [DeltaKey] {
    match state.property(key, name) {
        Some(StateProperty::Collection(members)) => members,
        _ => &[],
    }
}

fn describe_card(state: &DeltaState, key: DeltaKey) -> String {
    let DeltaKey::Card(id) = key else {
        panic!("expected a card in the zone")
    };
    let name = match data(state, key, "Name") {
        Some(Value::Text(name)) => name.to_string(),
        _ => String::new(),
    };
    let tapped = matches!(data(state, key, "Tapped"), Some(Value::Boolean(true)));
    let zone = enum_name(state, key, "Zone");
    let controller = match state.property(key, "Controller") {
        Some(StateProperty::Reference(DeltaKey::Player(id))) => *id,
        _ => -1,
    };
    let (power, toughness) = match state.property(key, "CurrentState") {
        Some(StateProperty::Reference(key)) => (
            number(state, *key, "Power"),
            number(state, *key, "Toughness"),
        ),
        _ => (0, 0),
    };
    format!("{id}:{name}:{tapped}:{zone}:{controller}:{power}/{toughness}")
}

fn describe_state(state: &DeltaState) -> String {
    let game = state.game_key().expect("expected the game view key");
    let turn = number(state, game, "Turn");
    let phase = enum_name(state, game, "Phase");
    let mut stack = Vec::new();
    for member in members(state, game, "Stack") {
        let DeltaKey::StackItem(id) = member else {
            panic!("expected a stack item")
        };
        stack.push(id.to_string());
    }
    let mut players = Vec::new();
    for &player in members(state, game, "Players") {
        let DeltaKey::Player(id) = player else {
            panic!("expected a player")
        };
        let life = number(state, player, "Life");
        let zones: Vec<_> = ["Hand", "Battlefield", "Graveyard"]
            .into_iter()
            .map(|zone| {
                let cards: Vec<_> = members(state, player, zone)
                    .iter()
                    .map(|&card| describe_card(state, card))
                    .collect();
                format!("{zone}={}", cards.join(","))
            })
            .collect();
        players.push(format!("{id}[{life}:{}]", zones.join("/")));
    }
    format!("{turn}|{phase}|{}|{}", stack.join(","), players.join(";"))
}
