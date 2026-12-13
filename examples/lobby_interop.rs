use forge_native::netplay::{
    Event,
    lobby::{AiOption, ConnectionId, HostSlot, SlotType, Update},
    read_wire,
    text::{DEFAULT_MAX_UNITS, for_log},
};
use std::io::{self, BufReader, BufWriter, Write};

fn describe(update: &Update) -> String {
    let settings = &update.settings;
    let slot = match update.slot_type {
        Some(SlotType::Local) => "LOCAL",
        Some(SlotType::Ai) => "AI",
        Some(SlotType::Open) => "OPEN",
        Some(SlotType::Remote) => "REMOTE",
        None => "null",
    };
    let options = update.ai_options.as_ref().map(|options| {
        let options: Vec<_> = options
            .iter()
            .map(|option| match option {
                AiOption::HybridSimulation => "USE_HYBRID_SIMULATION",
                AiOption::FullSimulation => "USE_FULL_SIMULATION",
            })
            .collect();
        format!("[{}]", options.join(", "))
    });
    let text = |value: &Option<_>| {
        value
            .as_ref()
            .map(ToString::to_string)
            .unwrap_or_else(|| "null".into())
    };
    let boolean =
        |value: Option<bool>| value.map_or_else(|| "null".into(), |value| value.to_string());
    [
        slot.into(),
        options.unwrap_or_else(|| "null".into()),
        text(&update.ai_profile),
        text(&for_log(settings.name.as_ref(), DEFAULT_MAX_UNITS)),
        settings.avatar.unwrap_or(-1).to_string(),
        settings.sleeve.unwrap_or(-1).to_string(),
        settings.team.unwrap_or(-1).to_string(),
        boolean(settings.ready),
        boolean(settings.dev_mode),
        boolean(settings.archenemy),
        text(&settings.avatar_vanguard),
        text(&settings.deck_name),
        text(&settings.planar_deck_name),
        text(&settings.scheme_deck_name),
    ]
    .join("|")
}

fn main() -> io::Result<()> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let [input, output] = args.as_slice() else {
        return Err(io::Error::other(
            "expected Java input and Rust output paths",
        ));
    };
    let mut input = BufReader::new(std::fs::File::open(input)?);
    let mut output = BufWriter::new(std::fs::File::create(output)?);
    let peer = ConnectionId(5);
    for _ in 0..7 {
        let event = read_wire(&mut input, 16 * 1024 * 1024)?
            .ok_or_else(|| io::Error::other("missing lobby update"))?;
        let Event::LobbyUpdate(update) = &event else {
            return Err(io::Error::other("unexpected lobby frame"));
        };
        println!("wire|{}", describe(update));
        event.write_wire(&mut output)?;
        let mut slot = HostSlot::new(
            Update {
                slot_type: Some(SlotType::Remote),
                ..Default::default()
            },
            Some(peer),
        );
        let applied = slot
            .apply_remote_update(peer, (**update).clone(), 8)
            .map_err(io::Error::other)?;
        let authorized = Update {
            settings: slot.state().settings.clone(),
            ..Default::default()
        };
        println!(
            "remote|{}|{}",
            applied.cleared_server_fields,
            describe(&authorized)
        );
        Event::LobbyUpdate(Box::new(authorized)).write_wire(&mut output)?;
    }
    let deck_error = read_wire(&mut input, 16 * 1024 * 1024).unwrap_err();
    assert_eq!(deck_error.kind(), io::ErrorKind::Unsupported);
    assert!(read_wire(&mut input, 16 * 1024 * 1024)?.is_none());
    output.flush()
}
