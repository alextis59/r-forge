use forge_native::{
    duel::AiPolicy,
    game::{
        Card, Game, GameEndReason, MatchExit, Outcome, Phase, Player, PlayerResult, Seat,
        Seat::{One, Three, Two},
    },
    netplay::{
        Event, JavaString,
        client::{Client, Login, MatchNotice, MatchView, Notice},
        gui::{
            GuiEvent,
            delta::{ChecksumMode, ChecksumStatus, StateProperty},
        },
        lobby::ConnectionId,
        match_host::{HostedTable, TableMatchInfo},
        object_stream::Value,
        server::{Receive, Server},
    },
};
use std::{
    net::SocketAddr,
    time::{Duration, Instant},
};

fn game(active: Seat) -> Game<'static> {
    let mut players = vec![Player::default(); 3];
    for player in &mut players {
        player.library = vec![Card::plain("Library card"); 10];
    }
    let mut game = Game::before_table_play(players, active, &[None; 3]).unwrap();
    game.phase = Phase::Main1;
    game
}

fn match_info<'a>(players: &'a [JavaString], title: &'a JavaString) -> TableMatchInfo<'a> {
    TableMatchInfo {
        id: 1,
        title,
        players,
        local_players: &[One],
    }
}

fn assert_host_left(host: &HostedTable<'_, '_>) {
    assert_eq!(host.game().end_reason(), Some(GameEndReason::AllHumansLost));
    assert_eq!(host.game().outcome, Outcome::Win(Two));
    assert_eq!(host.game().player_result(One), Some(PlayerResult::Lost));
    for seat in [Two, Three] {
        assert_eq!(host.game().player_result(seat), Some(PlayerResult::Won));
    }
    assert_eq!(host.game().priority_player(), None);
}

#[test]
fn letThePlayerWatchTheRemainingAiPlayersAndEndTheGameWhenTheyLeave() {
    let players = ["Local", "AI 1", "AI 2"].map(JavaString::from);
    let title = "Local match".into();
    let mut game = game(One);
    let mut server = Server::default();
    let mut host =
        HostedTable::start(&mut server, &mut game, match_info(&players, &title), &[]).unwrap();
    assert_eq!(host.concede_or_leave(&mut server).unwrap(), MatchExit::Stay);
    assert_eq!(host.game().outcome, Outcome::InProgress);
    assert_eq!(host.game().end_reason(), None);
    assert_eq!(host.game().player_result(One), Some(PlayerResult::Lost));
    assert_eq!(host.game().priority_player(), Some(Two));

    assert_eq!(
        host.tick(&mut server, AiPolicy::default()).unwrap(),
        Outcome::InProgress
    );
    assert_eq!(host.game().priority_player(), Some(Three));
    assert_eq!(host.concede_or_leave(&mut server).unwrap(), MatchExit::Stay);
    assert_host_left(&host);
    assert_eq!(
        host.concede_or_leave(&mut server).unwrap(),
        MatchExit::Close
    );
}

fn connect(server: &mut Server) -> (Client, ConnectionId) {
    let address = server.start(SocketAddr::from(([127, 0, 0, 1], 0))).unwrap();
    let client = Client::connect(
        address,
        Login {
            username: "Remote".into(),
            version: Some("2.0.16".into()),
            avatar: 0,
            sleeve: 0,
            mobile: false,
        },
    )
    .unwrap();
    let (peer, _) = server.accept().unwrap().expect("remote connection");
    assert!(matches!(
        server.receive(peer).unwrap(),
        Receive::Event(Event::Login { username: Some(name), .. }) if name == "Remote".into()
    ));
    (client, peer)
}

fn next_call(client: &mut Client) -> GuiEvent {
    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        assert!(Instant::now() < deadline, "missing remote match update");
        match client.poll() {
            Some(Notice::Received(Event::Gui(event))) => return event,
            Some(Notice::ConnectionClosed) => panic!("remote connection closed"),
            _ => std::thread::yield_now(),
        }
    }
}

fn receive(client: &mut Client, view: &mut MatchView) -> MatchNotice {
    let call = next_call(client);
    view.receive(client, call, ChecksumMode::Sampled).unwrap()
}

fn assert_pass_button(client: &mut Client, enabled: bool) {
    let buttons = next_call(client);
    assert_eq!(buttons.method, "updateButtons");
    let args = buttons.object_arguments().unwrap();
    assert_eq!(args[1].as_deref(), Some(&Value::Text("Pass".into())));
    assert_eq!(args[3].as_deref(), Some(&Value::Boolean(enabled)));
}

fn assert_game_over(view: &MatchView, over: bool) {
    let state = view.state().unwrap();
    assert_eq!(
        matches!(
            state.property(state.game_key().unwrap(), "GameOver"),
            Some(StateProperty::Data(value)) if **value == Value::Boolean(true)
        ),
        over
    );
}

#[test]
fn releaseAWaitingRemotePlayerWhenTheHostLeaves() {
    let players = ["Local", "Remote", "AI"].map(JavaString::from);
    let title = "Network match".into();
    let mut game = game(Two);
    let mut server = Server::default();
    let (mut client, peer) = connect(&mut server);
    let mut host = HostedTable::start(
        &mut server,
        &mut game,
        match_info(&players, &title),
        &[(Two, peer)],
    )
    .unwrap();
    let mut view = MatchView::default();
    assert_eq!(receive(&mut client, &mut view), MatchNotice::Snapshot);
    assert_eq!(receive(&mut client, &mut view), MatchNotice::Opened);
    assert_eq!(view.opened_for(), &[Two as i32]);
    assert_eq!(next_call(&mut client).method, "showPromptMessage");
    assert_pass_button(&mut client, true);

    assert_eq!(host.concede_or_leave(&mut server).unwrap(), MatchExit::Stay);
    assert_eq!(host.game().priority_player(), Some(Two));
    assert!(matches!(
        receive(&mut client, &mut view),
        MatchNotice::Delta {
            skipped: 0,
            checksum: ChecksumStatus::Match { .. },
        }
    ));
    assert_game_over(&view, false);

    assert_eq!(host.concede_or_leave(&mut server).unwrap(), MatchExit::Stay);
    assert_host_left(&host);
    assert!(matches!(
        receive(&mut client, &mut view),
        MatchNotice::Delta {
            skipped: 0,
            checksum: ChecksumStatus::Match { .. },
        }
    ));
    assert_game_over(&view, true);
    assert_pass_button(&mut client, false);
    assert_eq!(receive(&mut client, &mut view), MatchNotice::Ended);
}
