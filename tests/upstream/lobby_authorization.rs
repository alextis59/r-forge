use forge_native::netplay::lobby::{SlotSettings, SlotType, Update};

#[test]
fn testClearsOnlyServerOwnedFields() {
    let settings = SlotSettings {
        name: Some("Mallory".into()),
        avatar: Some(3),
        sleeve: Some(4),
        team: Some(1),
        archenemy: Some(true),
        dev_mode: Some(true),
        ..Default::default()
    };
    let mut untrusted = Update {
        settings: settings.clone(),
        slot_type: Some(SlotType::Open),
        ai_options: Some(Default::default()),
        ai_profile: Some("ai-profile".into()),
    };

    assert!(untrusted.clear_server_owned_fields());
    assert_eq!(untrusted.slot_type, None);
    assert_eq!(untrusted.ai_options, None);
    assert_eq!(untrusted.ai_profile, None);
    assert_eq!(untrusted.settings, settings);
    assert!(!untrusted.clear_server_owned_fields());

    let mut ready_update = Update {
        settings: SlotSettings {
            ready: Some(true),
            ..Default::default()
        },
        ..Default::default()
    };
    assert!(!ready_update.clear_server_owned_fields());
    assert_eq!(ready_update.settings.ready, Some(true));
}
