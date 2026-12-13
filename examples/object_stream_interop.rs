use forge_native::netplay::{
    Event,
    gui::{
        Arguments, GuiEvent, InlineArguments,
        views::{HostView, ReceivedViews, ViewArg, ViewKey, ViewTracker},
    },
    object_stream::{Object, Value, decode, encode},
    read_wire,
};
use std::{env, fs, io, path::Path, sync::Arc, time::Instant};

fn object(value: Value) -> Object {
    Some(Arc::new(value))
}

fn text(value: &str) -> Object {
    object(Value::Text(value.into()))
}

fn shared_graph() -> Object {
    let map = object(Value::Map(vec![
        (text("text"), text("hello")),
        (
            text("list"),
            object(Value::List(
                (1..=3).map(|value| object(Value::Integer(value))).collect(),
            )),
        ),
    ]));
    let list = object(Value::List(vec![
        text("label"),
        object(Value::Boolean(true)),
        object(Value::Long(-8)),
        None,
    ]));
    object(Value::Array(vec![
        map,
        list.clone(),
        list.clone(),
        object(Value::Integers(vec![i32::MIN, 2])),
        object(Value::Bytes(vec![0, 42, 255])),
        object(Value::Long(i64::MAX)),
        object(Value::Array(vec![text("child"), list])),
    ]))
}

fn confirm_arguments() -> Vec<Object> {
    let prompt = text("confirm");
    vec![
        None,
        prompt.clone(),
        text("Choose one"),
        object(Value::Boolean(true)),
        object(Value::List(vec![text("Alpha"), prompt, text("Omega")])),
    ]
}

fn same_object(left: &Object, right: &Object) -> bool {
    left.as_ref()
        .zip(right.as_ref())
        .is_some_and(|(left, right)| Arc::ptr_eq(left, right))
}

fn verify_shared(graph: &Object, expected: &Object) {
    assert_eq!(graph, expected);
    let Some(Value::Array(values)) = graph.as_deref() else {
        unreachable!("shared fixture contains an outer object array")
    };
    let Some(Value::Array(nested)) = values[6].as_deref() else {
        unreachable!("shared fixture contains a second object array")
    };
    assert!(same_object(&values[1], &values[2]));
    assert!(same_object(&values[1], &nested[1]));
}

fn verify_arguments(args: &[Object]) {
    assert_eq!(args, &confirm_arguments());
    let Some(Value::List(choices)) = args[4].as_deref() else {
        unreachable!("confirm choices are a list")
    };
    assert!(same_object(&args[1], &choices[1]));
}

fn read_gui(path: &Path) -> io::Result<GuiEvent> {
    let frame = fs::read(path)?;
    let Some(Event::Gui(event)) = read_wire(&mut frame.as_slice(), frame.len())? else {
        return Err(io::Error::other("expected a Java GUI event"));
    };
    Ok(event)
}

fn write_gui(path: &Path, event: GuiEvent) -> io::Result<()> {
    Event::Gui(event).write_wire(&mut fs::File::create(path)?)
}

fn round_trip_views(input: &Path, output: &Path) -> io::Result<()> {
    let mut client = ViewTracker::default();
    let mut host = ViewTracker::default();
    let card = read_gui(&input.join("full-card.wire"))?.receive_views(&mut client)?;
    assert_eq!(card.method, "setCard");
    let ReceivedViews::Immediate(ViewArg::Single(Some(view))) = card.argument else {
        return Err(io::Error::other("expected a new card view"));
    };
    let key = view.key();
    assert_eq!(key, ViewKey::Card(7));
    assert_eq!(view.name(), Some(&"Fixture card".into()));
    assert!(
        matches!(view.card_state().unwrap().fields.property("ImageKey"),
        Some(Value::Text(image)) if image == &"fixture-image".into())
    );
    assert!(client.get(key).is_none());
    host.put(key, view);
    let sender = HostView::new(key);
    let round_trip =
        GuiEvent::with_views(card.id, "setCard", &host, Some(0), ViewArg::Single(&sender))?;
    write_gui(&output.join("full-card.wire"), round_trip)?;

    let players = read_gui(&input.join("full-players.wire"))?.receive_views(&mut client)?;
    assert_eq!(players.method, "openView");
    let ReceivedViews::Immediate(ViewArg::List(views)) = players.argument else {
        return Err(io::Error::other("expected full player views"));
    };
    let mut senders = Vec::new();
    assert_eq!(views.len(), 2);
    for (view, (id, name)) in views
        .into_iter()
        .zip([(1, "Fixture player"), (2, "Second player")])
    {
        let view = view.ok_or_else(|| io::Error::other("missing player view"))?;
        let key = ViewKey::Player(id);
        assert_eq!(view.key(), key);
        assert_eq!(view.name(), Some(&name.into()));
        assert!(Arc::ptr_eq(&view, &client.get(key).unwrap()));
        host.put(key, view);
        senders.push(HostView::new(key));
    }
    let round_trip = GuiEvent::with_views(
        players.id,
        "openView",
        &host,
        Some(0),
        ViewArg::List(senders.iter().collect()),
    )?;
    write_gui(&output.join("full-players.wire"), round_trip)?;
    println!("Rust decoded the Java card state and installed both full player views.");
    Ok(())
}

fn round_trip_files(input: &Path, output: &Path) -> io::Result<()> {
    fs::create_dir_all(output)?;
    let graph = decode(&fs::read(input.join("shared.stream"))?)?;
    verify_shared(&graph, &shared_graph());
    fs::write(output.join("shared.stream"), encode(&graph)?)?;

    let counters = decode(&fs::read(input.join("counters.stream"))?)?;
    let Some(Value::Multiset(entries)) = counters.as_deref() else {
        return Err(io::Error::other("expected Java counter multiset"));
    };
    assert_eq!(
        entries.iter().map(|(_, count)| *count).collect::<Vec<_>>(),
        [2, 1, 3]
    );
    fs::write(output.join("counters.stream"), encode(&counters)?)?;

    let keywords = decode(&fs::read(input.join("keywords.stream"))?)?;
    let Some(Value::Record(collection)) = keywords.as_deref() else {
        return Err(io::Error::other("expected Java keyword collection"));
    };
    let groups = collection.keyword_groups()?;
    assert_eq!(groups.len(), 2);
    for (key, values) in groups {
        let (
            Some(Value::Enum(key)),
            Some(
                Value::Set {
                    ordered: true,
                    entries,
                }
                | Value::CompactSet {
                    ordered: true,
                    entries,
                },
            ),
        ) = (key.as_deref(), values.as_deref())
        else {
            return Err(io::Error::other("expected a Java keyword group"));
        };
        let names = match key.name.to_string().as_str() {
            "FLYING" => &["first", "second"][..],
            "VIGILANCE" => &["other"][..],
            _ => return Err(io::Error::other("unexpected keyword group")),
        };
        assert_eq!(entries.len(), names.len());
        for (entry, name) in entries.iter().zip(names) {
            assert!(matches!(entry.as_deref(), Some(Value::Record(record))
                if matches!(record.field("original"), Some(Value::Text(text)) if text == &(*name).into())));
        }
    }
    fs::write(output.join("keywords.stream"), encode(&keywords)?)?;

    let cycle = decode(&fs::read(input.join("cyclic.stream"))?)?;
    let Some(Value::List(list)) = cycle.as_deref() else {
        return Err(io::Error::other("expected a circular list"));
    };
    let [link] = list.as_slice() else {
        return Err(io::Error::other(
            "expected a single object in the circular list",
        ));
    };
    let Some(Value::Reference(reference)) = link.as_deref() else {
        return Err(io::Error::other("expected a circular reference"));
    };
    assert!(same_object(&cycle, &reference.target()));
    let reference = reference.clone();
    fs::write(output.join("cyclic.stream"), encode(&cycle)?)?;
    drop(cycle);
    assert!(reference.target().is_none());

    for (name, deferred) in [("inline.wire", false), ("deferred.wire", true)] {
        let event = read_gui(&input.join(name))?;
        assert_eq!(event.method, "confirm");
        assert_eq!(matches!(event.arguments, Arguments::Deferred(_)), deferred);
        let args = event.object_arguments()?;
        verify_arguments(&args);
        let arguments = if deferred {
            Arguments::Deferred(encode(&object(Value::Array(args)))?)
        } else {
            Arguments::Inline(InlineArguments::from_objects(&args)?)
        };
        write_gui(&output.join(name), GuiEvent { arguments, ..event })?;
    }
    println!(
        "Rust decoded the Java object graphs and both GUI envelopes with shared and cyclic references."
    );
    round_trip_views(input, output)
}

fn bench() -> io::Result<()> {
    let input = shared_graph();
    for round in -2..7 {
        let start = Instant::now();
        for _ in 0..1000 {
            verify_shared(&decode(&encode(&input)?)?, &input);
        }
        let elapsed = start.elapsed().as_nanos();
        if round >= 0 {
            println!("BENCH {elapsed}");
        }
    }
    Ok(())
}

fn main() -> io::Result<()> {
    let args: Vec<_> = env::args_os().skip(1).collect();
    match args.as_slice() {
        [arg] if arg == "--bench" => bench(),
        [input, output] => round_trip_files(Path::new(input), Path::new(output)),
        _ => Err(io::Error::other("expected input and output directories")),
    }
}
