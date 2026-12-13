use forge_native::netplay::{
    JavaString,
    text::{DEFAULT_MAX_UNITS, for_display, for_log},
};

#[test]
fn testNeutralisesRemoteText() {
    let log = |input: &str| {
        for_log(Some(&input.into()), DEFAULT_MAX_UNITS)
            .unwrap()
            .to_string()
    };
    let display = |input: &str| {
        for_display(Some(&input.into()), DEFAULT_MAX_UNITS)
            .unwrap()
            .to_string()
    };
    assert!(!log("hi\n21:04:11 [INFO ] Server: host granted admin to mallory").contains('\n'));
    assert_eq!(log("a\rb"), "a\\rb");
    assert_eq!(log("a\0b"), "a\\u0000b");
    assert_eq!(log("a\u{009b}b"), "a\\u009bb");

    assert_eq!(display("hi\nthere"), "hithere");
    assert_eq!(display("a\u{0007}b"), "ab");

    let clipped = for_log(Some(&JavaString::from("x".repeat(10_000).as_str())), 100)
        .unwrap()
        .to_string();
    assert!(clipped.len() < 200);
    assert!(clipped.ends_with("[truncated]"));

    assert_eq!(log("Alice: nice topdeck"), "Alice: nice topdeck");
    assert_eq!(display("Alice: nice topdeck"), "Alice: nice topdeck");
    assert_eq!(for_log(None, DEFAULT_MAX_UNITS), None);
}
