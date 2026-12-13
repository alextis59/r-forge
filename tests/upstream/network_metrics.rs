use forge_native::netplay::metrics::{MessageKind, WireByteTracker};

#[test]
fn testNetworkByteTrackerEnableDisable() {
    let tracker = WireByteTracker::default();
    assert!(tracker.enabled());

    tracker.record_bytes_sent(100, MessageKind::Delta);
    assert_eq!(tracker.stats().total_bytes, 100);

    tracker.set_enabled(false);
    assert!(!tracker.enabled());
    tracker.record_bytes_sent(200, MessageKind::Delta);
    assert_eq!(tracker.stats().total_bytes, 100);

    tracker.set_enabled(true);
    tracker.record_bytes_sent(300, MessageKind::Delta);
    assert_eq!(tracker.stats().total_bytes, 400);
}

use forge_native::netplay::gui::delta::{DeltaPacket, PropertyValue, ViewUpdate};

fn update(key: i32, properties: &[(&str, PropertyValue)]) -> ViewUpdate {
    ViewUpdate {
        key,
        properties: properties
            .iter()
            .map(|(name, value)| ((*name).into(), value.clone()))
            .collect(),
    }
}

fn delta(updates: Vec<ViewUpdate>, new_objects: Vec<ViewUpdate>) -> DeltaPacket {
    DeltaPacket {
        sequence: 1,
        checksum: 0,
        checksum_properties: None,
        updates,
        new_objects,
    }
}

#[test]
fn testDeltaSizeCalculationAccuracy() {
    use PropertyValue::{Integer, Text};
    let packet = delta(
        vec![
            update(1, &[("Name", Text("Test".into())), ("Power", Integer(3))]),
            update(
                2,
                &[
                    ("Life", Integer(20)),
                    ("Toughness", Integer(5)),
                    ("MaxHandSize", Integer(7)),
                ],
            ),
        ],
        vec![],
    );
    assert_eq!(packet.approximate_size(), 12 + (4 + 2 * 50) + (4 + 3 * 50));
}

#[test]
fn testDeltaSizeWithNewObjects() {
    use PropertyValue::{Boolean, Integer, Text};
    let packet = delta(
        vec![update(1, &[("Name", Text("Test".into()))])],
        vec![
            update(
                100,
                &[
                    ("Name", Text("Card1".into())),
                    ("Power", Integer(2)),
                    ("Toughness", Integer(3)),
                ],
            ),
            update(
                101,
                &[
                    ("Life", Integer(20)),
                    ("Toughness", Integer(0)),
                    ("MaxHandSize", Integer(7)),
                    ("IsAI", Boolean(false)),
                ],
            ),
        ],
    );
    assert_eq!(packet.approximate_size(), 12 + 54 + 154 + 204);
}

#[test]
fn testEmptyDeltaPacketSize() {
    assert_eq!(delta(vec![], vec![]).approximate_size(), 12);
}
