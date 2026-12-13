use forge_native::{
    catalog::Catalog,
    deck::DeckList,
    duel::{AiPolicy, parse_card, prepare_deck_match},
    game::{Attack, Game, Phase, Player, Seat, card_identity::PlayerZone},
    netplay::{
        Event,
        client::{Client, Login, MatchNotice, MatchView, Notice, ReconnectState},
        gui::{
            Arguments, GuiEvent, InlineArguments,
            delta::{
                ChecksumMode, ChecksumStatus, CombatBand, DecodedDelta, DecodedUpdate, DeltaKey,
                StateProperty,
            },
        },
        lobby::ConnectionId,
        match_host::{HostedMatch, MatchInfo, MatchSession, SeatConnection},
        object_stream::{Object, Value},
        server::{Receive, Server},
    },
};
use std::{
    io,
    net::SocketAddr,
    sync::Arc,
    time::{Duration, Instant},
};

const SEED: u64 = 59;

fn policies() -> [AiPolicy; 2] {
    [AiPolicy::default(); 2]
}

fn match_fixture() -> (Game<'static>, MatchInfo) {
    let decks = [
        include_str!("../fixtures/cards/mountain.txt"),
        include_str!("../fixtures/cards/forest.txt"),
    ]
    .map(|script| {
        let land = parse_card(script).unwrap();
        DeckList::new(land.name, vec![land; 10])
    });
    let game = prepare_deck_match(decks, SEED, policies()).unwrap();
    let info = MatchInfo {
        id: 8,
        title: "Loopback match".into(),
        players: ["Local AI".into(), "Remote AI".into()],
        viewer: Seat::Two,
    };
    (game, info)
}

fn accept_login(server: &mut Server) -> ConnectionId {
    let (peer, _) = server.accept().unwrap().expect("client's TCP connection");
    assert!(
        matches!(server.receive(peer).unwrap(), Receive::Event(Event::Login { username: Some(name), .. }) if name == "Remote AI".into())
    );
    peer
}

fn client_for(address: SocketAddr, name: &str) -> Client {
    Client::connect(
        address,
        Login {
            username: name.into(),
            version: Some("2.0.16".into()),
            avatar: 0,
            sleeve: 0,
            mobile: false,
        },
    )
    .unwrap()
}

fn link() -> (Server, Client, ConnectionId, SocketAddr) {
    let mut server = Server::default();
    let address = server.start(SocketAddr::from(([127, 0, 0, 1], 0))).unwrap();
    let client = client_for(address, "Remote AI");
    let peer = accept_login(&mut server);
    (server, client, peer, address)
}

fn receive(client: &mut Client, view: &mut MatchView) -> MatchNotice {
    let call = next_call(client);
    view.receive(client, call, ChecksumMode::Sampled).unwrap()
}

fn next_call(client: &mut Client) -> GuiEvent {
    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        assert!(
            Instant::now() < deadline,
            "client did not receive a match update"
        );
        match client.poll() {
            Some(Notice::Received(Event::Gui(event))) => return event,
            Some(Notice::ConnectionClosed) => panic!("the match connection closed"),
            _ => {}
        }
    }
}

fn assert_delta(client: &mut Client, view: &mut MatchView, sequence: i64) {
    let update = receive(client, view);
    assert!(
        matches!(
            update,
            MatchNotice::Delta {
                skipped: 0,
                checksum: ChecksumStatus::Match { .. }
            }
        ),
        "expected matching delta {sequence}, received {update:?}"
    );
    assert_eq!(view.state().unwrap().sequence(), sequence);
}

#[test]
fn checksum_mismatch_requests_one_replacement_and_keeps_delta_sequence() {
    let (mut game, info) = match_fixture();
    let (mut server, mut client, peer, _) = link();
    let mut host =
        HostedMatch::start(&mut server, peer, &mut game, &info, policies(), SEED).unwrap();
    let mut view = MatchView::default();
    assert_eq!(receive(&mut client, &mut view), MatchNotice::Snapshot);
    assert_eq!(receive(&mut client, &mut view), MatchNotice::Opened);
    host.step(&mut server).unwrap();
    assert_delta(&mut client, &mut view, 1);

    let local_life = DeltaKey::Player(Seat::Two as i32);
    let corrupt = GuiEvent::with_delta(
        99,
        &DecodedDelta {
            sequence: -1,
            checksum: 0,
            checksum_properties: None,
            updates: vec![DecodedUpdate {
                key: local_life.to_wire().unwrap(),
                properties: vec![("Life".into(), Some(Arc::new(Value::Integer(3))))].into(),
            }],
            new_objects: Vec::new(),
            events: None,
        },
    )
    .unwrap();
    assert!(matches!(
        view.receive(&mut client, corrupt, ChecksumMode::Sampled)
            .unwrap(),
        MatchNotice::Delta {
            skipped: 0,
            checksum: ChecksumStatus::NotSent
        }
    ));
    host.step(&mut server).unwrap();
    assert!(matches!(
        receive(&mut client, &mut view),
        MatchNotice::Delta {
            skipped: 0,
            checksum: ChecksumStatus::Mismatch { .. }
        }
    ));
    // Both requests must be answered with one replacement at the current sequence.
    client
        .send(&Event::Gui(GuiEvent {
            id: 100,
            method: "requestResync".into(),
            arguments: Arguments::Inline(InlineArguments::from_text(&[]).unwrap()),
        }))
        .unwrap();
    host.poll_peer(&mut server).unwrap();
    assert_eq!(receive(&mut client, &mut view), MatchNotice::Snapshot);
    let state = view.state().unwrap();
    assert_eq!(state.sequence(), 2);
    assert!(
        matches!(state.property(local_life, "Life"), Some(StateProperty::Data(value)) if **value == Value::Integer(20))
    );
    assert_eq!(server.byte_tracker().stats().full_state_frames, 2);
    assert_eq!(view.opened_for(), &[Seat::Two as i32]);

    host.step(&mut server).unwrap();
    assert_delta(&mut client, &mut view, 3);
}

#[test]
fn resuming_an_authorized_seat_delivers_the_latest_view_after_a_send_failure() {
    let (mut game, info) = match_fixture();
    let (mut server, mut client, peer, _) = link();
    let mut host =
        HostedMatch::start(&mut server, peer, &mut game, &info, policies(), SEED).unwrap();
    let mut view = MatchView::default();
    assert_eq!(receive(&mut client, &mut view), MatchNotice::Snapshot);
    assert_eq!(receive(&mut client, &mut view), MatchNotice::Opened);
    host.step(&mut server).unwrap();
    assert_delta(&mut client, &mut view, 1);

    server.disconnect(peer);
    assert_eq!(
        host.step(&mut server).unwrap_err().kind(),
        io::ErrorKind::NotConnected
    );
    let now = Instant::now();
    assert!(client.poll_at(now).is_none());
    assert_eq!(client.reconnect_state(), ReconnectState::Reconnecting);
    assert!(client.poll_at(now + Duration::from_secs(2)).is_none());
    let replacement = accept_login(&mut server);
    assert_ne!(replacement, peer);
    host.resume(&mut server, replacement).unwrap();
    assert_eq!(receive(&mut client, &mut view), MatchNotice::Snapshot);
    assert_eq!(client.reconnect_state(), ReconnectState::Connected);
    assert_eq!(view.opened_for(), &[Seat::Two as i32]);
    assert_eq!(view.state().unwrap().sequence(), 2);

    host.step(&mut server).unwrap();
    assert_delta(&mut client, &mut view, 3);
}

fn assert_seat_lost(client: &mut Client) {
    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        assert!(
            Instant::now() < deadline,
            "the lobby did not refuse the seat"
        );
        match client.poll() {
            Some(Notice::Received(Event::SeatLost)) => return,
            Some(notice) => panic!("expected seat loss, received {notice:?}"),
            None => {}
        }
    }
}

#[test]
fn the_lobby_resumes_the_disconnected_seat_after_authorizing_the_new_login() {
    let (mut game, info) = match_fixture();
    let (mut server, mut client, peer, address) = link();
    let host = HostedMatch::start(&mut server, peer, &mut game, &info, policies(), SEED).unwrap();
    let now = Instant::now();
    let mut session = MatchSession::new(host, &"Remote AI".into(), now).unwrap();
    let mut view = MatchView::default();
    assert_eq!(receive(&mut client, &mut view), MatchNotice::Snapshot);
    assert_eq!(receive(&mut client, &mut view), MatchNotice::Opened);

    let mut duplicate = client_for(address, "Remote AI");
    session.tick(&mut server, now, |_, _| true).unwrap();
    assert_seat_lost(&mut duplicate);
    assert_delta(&mut client, &mut view, 1);

    server.disconnect(peer);
    session.tick(&mut server, now, |_, _| true).unwrap();
    assert!(matches!(
        session.connection(),
        SeatConnection::Waiting { .. }
    ));
    assert!(client.poll_at(now).is_none());
    assert_eq!(client.reconnect_state(), ReconnectState::Reconnecting);

    let mut unrelated = client_for(address, "Another player");
    let mut refused = client_for(address, "Remote AI");
    session.tick(&mut server, now, |_, _| false).unwrap();
    assert_seat_lost(&mut unrelated);
    assert_seat_lost(&mut refused);

    let reconnect_time = now + Duration::from_secs(2);
    assert!(client.poll_at(reconnect_time).is_none());
    let mut checked = false;
    session
        .tick(&mut server, reconnect_time, |address, name| {
            checked = true;
            address.ip().is_loopback() && name == &"Remote AI".into()
        })
        .unwrap();
    assert!(checked);
    assert_eq!(session.connection(), SeatConnection::Connected);
    assert_eq!(receive(&mut client, &mut view), MatchNotice::Snapshot);
    assert_eq!(client.reconnect_state(), ReconnectState::Connected);
    assert_eq!(view.state().unwrap().sequence(), 1);
    assert_eq!(receive(&mut client, &mut view), MatchNotice::Opened);
    assert_eq!(view.opened_for(), &[Seat::Two as i32]);
    assert_delta(&mut client, &mut view, 2);
}

#[test]
fn the_ai_match_continues_after_the_reconnect_window_expires() {
    let (mut game, info) = match_fixture();
    let (mut server, mut client, peer, address) = link();
    let host = HostedMatch::start(&mut server, peer, &mut game, &info, policies(), SEED).unwrap();
    let now = Instant::now();
    let mut session = MatchSession::new(host, &"Remote AI".into(), now).unwrap();
    let mut view = MatchView::default();
    assert_eq!(receive(&mut client, &mut view), MatchNotice::Snapshot);
    assert_eq!(receive(&mut client, &mut view), MatchNotice::Opened);

    server.disconnect(peer);
    session.tick(&mut server, now, |_, _| true).unwrap();
    let expiry = now + Duration::from_secs(300);
    assert_eq!(
        session.connection(),
        SeatConnection::Waiting { until: expiry }
    );
    let mut late = client_for(address, "Remote AI");
    session.tick(&mut server, expiry, |_, _| true).unwrap();
    assert_eq!(session.connection(), SeatConnection::Released);
    assert_seat_lost(&mut late);

    for _ in 0..200 {
        if session.outcome() != forge_native::game::Outcome::InProgress {
            break;
        }
        session.tick(&mut server, expiry, |_, _| true).unwrap();
    }
    assert!(matches!(
        session.outcome(),
        forge_native::game::Outcome::Win(_)
    ));
    assert_eq!(server.byte_tracker().stats().full_state_frames, 1);
}

#[test]
fn a_remote_player_can_play_a_land_pass_priority_and_concede_after_reconnect() {
    let (mut game, mut info) = match_fixture();
    info.viewer = Seat::One;
    info.players.swap(0, 1);
    let (mut server, mut client, peer, _) = link();
    let mut host = HostedMatch::start_with_remote_priority(
        &mut server,
        peer,
        &mut game,
        &info,
        policies(),
        SEED,
    )
    .unwrap();
    let mut view = MatchView::default();
    assert_eq!(receive(&mut client, &mut view), MatchNotice::Snapshot);
    assert_eq!(receive(&mut client, &mut view), MatchNotice::Opened);
    let player = DeltaKey::Player(Seat::One as i32);
    assert_eq!(
        view.state().unwrap().property(player, "IsAI"),
        Some(&StateProperty::Data(Arc::new(Value::Boolean(false))))
    );
    host.step(&mut server).unwrap();
    assert_delta(&mut client, &mut view, 1);

    host.step(&mut server).unwrap();
    assert_eq!(next_call(&mut client).method, "showPromptMessage");
    assert_eq!(next_call(&mut client).method, "updateButtons");
    assert!(host.waiting_for_input());
    host.step(&mut server).unwrap();
    assert_eq!(server.byte_tracker().stats().delta_frames, 1);

    let card_in_hand = |seat: Seat| {
        let state = view.state().unwrap();
        let Some(StateProperty::Collection(hand)) =
            state.property(DeltaKey::Player(seat as i32), "Hand")
        else {
            panic!("missing hand")
        };
        hand[0]
    };
    let opposing_card = card_in_hand(Seat::Two);
    let chosen = card_in_hand(Seat::One);
    let select = |client: &mut Client, card: DeltaKey| {
        let DeltaKey::Card(id) = card else {
            panic!("expected a card")
        };
        client
            .send(&Event::Gui(GuiEvent::with_card_selection(id, id).unwrap()))
            .unwrap();
    };
    select(&mut client, opposing_card);
    host.poll_peer(&mut server).unwrap();
    host.step(&mut server).unwrap();
    assert_eq!(next_call(&mut client).method, "flashIncorrectAction");
    assert_eq!(server.byte_tracker().stats().delta_frames, 1);

    select(&mut client, chosen);
    host.poll_peer(&mut server).unwrap();
    host.step(&mut server).unwrap();
    assert_delta(&mut client, &mut view, 2);
    assert_eq!(
        view.state().unwrap().property(player, "Battlefield"),
        Some(&StateProperty::Collection(vec![chosen]))
    );
    assert!(
        matches!(view.state().unwrap().property(player, "Hand"), Some(StateProperty::Collection(hand)) if !hand.contains(&chosen))
    );

    server.disconnect(peer);
    let now = Instant::now();
    assert!(client.poll_at(now).is_none());
    assert!(client.poll_at(now + Duration::from_secs(2)).is_none());
    let replacement = accept_login(&mut server);
    host.resume(&mut server, replacement).unwrap();
    assert_eq!(receive(&mut client, &mut view), MatchNotice::Snapshot);
    assert_eq!(view.state().unwrap().sequence(), 2);
    host.step(&mut server).unwrap();
    assert_eq!(next_call(&mut client).method, "showPromptMessage");
    assert_eq!(next_call(&mut client).method, "updateButtons");

    let send = |client: &mut Client, method: &str| {
        client
            .send(&Event::Gui(GuiEvent {
                id: 100,
                method: method.to_owned(),
                arguments: Arguments::Inline(InlineArguments::from_text(&[]).unwrap()),
            }))
            .unwrap()
    };
    send(&mut client, "selectButtonOk");
    host.poll_peer(&mut server).unwrap();
    host.step(&mut server).unwrap();
    assert_delta(&mut client, &mut view, 3);
    assert_eq!(next_call(&mut client).method, "updateButtons");
    assert!(!host.waiting_for_input());

    send(&mut client, "concede");
    host.poll_peer(&mut server).unwrap();
    assert_eq!(
        host.step(&mut server).unwrap(),
        forge_native::game::Outcome::Win(Seat::Two)
    );
    assert_delta(&mut client, &mut view, 4);
    assert_eq!(receive(&mut client, &mut view), MatchNotice::Ended);
}

#[test]
fn remote_spell_choices_survive_reconnect_and_commit_only_a_legal_target() {
    let (mut game, mut info) = match_fixture();
    info.viewer = Seat::One;
    game.phase = Phase::Main1;
    let card = |script| parse_card(script).unwrap();
    let put = |game: &mut Game<'static>, seat, zone, script| {
        i32::try_from(game.add_card_to_zone(seat, zone, card(script)).get()).unwrap()
    };
    let mountain = put(
        &mut game,
        Seat::One,
        PlayerZone::Battlefield,
        include_str!("../fixtures/cards/mountain.txt"),
    );
    let bear = put(
        &mut game,
        Seat::Two,
        PlayerZone::Battlefield,
        include_str!("../fixtures/cards/grizzly_bears.txt"),
    );
    let shock = put(
        &mut game,
        Seat::One,
        PlayerZone::Hand,
        include_str!("../fixtures/cards/shock.txt"),
    );

    let (mut server, mut client, peer, _) = link();
    let mut host = HostedMatch::start_with_remote_priority(
        &mut server,
        peer,
        &mut game,
        &info,
        policies(),
        SEED,
    )
    .unwrap();
    let mut view = MatchView::default();
    assert_eq!(receive(&mut client, &mut view), MatchNotice::Snapshot);
    assert_eq!(receive(&mut client, &mut view), MatchNotice::Opened);
    host.step(&mut server).unwrap();
    assert_priority_prompt(&mut client);

    let open_targets = |host: &mut HostedMatch, server: &mut Server, client: &mut Client| {
        send_input(
            host,
            server,
            client,
            GuiEvent::with_card_selection(30, shock).unwrap(),
        );
        assert_target_prompt(client, bear);
    };
    open_targets(&mut host, &mut server, &mut client);
    send_input(
        &mut host,
        &mut server,
        &mut client,
        button("selectButtonCancel"),
    );
    let clear = next_call(&mut client);
    assert_eq!(clear.method, "setSelection");
    let objects = clear.object_arguments().unwrap();
    assert!(matches!(objects[0].as_deref(), Some(Value::Record(record))
        if record.field("max") == Some(&Value::Integer(0))));
    assert_priority_prompt(&mut client);
    assert_eq!(server.byte_tracker().stats().delta_frames, 0);

    open_targets(&mut host, &mut server, &mut client);
    send_input(
        &mut host,
        &mut server,
        &mut client,
        GuiEvent::with_card_selection(31, mountain).unwrap(),
    );
    assert_eq!(next_call(&mut client).method, "flashIncorrectAction");
    assert_eq!(server.byte_tracker().stats().delta_frames, 0);

    server.disconnect(peer);
    let now = Instant::now();
    assert!(client.poll_at(now).is_none());
    assert!(client.poll_at(now + Duration::from_secs(2)).is_none());
    let replacement = accept_login(&mut server);
    host.resume(&mut server, replacement).unwrap();
    assert_eq!(receive(&mut client, &mut view), MatchNotice::Snapshot);
    assert_eq!(view.state().unwrap().sequence(), 0);
    host.step(&mut server).unwrap();
    assert_target_prompt(&mut client, bear);

    send_input(
        &mut host,
        &mut server,
        &mut client,
        GuiEvent::with_card_selection(32, bear).unwrap(),
    );
    assert_delta(&mut client, &mut view, 1);
    assert_eq!(next_call(&mut client).method, "setSelection");
    assert_priority_prompt(&mut client);
    let state = view.state().unwrap();
    assert!(matches!(state.property(DeltaKey::Player(0), "Hand"),
            Some(StateProperty::Collection(hand)) if !hand.contains(&DeltaKey::Card(shock))));
    assert_eq!(
        state.property(DeltaKey::Card(mountain), "Tapped"),
        Some(&StateProperty::Data(Arc::new(Value::Boolean(true))))
    );
    let Some(StateProperty::Collection(stack)) = state.property(DeltaKey::Game(info.id), "Stack")
    else {
        panic!("missing pending spell")
    };
    assert_eq!(stack.len(), 1);
    assert_eq!(
        state.property(stack[0], "TargetCards"),
        Some(&StateProperty::Collection(vec![DeltaKey::Card(bear)]))
    );

    send_input(
        &mut host,
        &mut server,
        &mut client,
        button("selectButtonOk"),
    );
    assert_delta(&mut client, &mut view, 2);
    assert_eq!(
        view.state()
            .unwrap()
            .property(DeltaKey::Player(1), "Graveyard"),
        Some(&StateProperty::Collection(vec![DeltaKey::Card(bear)]))
    );
}

#[test]
fn a_remote_spell_can_resolve_or_be_countered_through_stack_selection() {
    let load = |script| parse_card(script).unwrap();
    let island = load(include_str!("../fixtures/cards/island.txt"));
    let plains = load(include_str!("../fixtures/cards/plains.txt"));
    let vanguard = load(include_str!("../fixtures/cards/elite_vanguard.txt"));
    let mut player = Player::default();
    for land in [island.clone(), island, plains.clone(), plains] {
        player.put_in_play(land);
    }
    player.hand = vec![
        vanguard.clone(),
        load(include_str!("../fixtures/cards/counterspell.txt")),
        vanguard,
    ];
    let mut game = Game::new([player, Player::default()]);
    game.phase = Phase::Main1;
    // Keep an inexpensive spell on the stack, then counter it using the offered stack view.
    let card = |index: usize| {
        i32::try_from(game.player(Seat::One).hand[index].game_id.unwrap().get()).unwrap()
    };
    let (first, counter, creature) = (card(0), card(1), card(2));
    let (_, mut info) = match_fixture();
    info.viewer = Seat::One;
    let (mut server, mut client, peer, _) = link();
    let mut host = HostedMatch::start_with_remote_priority(
        &mut server,
        peer,
        &mut game,
        &info,
        policies(),
        SEED,
    )
    .unwrap();
    let mut view = MatchView::default();
    assert_eq!(receive(&mut client, &mut view), MatchNotice::Snapshot);
    assert_eq!(receive(&mut client, &mut view), MatchNotice::Opened);
    host.step(&mut server).unwrap();
    assert_priority_prompt(&mut client);

    send_input(
        &mut host,
        &mut server,
        &mut client,
        GuiEvent::with_card_selection(9, first).unwrap(),
    );
    assert_delta(&mut client, &mut view, 1);
    send_input(
        &mut host,
        &mut server,
        &mut client,
        button("selectButtonOk"),
    );
    assert_delta(&mut client, &mut view, 2);
    assert!(
        matches!(view.state().unwrap().property(DeltaKey::Player(0), "Battlefield"),
            Some(StateProperty::Collection(field)) if field.contains(&DeltaKey::Card(first)))
    );
    send_input(
        &mut host,
        &mut server,
        &mut client,
        GuiEvent::with_card_selection(10, creature).unwrap(),
    );
    assert_delta(&mut client, &mut view, 3);
    send_input(
        &mut host,
        &mut server,
        &mut client,
        GuiEvent::with_card_selection(11, counter).unwrap(),
    );
    let targets = stack_choices(&mut client);
    let select = GuiEvent {
        id: 12,
        method: "selectStackItem".into(),
        arguments: Arguments::Inline(InlineArguments::from_objects(&targets).unwrap()),
    };
    send_input(&mut host, &mut server, &mut client, select);
    assert_delta(&mut client, &mut view, 4);
    let state = view.state().unwrap();
    let Some(StateProperty::Collection(stack)) = state.property(DeltaKey::Game(info.id), "Stack")
    else {
        panic!("missing pending spells")
    };
    assert_eq!(stack.len(), 2);
    assert_eq!(
        state.property(stack[0], "TargetStackItems"),
        Some(&StateProperty::Collection(vec![stack[1]]))
    );
    assert_eq!(next_call(&mut client).method, "setSelection");
    assert_priority_prompt(&mut client);
    send_input(
        &mut host,
        &mut server,
        &mut client,
        button("selectButtonOk"),
    );
    assert_delta(&mut client, &mut view, 5);
    assert_eq!(
        view.state()
            .unwrap()
            .property(DeltaKey::Player(0), "Graveyard"),
        Some(&StateProperty::Collection(vec![
            DeltaKey::Card(creature),
            DeltaKey::Card(counter)
        ]))
    );
}

#[test]
fn each_player_can_respond_on_the_ais_turn_before_the_stack_resolves() {
    let load = |script| parse_card(script).unwrap();
    let island = load(include_str!("../fixtures/cards/island.txt"));
    let counter = load(include_str!("../fixtures/cards/counterspell.txt"));
    let land = load(include_str!("../fixtures/cards/forest.txt"));
    let creature = load(include_str!("../fixtures/cards/elite_vanguard.txt"));
    let mut ai = Player::default();
    let mut viewer = Player::default();
    for player in [&mut ai, &mut viewer] {
        player.put_in_play(island.clone());
        player.put_in_play(island.clone());
    }
    ai.put_in_play(load(include_str!("../fixtures/cards/plains.txt")));
    viewer.put_in_play(load(include_str!("../fixtures/cards/plains.txt")));
    ai.hand = vec![creature.clone(), counter.clone()];
    viewer.hand = vec![land, counter, creature];
    let mut game = Game::new([ai, viewer]);
    game.phase = Phase::Main2;
    let id = |seat, index: usize| {
        i32::try_from(game.player(seat).hand[index].game_id.unwrap().get()).unwrap()
    };
    let vanguard = id(Seat::One, 0);
    let ai_counter = id(Seat::One, 1);
    let land = id(Seat::Two, 0);
    let remote_counter = id(Seat::Two, 1);
    let remote_creature = id(Seat::Two, 2);
    let (_, info) = match_fixture();
    let (mut server, mut client, peer, _) = link();
    let mut host = HostedMatch::start_with_remote_priority(
        &mut server,
        peer,
        &mut game,
        &info,
        policies(),
        SEED,
    )
    .unwrap();
    let mut view = MatchView::default();
    assert_eq!(receive(&mut client, &mut view), MatchNotice::Snapshot);
    assert_eq!(receive(&mut client, &mut view), MatchNotice::Opened);
    assert_prioritized(&view, Seat::One);

    host.step(&mut server).unwrap();
    assert_delta(&mut client, &mut view, 1);
    assert_prioritized(&view, Seat::One);
    assert!(!host.waiting_for_input());
    let choose_counter = || GuiEvent::with_card_selection(10, remote_counter).unwrap();
    send_input(&mut host, &mut server, &mut client, choose_counter());
    assert_delta(&mut client, &mut view, 2);
    assert_prioritized(&view, Seat::Two);
    assert!(!host.waiting_for_input());
    host.step(&mut server).unwrap();
    assert_priority_prompt(&mut client);

    send_input(&mut host, &mut server, &mut client, choose_counter());
    let targets = stack_choices(&mut client);
    let select = GuiEvent {
        id: 11,
        method: "selectStackItem".into(),
        arguments: Arguments::Inline(InlineArguments::from_objects(&targets).unwrap()),
    };
    send_input(&mut host, &mut server, &mut client, select);
    assert_delta(&mut client, &mut view, 3);
    assert_prioritized(&view, Seat::Two);
    assert_eq!(next_call(&mut client).method, "setSelection");
    assert_priority_prompt(&mut client);

    send_input(
        &mut host,
        &mut server,
        &mut client,
        button("selectButtonOk"),
    );
    assert_delta(&mut client, &mut view, 4);
    assert_eq!(next_call(&mut client).method, "updateButtons");
    assert_prioritized(&view, Seat::One);
    let state = view.state().unwrap();
    let Some(StateProperty::Collection(stack)) = state.property(DeltaKey::Game(info.id), "Stack")
    else {
        panic!("missing pending spells")
    };
    assert_eq!(stack.len(), 3);
    for (&item, card) in stack.iter().zip([ai_counter, remote_counter, vanguard]) {
        assert_eq!(
            state.property(item, "SourceCard"),
            Some(&StateProperty::Reference(DeltaKey::Card(card)))
        );
    }

    server.disconnect(peer);
    let now = Instant::now();
    assert!(client.poll_at(now).is_none());
    assert!(client.poll_at(now + Duration::from_secs(2)).is_none());
    let replacement = accept_login(&mut server);
    host.resume(&mut server, replacement).unwrap();
    assert_eq!(receive(&mut client, &mut view), MatchNotice::Snapshot);
    assert_eq!(view.state().unwrap().sequence(), 4);
    assert_prioritized(&view, Seat::One);

    host.step(&mut server).unwrap();
    assert_delta(&mut client, &mut view, 5);
    assert_prioritized(&view, Seat::Two);
    host.step(&mut server).unwrap();
    assert_priority_prompt(&mut client);
    send_input(
        &mut host,
        &mut server,
        &mut client,
        button("selectButtonOk"),
    );
    assert_delta(&mut client, &mut view, 6);
    assert_eq!(next_call(&mut client).method, "updateButtons");
    assert_prioritized(&view, Seat::One);
    let state = view.state().unwrap();
    assert_eq!(
        state.property(DeltaKey::Player(1), "Graveyard"),
        Some(&StateProperty::Collection(vec![DeltaKey::Card(
            remote_counter
        )]))
    );
    let Some(StateProperty::Collection(stack)) = state.property(DeltaKey::Game(info.id), "Stack")
    else {
        panic!("missing original spell")
    };
    assert_eq!(stack.len(), 1);
    assert_eq!(
        state.property(stack[0], "SourceCard"),
        Some(&StateProperty::Reference(DeltaKey::Card(vanguard)))
    );

    host.step(&mut server).unwrap();
    assert_delta(&mut client, &mut view, 7);
    host.step(&mut server).unwrap();
    assert_priority_prompt(&mut client);
    send_input(
        &mut host,
        &mut server,
        &mut client,
        button("selectButtonOk"),
    );
    assert_delta(&mut client, &mut view, 8);
    assert_eq!(next_call(&mut client).method, "updateButtons");
    assert!(
        matches!(view.state().unwrap().property(DeltaKey::Player(0), "Battlefield"),
            Some(StateProperty::Collection(field)) if field.contains(&DeltaKey::Card(vanguard)))
    );
    host.step(&mut server).unwrap();
    assert_delta(&mut client, &mut view, 9);
    host.step(&mut server).unwrap();
    assert_priority_prompt(&mut client);
    send_input(
        &mut host,
        &mut server,
        &mut client,
        GuiEvent::with_card_selection(12, land).unwrap(),
    );
    assert_eq!(next_call(&mut client).method, "flashIncorrectAction");
    send_input(
        &mut host,
        &mut server,
        &mut client,
        GuiEvent::with_card_selection(13, remote_creature).unwrap(),
    );
    assert_eq!(next_call(&mut client).method, "flashIncorrectAction");
    assert_eq!(server.byte_tracker().stats().delta_frames, 9);
}

#[test]
fn remote_attackers_can_be_previewed_cleared_and_declared() {
    let bear = parse_card(include_str!("../fixtures/cards/grizzly_bears.txt")).unwrap();
    let mut attacker = Player::default();
    for _ in 0..2 {
        attacker.put_in_play(bear.clone());
    }
    attacker.put_in_play(parse_card(include_str!("../fixtures/cards/forest.txt")).unwrap());
    let mut defender = Player::default();
    defender.put_in_play(bear);
    let mut game = Game::new([attacker, defender]);
    game.phase = Phase::Main1;
    game.advance().unwrap();
    let [first, second, land] = [0, 1, 2].map(|index| battlefield_card(&game, Seat::One, index));
    let enemy = battlefield_card(&game, Seat::Two, 0);
    let (_, mut info) = match_fixture();
    info.viewer = Seat::One;
    let (mut server, mut client, peer, _) = link();
    let mut host = HostedMatch::start_with_remote_priority(
        &mut server,
        peer,
        &mut game,
        &info,
        policies(),
        SEED,
    )
    .unwrap();
    let mut view = MatchView::default();
    assert_eq!(receive(&mut client, &mut view), MatchNotice::Snapshot);
    assert_eq!(receive(&mut client, &mut view), MatchNotice::Opened);
    host.step(&mut server).unwrap();
    assert_priority_prompt(&mut client);
    send_input(
        &mut host,
        &mut server,
        &mut client,
        button("selectButtonOk"),
    );
    assert_delta(&mut client, &mut view, 1);
    assert_combat_prompt(&mut client);

    for illegal in [land, enemy] {
        send_input(
            &mut host,
            &mut server,
            &mut client,
            GuiEvent::with_card_selection(11, illegal).unwrap(),
        );
        assert_eq!(next_call(&mut client).method, "flashIncorrectAction");
    }
    send_input(&mut host, &mut server, &mut client, button("alphaStrike"));
    assert_delta(&mut client, &mut view, 2);
    assert_combat_prompt(&mut client);
    assert_eq!(
        bands(&view)
            .iter()
            .map(|band| band.attackers[0])
            .collect::<Vec<_>>(),
        vec![DeltaKey::Card(first), DeltaKey::Card(second)]
    );
    assert_eq!(
        view.state()
            .unwrap()
            .property(DeltaKey::Card(first), "Tapped"),
        Some(&StateProperty::Data(Arc::new(Value::Boolean(false))))
    );

    send_input(
        &mut host,
        &mut server,
        &mut client,
        button("selectButtonCancel"),
    );
    assert_delta(&mut client, &mut view, 3);
    assert_combat_prompt(&mut client);
    assert!(bands(&view).is_empty());
    send_input(
        &mut host,
        &mut server,
        &mut client,
        GuiEvent::with_card_selection(12, second).unwrap(),
    );
    assert_delta(&mut client, &mut view, 4);
    assert_combat_prompt(&mut client);
    assert_eq!(bands(&view)[0].defender, DeltaKey::Player(Seat::Two as i32));
    send_input(
        &mut host,
        &mut server,
        &mut client,
        button("selectButtonOk"),
    );
    assert_delta(&mut client, &mut view, 5);
    assert_eq!(next_call(&mut client).method, "setSelection");
    assert_eq!(next_call(&mut client).method, "updateButtons");
    assert_eq!(bands(&view)[0].attackers, vec![DeltaKey::Card(second)]);
    assert_eq!(
        view.state()
            .unwrap()
            .property(DeltaKey::Card(second), "Tapped"),
        Some(&StateProperty::Data(Arc::new(Value::Boolean(true))))
    );
    assert_eq!(
        view.state()
            .unwrap()
            .property(DeltaKey::Card(first), "Tapped"),
        Some(&StateProperty::Data(Arc::new(Value::Boolean(false))))
    );
    host.step(&mut server).unwrap();
    assert_priority_prompt(&mut client);
    send_input(
        &mut host,
        &mut server,
        &mut client,
        button("selectButtonOk"),
    );
    assert_delta(&mut client, &mut view, 6);
    assert_eq!(next_call(&mut client).method, "updateButtons");
    host.step(&mut server).unwrap();
    assert_delta(&mut client, &mut view, 7);
    assert_eq!(next_call(&mut client).method, "setSelection");
    assert_prioritized(&view, Seat::One);
}

#[test]
fn remote_blockers_survive_reconnection_and_are_checked_before_damage() {
    let brute = parse_card(include_str!("../fixtures/cards/boggart_brute.txt")).unwrap();
    let bear = parse_card(include_str!("../fixtures/cards/grizzly_bears.txt")).unwrap();
    let mut attacker = Player::default();
    attacker.put_in_play(brute);
    let mut defender = Player::default();
    defender.put_in_play(bear.clone());
    defender.put_in_play(bear);
    let mut game = Game::new([attacker, defender]);
    game.phase = Phase::Main1;
    game.advance().unwrap();
    game.declare_attackers(&[0], |_| true).unwrap();
    let brute = battlefield_card(&game, Seat::One, 0);
    let [first, second] = [0, 1].map(|index| battlefield_card(&game, Seat::Two, index));
    let (_, info) = match_fixture();
    let (mut server, mut client, peer, _) = link();
    let mut host = HostedMatch::start_with_remote_priority(
        &mut server,
        peer,
        &mut game,
        &info,
        policies(),
        SEED,
    )
    .unwrap();
    let mut view = MatchView::default();
    assert_eq!(receive(&mut client, &mut view), MatchNotice::Snapshot);
    assert_eq!(receive(&mut client, &mut view), MatchNotice::Opened);
    host.step(&mut server).unwrap();
    assert_delta(&mut client, &mut view, 1);
    host.step(&mut server).unwrap();
    assert_priority_prompt(&mut client);
    send_input(
        &mut host,
        &mut server,
        &mut client,
        button("selectButtonOk"),
    );
    assert_delta(&mut client, &mut view, 2);
    assert_combat_prompt(&mut client);
    send_input(
        &mut host,
        &mut server,
        &mut client,
        GuiEvent::with_card_selection(10, first).unwrap(),
    );
    assert_delta(&mut client, &mut view, 3);
    assert_combat_prompt(&mut client);
    assert_eq!(
        bands(&view)[0].planned_blockers,
        vec![DeltaKey::Card(first)]
    );
    assert!(bands(&view)[0].blockers.is_empty());
    send_input(
        &mut host,
        &mut server,
        &mut client,
        button("selectButtonOk"),
    );
    assert_eq!(next_call(&mut client).method, "showErrorDialog");
    assert_eq!(server.byte_tracker().stats().delta_frames, 3);

    server.disconnect(peer);
    let now = Instant::now();
    assert!(client.poll_at(now).is_none());
    assert!(client.poll_at(now + Duration::from_secs(2)).is_none());
    let replacement = accept_login(&mut server);
    host.resume(&mut server, replacement).unwrap();
    assert_eq!(receive(&mut client, &mut view), MatchNotice::Snapshot);
    assert_eq!(view.state().unwrap().sequence(), 3);
    assert_eq!(
        bands(&view)[0].planned_blockers,
        vec![DeltaKey::Card(first)]
    );
    host.step(&mut server).unwrap();
    assert_combat_prompt(&mut client);
    send_input(
        &mut host,
        &mut server,
        &mut client,
        GuiEvent::with_card_selection(11, second).unwrap(),
    );
    assert_delta(&mut client, &mut view, 4);
    assert_combat_prompt(&mut client);
    send_input(
        &mut host,
        &mut server,
        &mut client,
        button("selectButtonOk"),
    );
    assert_delta(&mut client, &mut view, 5);
    assert_eq!(next_call(&mut client).method, "setSelection");
    assert_eq!(next_call(&mut client).method, "updateButtons");
    assert_eq!(bands(&view)[0].attackers, vec![DeltaKey::Card(brute)]);
    assert_eq!(
        bands(&view)[0].blockers,
        vec![DeltaKey::Card(first), DeltaKey::Card(second)]
    );
    assert!(bands(&view)[0].planned_blockers.is_empty());
    assert!(
        view.state()
            .unwrap()
            .property(DeltaKey::Player(0), "Graveyard")
            .is_none_or(|property| *property == StateProperty::Collection(Vec::new()))
    );
    host.step(&mut server).unwrap();
    assert_delta(&mut client, &mut view, 6);
    host.step(&mut server).unwrap();
    assert_priority_prompt(&mut client);
    send_input(
        &mut host,
        &mut server,
        &mut client,
        button("selectButtonOk"),
    );
    assert_delta(&mut client, &mut view, 7);
    assert_eq!(
        view.state()
            .unwrap()
            .property(DeltaKey::Player(0), "Graveyard"),
        Some(&StateProperty::Collection(vec![DeltaKey::Card(brute)]))
    );
    assert_eq!(
        view.state().unwrap().property(DeltaKey::Player(1), "Life"),
        Some(&StateProperty::Data(Arc::new(Value::Integer(20))))
    );
}

#[test]
fn disconnect_expiry_hands_the_pending_block_declaration_to_the_ai() {
    let bear = parse_card(include_str!("../fixtures/cards/grizzly_bears.txt")).unwrap();
    let courser = parse_card(include_str!("../fixtures/cards/centaur_courser.txt")).unwrap();
    let mut attacker = Player::default();
    attacker.put_in_play(bear);
    let mut defender = Player::default();
    defender.put_in_play(courser);
    let mut game = Game::new([attacker, defender]);
    game.phase = Phase::Main1;
    game.advance().unwrap();
    game.declare_attackers(&[0], |_| true).unwrap();
    let (_, info) = match_fixture();
    let (mut server, mut client, peer, _) = link();
    let host = HostedMatch::start_with_remote_priority(
        &mut server,
        peer,
        &mut game,
        &info,
        policies(),
        SEED,
    )
    .unwrap();
    let now = Instant::now();
    let mut session = MatchSession::new(host, &"Remote AI".into(), now).unwrap();
    let mut view = MatchView::default();
    assert_eq!(receive(&mut client, &mut view), MatchNotice::Snapshot);
    assert_eq!(receive(&mut client, &mut view), MatchNotice::Opened);
    session.tick(&mut server, now, |_, _| true).unwrap();
    assert_delta(&mut client, &mut view, 1);
    session.tick(&mut server, now, |_, _| true).unwrap();
    assert_priority_prompt(&mut client);
    client.send(&Event::Gui(button("selectButtonOk"))).unwrap();
    session.tick(&mut server, now, |_, _| true).unwrap();
    assert_delta(&mut client, &mut view, 2);
    assert_combat_prompt(&mut client);

    server.disconnect(peer);
    session.tick(&mut server, now, |_, _| true).unwrap();
    session
        .tick(&mut server, now + Duration::from_secs(300), |_, _| true)
        .unwrap();
    assert_eq!(session.connection(), SeatConnection::Released);
    drop(session);
    assert_eq!(game.phase, Phase::CombatEnd);
    assert_eq!(game.player(Seat::One).graveyard[0].name, "Grizzly Bears");
    assert_eq!(game.player(Seat::Two).life, 20);
}

#[test]
fn remote_damage_replies_are_validated_and_resume_without_losing_accepted_assignments() {
    let trampler = parse_card(include_str!("../fixtures/cards/abyssal_persecutor.txt")).unwrap();
    let blocker = parse_card(include_str!("../fixtures/cards/air_elemental.txt")).unwrap();
    let mut attacker = Player::default();
    let mut defender = Player::default();
    for _ in 0..2 {
        attacker.put_in_play(trampler.clone());
        defender.put_in_play(blocker.clone());
    }
    let mut game = Game::new([attacker, defender]);
    game.phase = Phase::Main1;
    game.advance().unwrap();
    game.declare_attackers(&[0, 1], |_| true).unwrap();
    game.declare_blocks_with_priority(&[
        Attack {
            attacker: 0,
            blockers: vec![0],
        },
        Attack {
            attacker: 1,
            blockers: vec![1],
        },
    ])
    .unwrap();
    let attackers = [0, 1].map(|index| battlefield_card(&game, Seat::One, index));
    let blockers = [0, 1].map(|index| battlefield_card(&game, Seat::Two, index));
    let (_, mut info) = match_fixture();
    info.viewer = Seat::One;
    let (mut server, mut client, peer, _) = link();
    let mut host = HostedMatch::start_with_remote_priority(
        &mut server,
        peer,
        &mut game,
        &info,
        policies(),
        SEED,
    )
    .unwrap();
    let mut view = MatchView::default();
    assert_eq!(receive(&mut client, &mut view), MatchNotice::Snapshot);
    assert_eq!(receive(&mut client, &mut view), MatchNotice::Opened);
    host.step(&mut server).unwrap();
    assert_priority_prompt(&mut client);
    send_input(
        &mut host,
        &mut server,
        &mut client,
        button("selectButtonOk"),
    );
    assert_delta(&mut client, &mut view, 1);
    let (first, first_blocker) = damage_prompt(&mut client, attackers[0], blockers[0], 6, true);
    let reply = |host: &mut HostedMatch, server: &mut Server, client: &mut Client, id, value| {
        client.send(&Event::Gui(button("selectButtonOk"))).unwrap();
        client.send(&Event::Reply { id, value }).unwrap();
        host.poll_peer(server).unwrap();
        host.step(server).unwrap();
    };
    reply(&mut host, &mut server, &mut client, first - 1, None);
    assert!(host.waiting_for_input());
    assert_eq!(server.byte_tracker().stats().delta_frames, 1);
    send_input(&mut host, &mut server, &mut client, button("requestResync"));
    assert_eq!(receive(&mut client, &mut view), MatchNotice::Snapshot);
    assert_eq!(view.state().unwrap().sequence(), 1);

    reply(&mut host, &mut server, &mut client, first, None);
    let (second, second_blocker) = damage_prompt(&mut client, attackers[1], blockers[1], 6, true);
    reply(
        &mut host,
        &mut server,
        &mut client,
        second,
        distribution(first_blocker, 5, 1),
    );
    assert_eq!(next_call(&mut client).method, "showErrorDialog");
    let (retry, _) = damage_prompt(&mut client, attackers[1], blockers[1], 6, true);
    assert_ne!(retry, second);
    reply(
        &mut host,
        &mut server,
        &mut client,
        retry,
        distribution(second_blocker, 5, 1),
    );
    let (waiting, _) = damage_prompt(&mut client, attackers[0], blockers[0], 6, false);
    assert_eq!(server.byte_tracker().stats().delta_frames, 1);

    server.disconnect(peer);
    let now = Instant::now();
    assert!(client.poll_at(now).is_none());
    assert!(client.poll_at(now + Duration::from_secs(2)).is_none());
    let replacement = accept_login(&mut server);
    host.resume(&mut server, replacement).unwrap();
    assert_eq!(receive(&mut client, &mut view), MatchNotice::Snapshot);
    assert_eq!(view.state().unwrap().sequence(), 1);
    assert_eq!(
        view.state().unwrap().property(DeltaKey::Player(1), "Life"),
        Some(&StateProperty::Data(Arc::new(Value::Integer(20))))
    );
    host.step(&mut server).unwrap();
    let (resumed, first_blocker) = damage_prompt(&mut client, attackers[0], blockers[0], 6, false);
    assert_ne!(resumed, waiting);
    reply(
        &mut host,
        &mut server,
        &mut client,
        resumed,
        distribution(first_blocker.clone(), 3, 3),
    );
    assert_eq!(next_call(&mut client).method, "showErrorDialog");
    let (retry, _) = damage_prompt(&mut client, attackers[0], blockers[0], 6, false);
    reply(
        &mut host,
        &mut server,
        &mut client,
        retry,
        distribution(first_blocker, 4, 2),
    );
    assert_delta(&mut client, &mut view, 2);
    assert_eq!(
        view.state().unwrap().property(DeltaKey::Player(1), "Life"),
        Some(&StateProperty::Data(Arc::new(Value::Integer(17))))
    );
    assert_eq!(
        view.state()
            .unwrap()
            .property(DeltaKey::Player(1), "Graveyard"),
        Some(&StateProperty::Collection(
            blockers.into_iter().map(DeltaKey::Card).collect()
        ))
    );
}

#[test]
fn remote_damage_uses_the_blockers_remaining_lethal_damage_between_strikes() {
    let mut ace = parse_card(include_str!("../fixtures/cards/fencing_ace.txt")).unwrap();
    ace.keywords.trample = true;
    let bears = parse_card(include_str!("../fixtures/cards/grizzly_bears.txt")).unwrap();
    let mut player = Player::default();
    player.put_in_play(ace);
    let mut opponent = Player::default();
    opponent.put_in_play(bears);
    let mut game = Game::new([player, opponent]);
    game.phase = Phase::Main1;
    game.advance().unwrap();
    game.declare_attackers(&[0], |_| true).unwrap();
    game.declare_blocks_with_priority(&[Attack {
        attacker: 0,
        blockers: vec![0],
    }])
    .unwrap();
    let attacker = battlefield_card(&game, Seat::One, 0);
    let blocker = battlefield_card(&game, Seat::Two, 0);
    let (_, mut info) = match_fixture();
    info.viewer = Seat::One;
    let (mut server, mut client, peer, _) = link();
    let mut host = HostedMatch::start_with_remote_priority(
        &mut server,
        peer,
        &mut game,
        &info,
        policies(),
        SEED,
    )
    .unwrap();
    let mut view = MatchView::default();
    assert_eq!(receive(&mut client, &mut view), MatchNotice::Snapshot);
    assert_eq!(receive(&mut client, &mut view), MatchNotice::Opened);
    for step in 0..2 {
        host.step(&mut server).unwrap();
        assert_priority_prompt(&mut client);
        send_input(
            &mut host,
            &mut server,
            &mut client,
            button("selectButtonOk"),
        );
        assert_delta(&mut client, &mut view, step * 2 + 1);
        let (id, recipient) = damage_prompt(&mut client, attacker, blocker, 1, false);
        assert_eq!(
            view.state()
                .unwrap()
                .property(DeltaKey::Card(blocker), "LethalDamage"),
            Some(&StateProperty::Data(Arc::new(Value::Integer(
                2 - step as i32
            )))),
        );
        client
            .send(&Event::Reply {
                id,
                value: distribution(recipient, 1, 0),
            })
            .unwrap();
        host.poll_peer(&mut server).unwrap();
        host.step(&mut server).unwrap();
        assert_delta(&mut client, &mut view, step * 2 + 2);
        assert_eq!(next_call(&mut client).method, "updateButtons");
    }
    for (seat, card) in [(0, attacker), (1, blocker)] {
        assert_eq!(
            view.state()
                .unwrap()
                .property(DeltaKey::Player(seat), "Graveyard"),
            Some(&StateProperty::Collection(vec![DeltaKey::Card(card)])),
        );
    }
}

fn damage_prompt(
    client: &mut Client,
    attacker: i32,
    blocker: i32,
    amount: i32,
    may_skip: bool,
) -> (i32, Object) {
    assert_eq!(next_call(client).method, "updateButtons");
    let call = next_call(client);
    assert_eq!(call.method, "assignCombatDamage");
    let args = call.object_arguments().unwrap();
    assert_eq!(args.len(), 6);
    let check_id = |object: &Object, id: i32| {
        assert!(matches!(object.as_deref(), Some(Value::Record(reference))
            if reference.field("id") == Some(&Value::Integer(id))));
    };
    check_id(&args[0], attacker);
    let Some(Value::List(blockers)) = args[1].as_deref() else {
        panic!("missing damage recipients");
    };
    assert_eq!(blockers.len(), 1);
    check_id(&blockers[0], blocker);
    assert_eq!(args[2].as_deref(), Some(&Value::Integer(amount)));
    check_id(&args[3], 1);
    assert_eq!(args[4].as_deref(), Some(&Value::Boolean(true)));
    assert_eq!(args[5].as_deref(), Some(&Value::Boolean(may_skip)));
    (call.id, blockers[0].clone())
}

#[test]
fn remote_hand_choice_cancels_and_resumes_before_applying_the_selected_action() {
    let catalog = Catalog::installed().unwrap();
    let meadow = parse_card(catalog.get("Drifting Meadow").unwrap()).unwrap();
    let forest = parse_card(include_str!("../fixtures/cards/forest.txt")).unwrap();
    let mut player = Player::default();
    player.hand = vec![meadow.clone(), meadow];
    player.library = vec![forest.clone(); 4];
    for _ in 0..4 {
        player.put_in_play(forest.clone());
    }
    let mut game = Game::new([player, Player::default()]);
    game.phase = Phase::Main1;
    let cards = [0, 1].map(|index| {
        i32::try_from(game.player(Seat::One).hand[index].game_id.unwrap().get()).unwrap()
    });
    let (_, mut info) = match_fixture();
    info.viewer = Seat::One;
    let (mut server, mut client, peer, _) = link();
    let mut host = HostedMatch::start_with_remote_priority(
        &mut server,
        peer,
        &mut game,
        &info,
        policies(),
        SEED,
    )
    .unwrap();
    let mut view = MatchView::default();
    assert_eq!(receive(&mut client, &mut view), MatchNotice::Snapshot);
    assert_eq!(receive(&mut client, &mut view), MatchNotice::Opened);
    host.step(&mut server).unwrap();
    assert_priority_prompt(&mut client);

    let reply = |host: &mut HostedMatch, server: &mut Server, client: &mut Client, id, value| {
        client.send(&Event::Reply { id, value }).unwrap();
        host.poll_peer(server).unwrap();
        host.step(server).unwrap();
    };
    let select = |card| GuiEvent::with_card_selection(30, card).unwrap();
    send_input(&mut host, &mut server, &mut client, select(cards[0]));
    let (first, _) = hand_prompt(&mut client, cards[0]);
    reply(&mut host, &mut server, &mut client, first, None);
    assert_priority_prompt(&mut client);
    send_input(&mut host, &mut server, &mut client, select(cards[0]));
    let (second, options) = hand_prompt(&mut client, cards[0]);
    assert_ne!(second, first);
    let Some(Value::SpellAbility(mut fabricated)) = options[0].as_deref().cloned() else {
        panic!("expected a choice");
    };
    fabricated.id = -1;
    reply(
        &mut host,
        &mut server,
        &mut client,
        second,
        Some(Arc::new(Value::SpellAbility(fabricated))),
    );
    assert_eq!(next_call(&mut client).method, "flashIncorrectAction");
    let (retry, options) = hand_prompt(&mut client, cards[0]);
    assert_ne!(retry, second);
    send_input(&mut host, &mut server, &mut client, button("requestResync"));
    assert_eq!(receive(&mut client, &mut view), MatchNotice::Snapshot);
    assert_eq!(view.state().unwrap().sequence(), 0);
    reply(
        &mut host,
        &mut server,
        &mut client,
        second,
        options[1].clone(),
    );
    assert!(host.waiting_for_input());
    assert_eq!(server.byte_tracker().stats().delta_frames, 0);

    server.disconnect(peer);
    let now = Instant::now();
    assert!(client.poll_at(now).is_none());
    assert!(client.poll_at(now + Duration::from_secs(2)).is_none());
    let replacement = accept_login(&mut server);
    host.resume(&mut server, replacement).unwrap();
    assert_eq!(receive(&mut client, &mut view), MatchNotice::Snapshot);
    host.step(&mut server).unwrap();
    let (resumed, choices) = hand_prompt(&mut client, cards[0]);
    assert_ne!(resumed, retry);
    reply(
        &mut host,
        &mut server,
        &mut client,
        retry,
        choices[0].clone(),
    );
    assert!(host.waiting_for_input());
    reply(
        &mut host,
        &mut server,
        &mut client,
        resumed,
        choices[1].clone(),
    );
    assert_delta(&mut client, &mut view, 1);
    assert_eq!(next_call(&mut client).method, "updateButtons");
    let state = view.state().unwrap();
    assert_eq!(
        state.property(DeltaKey::Player(0), "Graveyard"),
        Some(&StateProperty::Collection(vec![DeltaKey::Card(cards[0])]))
    );
    assert!(
        matches!(state.property(DeltaKey::Game(info.id), "Stack"), Some(StateProperty::Collection(items)) if items.len() == 1)
    );
    host.step(&mut server).unwrap();
    assert_priority_prompt(&mut client);
    send_input(
        &mut host,
        &mut server,
        &mut client,
        button("selectButtonOk"),
    );
    assert_delta(&mut client, &mut view, 2);
    send_input(&mut host, &mut server, &mut client, select(cards[1]));
    let (land, options) = hand_prompt(&mut client, cards[1]);
    reply(
        &mut host,
        &mut server,
        &mut client,
        land,
        options[0].clone(),
    );
    assert_delta(&mut client, &mut view, 3);
    drop(host);
    let player = game.player(Seat::One);
    assert_eq!(player.hand.len(), 1);
    assert_eq!(player.hand[0].name, "Forest");
    assert_eq!(player.graveyard[0].name, "Drifting Meadow");
    assert_eq!(player.battlefield[4].card.name, "Drifting Meadow");
    assert!(player.battlefield[4].tapped);
    assert_eq!(
        player.battlefield[..4]
            .iter()
            .filter(|land| land.tapped)
            .count(),
        2
    );
}

fn hand_prompt(client: &mut Client, card: i32) -> (i32, Vec<Object>) {
    assert_eq!(next_call(client).method, "updateButtons");
    let call = next_call(client);
    assert_eq!(call.method, "getAbilityToPlay");
    let args = call.object_arguments().unwrap();
    assert!(matches!(args[0].as_deref(), Some(Value::Record(reference))
        if reference.field("id") == Some(&Value::Integer(card))));
    let Some(Value::List(options)) = args[1].as_deref() else {
        panic!("expected hand actions");
    };
    assert!(matches!(options.as_slice(), [Some(first), Some(second)]
        if matches!(first.as_ref(), Value::SpellAbility(_))
        && matches!(second.as_ref(), Value::SpellAbility(_))));
    assert!(args[2].is_none());
    (call.id, options.clone())
}

#[test]
fn remote_cycling_can_respond_on_the_other_players_turn() {
    let catalog = Catalog::installed().unwrap();
    let mut viewer = Player::default();
    viewer
        .hand
        .push(parse_card(catalog.get("Drifting Meadow").unwrap()).unwrap());
    let forest = parse_card(include_str!("../fixtures/cards/forest.txt")).unwrap();
    for _ in 0..2 {
        viewer.put_in_play(forest.clone());
    }
    let mut game = Game::new([Player::default(), viewer]);
    game.phase = Phase::Main1;
    let card = i32::try_from(game.player(Seat::Two).hand[0].game_id.unwrap().get()).unwrap();
    let (_, info) = match_fixture();
    let (mut server, mut client, peer, _) = link();
    let mut host = HostedMatch::start_with_remote_priority(
        &mut server,
        peer,
        &mut game,
        &info,
        policies(),
        SEED,
    )
    .unwrap();
    let mut view = MatchView::default();
    assert_eq!(receive(&mut client, &mut view), MatchNotice::Snapshot);
    assert_eq!(receive(&mut client, &mut view), MatchNotice::Opened);
    host.step(&mut server).unwrap();
    assert_delta(&mut client, &mut view, 1);
    host.step(&mut server).unwrap();
    assert_priority_prompt(&mut client);
    send_input(
        &mut host,
        &mut server,
        &mut client,
        GuiEvent::with_card_selection(30, card).unwrap(),
    );
    assert_delta(&mut client, &mut view, 2);
    assert_prioritized(&view, Seat::Two);
    drop(host);
    assert_eq!(game.active, Seat::One);
    assert_eq!(game.stack_size(), 1);
    assert!(game.player(Seat::Two).hand.is_empty());
    assert_eq!(game.player(Seat::Two).graveyard[0].name, "Drifting Meadow");
    assert!(
        game.player(Seat::Two)
            .battlefield
            .iter()
            .all(|body| body.tapped)
    );
}

#[test]
fn remote_land_selection_plays_the_chosen_physical_face() {
    let catalog = Catalog::installed().unwrap();
    let mut viewer = Player::default();
    viewer
        .hand
        .push(parse_card(catalog.get("Barkchannel Pathway").unwrap()).unwrap());
    let mut game = Game::with_starting_player([Player::default(), viewer], Seat::Two);
    game.phase = Phase::Main1;
    let card_id = game.player(Seat::Two).hand[0].game_id.unwrap();
    let (_, info) = match_fixture();
    let (mut server, mut client, peer, _) = link();
    let mut host = HostedMatch::start_with_remote_priority(
        &mut server,
        peer,
        &mut game,
        &info,
        policies(),
        SEED,
    )
    .unwrap();
    let mut view = MatchView::default();
    assert_eq!(receive(&mut client, &mut view), MatchNotice::Snapshot);
    assert_eq!(receive(&mut client, &mut view), MatchNotice::Opened);
    host.step(&mut server).unwrap();
    assert_priority_prompt(&mut client);
    let card = i32::try_from(card_id.get()).unwrap();
    send_input(
        &mut host,
        &mut server,
        &mut client,
        GuiEvent::with_card_selection(30, card).unwrap(),
    );
    let (id, options) = hand_prompt(&mut client, card);
    client
        .send(&Event::Reply {
            id,
            value: options[1].clone(),
        })
        .unwrap();
    host.poll_peer(&mut server).unwrap();
    host.step(&mut server).unwrap();
    assert_delta(&mut client, &mut view, 1);
    drop(host);
    let placed = &game.player(Seat::Two).battlefield[0].card;
    assert_eq!(placed.game_id, Some(card_id));
    assert_eq!(placed.name, "Tidechannel Pathway");
}

fn distribution(blocker: Object, blocked_damage: i32, trample_damage: i32) -> Object {
    Some(Arc::new(Value::Map(vec![
        (blocker, Some(Arc::new(Value::Integer(blocked_damage)))),
        (None, Some(Arc::new(Value::Integer(trample_damage)))),
    ])))
}

fn battlefield_card(game: &Game, seat: Seat, index: usize) -> i32 {
    i32::try_from(
        game.player(seat).battlefield[index]
            .card
            .game_id
            .unwrap()
            .get(),
    )
    .unwrap()
}

fn bands(view: &MatchView) -> &[CombatBand] {
    let state = view.state().unwrap();
    let Some(StateProperty::Combat(bands)) =
        state.property(state.game_key().unwrap(), "CombatView")
    else {
        panic!("missing combat view")
    };
    bands
}

fn assert_combat_prompt(client: &mut Client) {
    assert_eq!(next_call(client).method, "setSelection");
    assert_priority_prompt(client);
    assert_eq!(next_call(client).method, "showCombat");
}

fn assert_prioritized(view: &MatchView, holder: Seat) {
    let state = view.state().unwrap();
    for seat in [Seat::One, Seat::Two] {
        assert_eq!(
            state.property(DeltaKey::Player(seat as i32), "HasPriority"),
            Some(&StateProperty::Data(Arc::new(Value::Boolean(
                seat == holder
            )))),
            "expected {holder:?} to have priority at sequence {}",
            state.sequence(),
        );
    }
}

fn stack_choices(client: &mut Client) -> Vec<Object> {
    let call = next_call(client);
    assert_eq!(call.method, "setSelection");
    let objects = call.object_arguments().unwrap();
    let Some(Value::Record(selection)) = objects[0].as_deref() else {
        panic!("expected target selection");
    };
    let Some(Value::List(targets)) = selection.field("targets") else {
        panic!("expected stack choices");
    };
    assert!(
        matches!(targets.as_slice(), [Some(item)] if matches!(item.as_ref(), Value::StackItem(_)))
    );
    assert_priority_prompt(client);
    targets.clone()
}

fn button(method: &str) -> GuiEvent {
    GuiEvent {
        id: 90,
        method: method.into(),
        arguments: Arguments::Inline(InlineArguments::from_objects(&[]).unwrap()),
    }
}

fn send_input(host: &mut HostedMatch, server: &mut Server, client: &mut Client, event: GuiEvent) {
    client.send(&Event::Gui(event)).unwrap();
    host.poll_peer(server).unwrap();
    host.step(server).unwrap();
}

fn assert_priority_prompt(client: &mut Client) {
    assert_eq!(next_call(client).method, "showPromptMessage");
    assert_eq!(next_call(client).method, "updateButtons");
}

fn assert_target_prompt(client: &mut Client, target_id: i32) {
    let call = next_call(client);
    assert_eq!(call.method, "setSelection");
    let objects = call.object_arguments().unwrap();
    let Some(Value::Record(selection)) = objects[0].as_deref() else {
        panic!("expected target selection");
    };
    assert_eq!(selection.field("min"), Some(&Value::Integer(1)));
    assert_eq!(selection.field("max"), Some(&Value::Integer(1)));
    let Some(Value::List(cards)) = selection.field("cards") else {
        panic!("missing the selectable cards");
    };
    assert!(matches!(cards.as_slice(), [Some(card)]
        if matches!(card.as_ref(), Value::Record(reference)
            if reference.field("id") == Some(&Value::Integer(target_id)))));
    assert_priority_prompt(client);
}
