use forge_native::netplay::{
    Event,
    gui::{
        GuiEvent,
        views::{
            HostView, ReceivedGui, ReceivedViews, ViewArg, ViewKey, ViewTracker, read_gui_views,
        },
    },
    object_stream::{TrackedView, Value},
    read_wire,
};
use std::sync::Arc;

fn send(
    method: &str,
    host: &ViewTracker<String>,
    argument: ViewArg<&HostView>,
    client: &ViewTracker<String>,
) -> ReceivedGui<String> {
    let event = GuiEvent::with_view_refs(0, method, host, Some(0), argument)
        .unwrap()
        .unwrap();
    let mut wire = Vec::new();
    Event::Gui(event).write_wire(&mut wire).unwrap();
    read_gui_views(&mut wire.as_slice(), 1024 * 1024, client)
        .unwrap()
        .unwrap()
}

fn deferred_card(in_list: bool) {
    let host = ViewTracker::default();
    let key = ViewKey::Card(7);
    let mut source = HostView::new(key);
    source.register_consumer(0);
    let mut client = ViewTracker::default();
    client.put(key, Arc::new("earlier view".to_owned()));
    let (method, argument) = if in_list {
        ("showRevealedCards", ViewArg::List(vec![&source]))
    } else {
        ("setCard", ViewArg::Single(&source))
    };
    let received = send(method, &host, argument, &client);
    assert_eq!(received.method, method);
    assert!(matches!(received.argument, ReceivedViews::Deferred(_)));
    let replacement = Arc::new("replacement".to_owned());
    client.put(key, Arc::clone(&replacement));
    match received.argument.resolve(&client).unwrap() {
        ViewArg::Single(Some(view)) if !in_list => assert!(Arc::ptr_eq(&view, &replacement)),
        ViewArg::List(views) if in_list => {
            assert_eq!(views.len(), 1);
            assert!(Arc::ptr_eq(views[0].as_ref().unwrap(), &replacement));
        }
        _ => panic!("unexpected resolved GUI argument"),
    }
}

#[test]
fn resolveAHostMessagesCardAfterTheDeltasSentBeforeIt() {
    deferred_card(false);
}

#[test]
fn resolveACardInAListAfterEarlierDeltas() {
    deferred_card(true);
}

#[test]
fn resolveAHostMessageWithoutACardWhenTheClientReadsIt() {
    let host = ViewTracker::default();
    let key = ViewKey::Player(1);
    let sender = HostView::new(key);
    let mut client = ViewTracker::default();
    let player = Arc::new("player at receive time".to_owned());
    client.put(key, Arc::clone(&player));
    let received = send("showManaPool", &host, ViewArg::Single(&sender), &client);
    assert!(matches!(received.argument, ReceivedViews::Immediate(_)));
    client.put(key, Arc::new("new view".to_owned()));
    let ViewArg::Single(Some(resolved)) = received.argument.resolve(&client).unwrap() else {
        panic!("expected player")
    };
    assert!(Arc::ptr_eq(&resolved, &player));
}

fn receive_full(
    event: GuiEvent,
    client: &mut ViewTracker<TrackedView>,
) -> ReceivedGui<TrackedView> {
    let mut wire = Vec::new();
    Event::Gui(event).write_wire(&mut wire).unwrap();
    let Event::Gui(event) = read_wire(&mut wire.as_slice(), wire.len())
        .unwrap()
        .unwrap()
    else {
        panic!("expected a GUI event");
    };
    event.receive_views(client).unwrap()
}

#[test]
fn sendACardTheClientWasNeverSentInFull() {
    let mut host = ViewTracker::default();
    let mut client = ViewTracker::default();
    let key = ViewKey::Card(7);
    let card = Arc::new(TrackedView::card(
        7,
        "Fixture card".into(),
        Some("fixture-image".into()),
    ));
    host.put(key, Arc::clone(&card));
    let sender = HostView::new(key);
    let event =
        GuiEvent::with_views(0, "setCard", &host, Some(0), ViewArg::Single(&sender)).unwrap();
    let received = receive_full(event, &mut client);
    let ReceivedViews::Immediate(ViewArg::Single(Some(view))) = received.argument else {
        panic!("expected the unseen card inline");
    };
    assert_eq!(*view, *card);
    assert_eq!(view.name(), Some(&"Fixture card".into()));
    assert!(
        matches!(view.card_state().unwrap().fields.property("ImageKey"),
        Some(Value::Text(image)) if image == &"fixture-image".into())
    );
    assert!(client.get(key).is_none());
}

#[test]
fn sendTheViewsThatFillTheClientTrackerInFull() {
    let mut host = ViewTracker::default();
    let mut client = ViewTracker::default();
    let key = ViewKey::Player(1);
    let player = Arc::new(TrackedView::player(1, "Alice".into()));
    host.put(key, Arc::clone(&player));
    let sender = HostView::new(key);
    let event =
        GuiEvent::with_views(0, "openView", &host, Some(0), ViewArg::List(vec![&sender])).unwrap();
    let received = receive_full(event, &mut client);
    let ReceivedViews::Immediate(ViewArg::List(views)) = received.argument else {
        panic!("expected the player collection inline");
    };
    assert_eq!(views, vec![Some(player)]);
    let stored = client.get(key).unwrap();
    assert_eq!(stored.name(), Some(&"Alice".into()));
    assert!(Arc::ptr_eq(views[0].as_ref().unwrap(), &stored));

    let event =
        GuiEvent::with_views(1, "showManaPool", &host, Some(0), ViewArg::Single(&sender)).unwrap();
    let received = receive_full(event, &mut client);
    let ReceivedViews::Immediate(ViewArg::Single(Some(view))) = received.argument else {
        panic!("expected the compact player update to resolve");
    };
    assert!(Arc::ptr_eq(&view, &stored));
}

fn card(name: &str) -> Arc<forge_native::netplay::card_events::CardView> {
    Arc::new(forge_native::netplay::card_events::CardView {
        id: 7,
        name: Some(name.into()),
        image_key: None,
    })
}

fn send_in_event(
    view: &Arc<forge_native::netplay::card_events::CardView>,
    host: &ViewTracker<forge_native::netplay::card_events::CardView>,
    client: &ViewTracker<forge_native::netplay::card_events::CardView>,
) -> Arc<forge_native::netplay::card_events::CardView> {
    use forge_native::netplay::card_events::{CardEvent, Change};
    let sent = CardEvent {
        change: Change::Tapped(true),
        card: Some(Arc::clone(view)),
    };
    let received = sent.wrap(host).unwrap().resolve(client).unwrap();
    assert_eq!(received.change, Change::Tapped(true));
    received.card.unwrap()
}

#[test]
fn showAnEventsCardByNameWhenTheClientDoesNotHaveIt() {
    let source = card("Lightning Bolt");
    let mut host = ViewTracker::default();
    host.put(ViewKey::Card(7), Arc::clone(&source));
    let detached = send_in_event(&source, &host, &ViewTracker::default());
    assert_eq!(detached.name, Some("Lightning Bolt".into()));
}

#[test]
fn keepAnEventsOwnCardWhenTheHostHasSinceReplacedIt() {
    let source = card("Delver of Secrets");
    let mut host = ViewTracker::default();
    let mut client = ViewTracker::default();
    host.put(ViewKey::Card(7), card("Insectile Aberration"));
    client.put(ViewKey::Card(7), card("Insectile Aberration"));
    assert_eq!(
        send_in_event(&source, &host, &client).name,
        Some("Delver of Secrets".into())
    );
}
