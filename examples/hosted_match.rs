use forge_native::{
    catalog::Catalog,
    deck::DeckList,
    duel::{AiPolicy, parse_card, prepare_deck_match},
    game::{Attack, Game, Outcome, Phase, Player, Seat, card_identity::PlayerZone},
    netplay::{
        Event,
        match_host::{HostedMatch, MatchInfo, MatchSession, SeatConnection},
        server::{Receive, Server},
        text::for_display,
    },
};
use std::{
    io,
    net::SocketAddr,
    thread,
    time::{Duration, Instant},
};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let port_file = std::env::args_os()
        .nth(1)
        .ok_or("expected the loopback port file")?;
    let mode = std::env::args_os().nth(2);
    let remote_priority = mode
        .as_deref()
        .is_some_and(|arg| arg == "--remote-priority");
    let remote_combat = mode.as_deref().is_some_and(|arg| arg == "--remote-combat");
    let remote_damage = mode.as_deref().is_some_and(|arg| arg == "--remote-damage");
    let remote_hand = mode.as_deref().is_some_and(|arg| arg == "--remote-hand");
    let catalog = Catalog::installed()?;
    let deck = |name| -> Result<_, Box<dyn std::error::Error>> {
        let script = catalog.get(name).ok_or("missing fixture card")?;
        Ok(DeckList::new(name, vec![parse_card(script)?; 10]))
    };
    let policies = [AiPolicy::default(); 2];
    let seed = 59;
    let opponent_land = if remote_priority {
        "Plains"
    } else {
        "Mountain"
    };
    let decks = [deck(opponent_land)?, deck("Forest")?];
    let mut game = if remote_combat || remote_damage || remote_hand {
        let [local, mut remote] = decks.map(|deck| {
            let mut player = Player::default();
            player.library = deck.main;
            player
        });
        if remote_hand {
            let meadow = parse_card(
                catalog
                    .get("Drifting Meadow")
                    .ok_or("missing cycling land")?,
            )?;
            let plains = parse_card(catalog.get("Plains").ok_or("missing basic land")?)?;
            remote.hand = vec![meadow; 2];
            for _ in 0..4 {
                remote.put_in_play(plains.clone());
            }
            let mut game = Game::with_starting_player([local, remote], Seat::Two);
            game.phase = Phase::Main1;
            game
        } else {
            combat_fixture(&catalog, local, remote, remote_damage)?
        }
    } else {
        prepare_deck_match(decks, seed, policies)?
    };
    if remote_priority {
        for (seat, zone, name) in [
            (Seat::One, PlayerZone::Hand, "Elite Vanguard"),
            (Seat::Two, PlayerZone::Hand, "Counterspell"),
            (Seat::Two, PlayerZone::Hand, "Shock"),
            (Seat::Two, PlayerZone::Battlefield, "Mountain"),
            (Seat::Two, PlayerZone::Battlefield, "Island"),
            (Seat::Two, PlayerZone::Battlefield, "Island"),
        ] {
            let script = catalog.get(name).ok_or("missing fixture card")?;
            game.add_card_to_zone(seat, zone, parse_card(script)?);
        }
    }
    let mut server = Server::default();
    let address = server.start(SocketAddr::from(([127, 0, 0, 1], 0)))?;
    std::fs::write(port_file, format!("{}\n", address.port()))?;
    let deadline = Instant::now() + Duration::from_secs(30);
    let peer = loop {
        if let Some((id, _)) = server.accept()? {
            break id;
        }
        if Instant::now() >= deadline {
            return Err(io::Error::other("the loopback client did not connect").into());
        }
        thread::sleep(Duration::from_millis(5));
    };
    let remote = loop {
        match server.receive(peer)? {
            Receive::Event(Event::Login {
                username: Some(name),
                ..
            }) => break name,
            Receive::Idle if Instant::now() < deadline => continue,
            _ => return Err(io::Error::other("expected the remote login").into()),
        }
    };
    let display = for_display(Some(&remote), 64)
        .filter(|name| !name.0.is_empty())
        .ok_or("expected a nonempty login name")?;
    let info = MatchInfo {
        id: 1,
        title: "Local vs Remote".into(),
        players: ["Local AI".into(), display],
        viewer: Seat::Two,
    };
    let host = if remote_priority || remote_combat || remote_damage || remote_hand {
        HostedMatch::start_with_remote_priority(
            &mut server,
            peer,
            &mut game,
            &info,
            policies,
            seed,
        )?
    } else {
        HostedMatch::start(&mut server, peer, &mut game, &info, policies, seed)?
    };
    let mut session = MatchSession::new(host, &remote, Instant::now())?;
    while session.outcome() == Outcome::InProgress
        || matches!(session.connection(), SeatConnection::Waiting { .. })
    {
        session.tick(&mut server, Instant::now(), |address, _| {
            address.ip().is_loopback()
        })?;
        if matches!(session.connection(), SeatConnection::Waiting { .. })
            || session.waiting_for_input()
        {
            thread::sleep(Duration::from_millis(5));
        }
    }
    let outcome = session.outcome();
    drop(session);
    assert!(matches!(outcome, Outcome::Win(_)));
    let stats = server.byte_tracker().stats();
    println!(
        "Rust hosted a {}-turn match and sent {} deltas with zero send errors.",
        game.turn, stats.delta_frames
    );
    Ok(())
}

fn combat_fixture<'a>(
    catalog: &'a Catalog,
    mut local: Player<'a>,
    mut remote: Player<'a>,
    remote_damage: bool,
) -> Result<Game<'a>, Box<dyn std::error::Error>> {
    let (first, cards, copies) = if remote_damage {
        (
            Seat::Two,
            [
                (&mut local, "Air Elemental"),
                (&mut remote, "Abyssal Persecutor"),
            ],
            2,
        )
    } else {
        (
            Seat::One,
            [
                (&mut local, "Grizzly Bears"),
                (&mut remote, "Centaur Courser"),
            ],
            1,
        )
    };
    for (player, name) in cards {
        let script = catalog.get(name).ok_or("missing fixture card")?;
        let card = parse_card(script)?;
        for _ in 0..copies {
            player.put_in_play(card.clone());
        }
    }
    let mut game = Game::with_starting_player([local, remote], first);
    game.advance()?;
    game.advance()?;
    game.declare_attackers(&(0..copies).collect::<Vec<_>>(), |_| true)?;
    if remote_damage {
        game.declare_blocks_with_priority(&[
            Attack {
                attacker: 0,
                blockers: vec![0],
            },
            Attack {
                attacker: 1,
                blockers: vec![1],
            },
        ])?;
    }
    Ok(game)
}
