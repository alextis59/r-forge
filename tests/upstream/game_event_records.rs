use forge_native::netplay::{card_events::WrappedEvent, gui::GuiEvent, object_stream};
use std::{fmt::Write as _, fs};

const FIXTURES: &str = include_str!("../../fixtures/netplay/game-event-records.tsv");
const SCHEMA: &str = include_str!("../../resources/netplay/game-event-records.tsv");

#[test]
fn testAllGameEventFieldsAreSerializable() {
    let rows = std::env::var_os("FORGE_WIRE_EVENT_INPUT")
        .map(|path| fs::read_to_string(path).unwrap())
        .unwrap_or_else(|| FIXTURES.to_owned());
    let fixtures: Vec<_> = rows
        .lines()
        .map(|row| row.split_once('\t').expect("event class and payload"))
        .collect();
    assert!(fixtures.len() > 10);
    assert_eq!(
        fixtures.iter().map(|(class, _)| *class).collect::<Vec<_>>(),
        object_stream::game_event_classes().collect::<Vec<_>>()
    );
    let mut rebuilt = String::new();
    let mut batch = Vec::new();
    for ((class, hex), schema) in fixtures.into_iter().zip(SCHEMA.lines()) {
        let (_, fields) = schema.split_once('\t').expect("event class and fields");
        let names = fields
            .split_ascii_whitespace()
            .map(|field| field.split_once(':').unwrap().1)
            .collect::<Vec<_>>();
        let bytes = (0..hex.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
            .collect();
        let wire = WrappedEvent(bytes);
        let event = wire
            .decode_record()
            .unwrap_or_else(|e| panic!("{class}: {e}"));
        assert_eq!(event.class_name(), class);
        assert_eq!(event.field_names().collect::<Vec<_>>(), names, "{class}");
        for field in names {
            assert!(event.field(field).is_some(), "{class}.{field} was lost");
        }
        let encoded = WrappedEvent::from_record(event.clone()).unwrap();
        assert_eq!(encoded.0, wire.0, "{class} changed on the wire");
        assert_eq!(encoded.decode_record().unwrap(), event, "{class}");
        write!(&mut rebuilt, "{class}\t").unwrap();
        for &byte in &encoded.0 {
            write!(&mut rebuilt, "{byte:02x}").unwrap();
        }
        batch.push(encoded);
        rebuilt.push('\n');
    }
    let delta = GuiEvent::with_event_batch(1, batch)
        .unwrap()
        .decoded_delta()
        .unwrap();
    assert_eq!(
        delta
            .event_records()
            .map(|event| event.unwrap().class_name())
            .collect::<Vec<_>>(),
        object_stream::game_event_classes().collect::<Vec<_>>()
    );
    if let Some(path) = std::env::var_os("FORGE_WIRE_EVENT_OUTPUT") {
        fs::write(path, rebuilt).unwrap();
    }
}
