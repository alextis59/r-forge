//! Ports of Forge's stream-level acceptance and rejection tests.
use forge_native::netplay::object_stream::{Object, Value, decode, encode};
use std::{io::ErrorKind, sync::Arc};

#[test]
fn testAllowedTrafficStillRoundTrips() {
    let object = |value| Some(Arc::new(value));
    let text = |value: &str| object(Value::Text(value.into()));
    let original = object(Value::Map(vec![
        (text("text"), text("hello")),
        (
            text("list"),
            object(Value::List(
                (1..=3).map(|value| object(Value::Integer(value))).collect(),
            )),
        ),
    ]));
    let java = include_bytes!("../../fixtures/netplay/objects/allowed.stream");
    assert_eq!(decode(java).unwrap(), original);
    assert_eq!(decode(&encode(&original).unwrap()).unwrap(), original);
}

#[test]
fn testRejectsAClassNestedInsideAllowedCollections() {
    let bytes = include_bytes!("../../fixtures/netplay/objects/nested-file.stream");
    let error = decode(bytes).unwrap_err();
    assert_eq!(error.kind(), ErrorKind::InvalidData);
    assert!(error.to_string().contains("java.io.File"));
}

#[test]
fn testRejectsDynamicProxies() {
    let bytes = include_bytes!("../../fixtures/netplay/objects/proxy.stream");
    let error = decode(bytes).unwrap_err();
    assert_eq!(error.kind(), ErrorKind::InvalidData);
    assert!(error.to_string().contains("proxy"));
}

#[test]
fn testRejectsResourceExhaustingFrames() {
    let bytes = include_bytes!("../../fixtures/netplay/objects/depth.stream");
    let error = decode(bytes).unwrap_err();
    assert_eq!(error.kind(), ErrorKind::InvalidData);
    assert!(error.to_string().contains("depth limit"));

    let sample: Object = Some(Arc::new(Value::Integers(vec![1, 2, 3, 4])));
    let mut bytes = encode(&sample).unwrap();
    assert_eq!(decode(&bytes).unwrap(), sample);
    let length_at = bytes.len() - 5 * size_of::<i32>();
    let excessive = (1_u32 << 20) + 1;
    bytes[length_at..length_at + 4].copy_from_slice(&excessive.to_be_bytes());
    let error = decode(&bytes).unwrap_err();
    assert_eq!(error.kind(), ErrorKind::InvalidData);
    assert!(error.to_string().contains("array length limit"));
}
