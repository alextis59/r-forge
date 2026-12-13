use forge_native::ability::{AbilityKey, AbilityMap};
#[test]
fn testFromStringWorksForAllKeys() {
    for &key in AbilityKey::ALL {
        assert_eq!(AbilityKey::parse(key.as_str()), Some(key));
    }
}
#[test]
fn testCopyingEmptyMapWorks() {
    let original = AbilityMap::new();
    let mut copy = original.clone();
    copy.insert(AbilityKey::Card, 1);
    assert!(original.is_empty());
}
