use forge_native::{
    netplay::{
        Event, JavaString,
        gui::Arguments,
        text::{DEFAULT_MAX_UNITS, for_log},
    },
    replay::ReplayReader,
};
use serde_json::{Value, json};
use std::io::{self, Write};

const USAGE: &str = "usage: forge-native --replay-info FILE.frp [--events] [--messages]";

pub fn run(args: &[String]) -> Result<(), String> {
    let (path, flags) = args.split_first().ok_or(USAGE)?;
    let (mut events, mut messages) = (false, false);
    for flag in flags {
        match flag.as_str() {
            "--events" if !events => events = true,
            "--messages" if !messages => messages = true,
            _ => return Err(USAGE.into()),
        }
    }

    let mut read = ReplayReader::open(path).map_err(|error| format!("{path}: {error}"))?;
    let mut out = io::stdout().lock();
    let mut frames = 0u64;
    let mut last_time_ms = None;
    for frame in read.by_ref() {
        frames += 1;
        last_time_ms = Some(frame.time_ms);
        if !events && !messages {
            continue;
        }
        let mut row = json!({"frame": frames, "timeMs": frame.time_ms});
        match Event::decode_payload(&frame.payload) {
            Ok(event) => {
                row["event"] = event.class_name().into();
                let text = if messages { event_text(&event) } else { None };
                if !events && text.is_none() {
                    continue;
                }
                if let Some(text) = text {
                    row["text"] = text;
                }
                if let Event::LobbySnapshot(snapshot) = &event {
                    row["lobbySeat"] = json!(snapshot.seat());
                }
                if let Event::Gui(call) = event {
                    if call.method == "setGameView"
                        && let Ok(snapshot) = call.game_snapshot()
                    {
                        row["gameView"] = json!({
                            "sequence": snapshot.sequence,
                            "gameId": snapshot.view().map(|view| view.id),
                            "title": for_log(snapshot.title(), DEFAULT_MAX_UNITS)
                                .map(|title| title.to_string()),
                            "gameType": snapshot.game_type().map(ToString::to_string),
                            "turn": snapshot.turn(),
                            "phase": snapshot.phase().map(ToString::to_string),
                            "players": snapshot.players().ok().map(<[_]>::len),
                        });
                    }
                    if call.method == "applyDelta"
                        && let Ok(packet) = call.decoded_delta()
                    {
                        row["delta"] = json!({
                            "sequence": packet.sequence,
                            "checksum": packet.checksum,
                            "checksumProperties": packet.checksum_properties,
                            "changedObjects": packet.updates.len(),
                            "newObjects": packet.new_objects.len(),
                            "approximateStateBytes": packet.approximate_size(),
                            "eventCount": packet.events.as_ref().map_or(0, Vec::len),
                        });
                        if let Ok(classes) = packet.event_classes()
                            && !classes.is_empty()
                        {
                            row["delta"]["eventClasses"] = classes.into();
                        }
                    }
                    row["method"] = call.method.into();
                    match call.arguments {
                        Arguments::Inline(args) => row["argumentCount"] = args.len().into(),
                        Arguments::Deferred(_) => row["deferredArguments"] = true.into(),
                    }
                }
            }
            Err(error) => row["decodeError"] = error.to_string().into(),
        }
        write_row(&mut out, &row).map_err(|error| error.to_string())?;
    }
    write_row(
        &mut out,
        &json!({
            "title": read.header.title.to_string(),
            "forgeVersion": read.header.version.to_string(),
            "startMillis": read.header.start_millis,
            "frames": frames,
            "lastFrameMs": last_time_ms,
        }),
    )
    .map_err(|error| error.to_string())
}

fn event_text(event: &Event) -> Option<Value> {
    let safe = |text: &Option<JavaString>| {
        for_log(text.as_ref(), DEFAULT_MAX_UNITS).map(|value| value.to_string())
    };
    match event {
        Event::Message {
            message,
            source,
            kind,
        } => Some(json!({
            "message": safe(message), "source": safe(source), "kind": safe(kind)
        })),
        Event::Login {
            username, version, ..
        } => Some(json!({
            "username": safe(username), "version": safe(version)
        })),
        Event::Logout { username } => Some(json!({"username": safe(username)})),
        Event::LobbyUpdate(update) if update.settings.name.is_some() => {
            Some(json!({"username": safe(&update.settings.name)}))
        }
        _ => None,
    }
}

fn write_row(out: &mut impl Write, row: &Value) -> io::Result<()> {
    let line = row.to_string();
    let mut from = 0;
    // Keep diagnostic rows and the summary safe to display in a terminal.
    // These are JSON escapes, so readers still get the original metadata.
    for (index, ch) in line.char_indices() {
        if matches!(ch, '\u{7f}'..='\u{9f}' | '\u{2028}' | '\u{2029}') {
            out.write_all(&line.as_bytes()[from..index])?;
            write!(out, "\\u{:04x}", u32::from(ch))?;
            from = index + ch.len_utf8();
        }
    }
    writeln!(out, "{}", &line[from..])
}
