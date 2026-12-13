use forge_native::{
    catalog::Catalog,
    duel::{AiPolicy, parse_card},
    game::{Game, GameEvent, Outcome, Player, Seat},
    netplay::{
        gui::{
            PlayerInput,
            delta::{DeltaKey, DeltaState, StateProperty},
        },
        match_host::{EmbeddedCall, EmbeddedClient, EmbeddedMatch, EmbeddedUpdate, MatchInfo},
        object_stream::{Object, Value},
    },
};
use std::{
    collections::HashSet,
    io,
    sync::mpsc,
    thread::{self, ThreadId},
    time::Duration,
};

#[derive(Clone, Copy)]
struct Prompt {
    land: Option<i32>,
    ready_to_concede: bool,
}

impl Prompt {
    fn action(self) -> PlayerInput {
        if let Some(card) = self.land {
            PlayerInput::SelectCard(card)
        } else if self.ready_to_concede {
            PlayerInput::Concede
        } else {
            PlayerInput::Pass
        }
    }
}

struct RecordingClient<F> {
    decide: F,
    state: Option<DeltaState>,
    opened_for: Option<i32>,
    active_prompt: bool,
    full_states: usize,
    changed_states: usize,
    land: Option<i32>,
    before_land: Option<usize>,
    raw: Vec<GameEvent>,
    input_threads: HashSet<ThreadId>,
    request_threads: HashSet<ThreadId>,
    requests: usize,
    ended: bool,
}

impl<F: FnMut(Prompt) -> PlayerInput> EmbeddedClient for RecordingClient<F> {
    fn receive(&mut self, update: EmbeddedUpdate<'_>) -> io::Result<()> {
        match update {
            EmbeddedUpdate::Snapshot(snapshot) => {
                self.state = Some(DeltaState::from_snapshot(snapshot.clone())?);
                self.full_states += 1;
            }
            EmbeddedUpdate::Delta {
                state: delta,
                events,
            } => {
                let state = self.state.as_mut().expect("full state before deltas");
                assert_eq!(delta.sequence, state.sequence() + 1);
                assert_eq!(state.apply(delta)?, 0);
                let sample = delta
                    .checksum_properties
                    .as_ref()
                    .expect("checksummed update");
                assert_eq!(state.sampled_checksum(sample)?, delta.checksum);
                assert!(
                    delta.events.is_none(),
                    "embedded events have no serialized wrappers"
                );
                if !delta.updates.is_empty() || !delta.new_objects.is_empty() {
                    self.changed_states += 1;
                }
                self.raw.extend_from_slice(events);
            }
            EmbeddedUpdate::Gui(call) if call.method == "openView" => {
                let [Some(roster)] = call.arguments else {
                    panic!("expected a roster")
                };
                let Value::TrackableCollection(Some(players)) = roster.as_ref() else {
                    panic!("expected a player collection")
                };
                let Value::List(players) = players.as_ref() else {
                    panic!("expected a list of players")
                };
                let [Some(player)] = players.as_slice() else {
                    panic!("expected exactly one controlled player")
                };
                let Value::TrackedView(player) = player.as_ref() else {
                    panic!("expected a player view")
                };
                assert_eq!(
                    player.fields().property("IsAI"),
                    Some(&Value::Boolean(false))
                );
                self.opened_for = Some(player.fields().id);
            }
            EmbeddedUpdate::Gui(call) if call.method == "updateButtons" => {
                let Some(Value::Record(owner)) = call.arguments[0].as_deref() else {
                    panic!("expected a prompt owner")
                };
                assert_eq!(
                    owner.field("id"),
                    self.opened_for.map(Value::Integer).as_ref()
                );
                self.active_prompt = call.arguments[3].as_deref() == Some(&Value::Boolean(true));
            }
            EmbeddedUpdate::Gui(call) if call.method == "afterGameEnd" => self.ended = true,
            EmbeddedUpdate::Gui(_) => {}
        }
        Ok(())
    }

    fn request(&mut self, call: EmbeddedCall<'_>) -> io::Result<Object> {
        self.request_threads.insert(thread::current().id());
        self.requests += 1;
        assert_eq!(call.method, "getAbilityToPlay");
        assert_eq!(
            self.before_land,
            Some(self.changed_states),
            "the choice runs while selecting the card"
        );
        let [Some(host), Some(abilities), None] = call.arguments else {
            panic!("expected ability choice arguments")
        };
        let Value::Record(host) = host.as_ref() else {
            panic!("expected the land reference")
        };
        assert_eq!(host.field("id"), self.land.map(Value::Integer).as_ref());
        let Value::List(abilities) = abilities.as_ref() else {
            panic!("expected playable abilities")
        };
        let land = abilities.iter().find(|ability| {
            let Some(Value::SpellAbility(ability)) = ability.as_deref() else { panic!("expected a spell ability view") };
            let description = ability.property("Description");
            assert_eq!(ability.property("CanPlay"), Some(&Value::Boolean(true)));
            matches!(description, Some(Value::Text(text)) if !text.to_string().to_lowercase().contains("cycling"))
        }).expect("there is a legal land play");
        Ok(land.clone())
    }

    fn await_input(&mut self) -> io::Result<Option<PlayerInput>> {
        self.input_threads.insert(thread::current().id());
        assert!(
            self.active_prompt,
            "the GUI has presented a usable priority or combat prompt"
        );
        let player = self.opened_for.expect("openView reached the client");
        let state = self.state.as_ref().expect("game view");
        let game = state.game_key().expect("game identity");
        let main = matches!(state.property(game, "Phase"), Some(StateProperty::Data(value))
            if matches!(value.as_ref(), Value::Enum(phase) if phase.name == "MAIN1".into()));
        let mine = state.property(game, "PlayerTurn")
            == Some(&StateProperty::Reference(DeltaKey::Player(player)));
        let turn = match state.property(game, "Turn") {
            Some(StateProperty::Data(value)) => match value.as_ref() {
                Value::Integer(turn) => *turn,
                _ => panic!("expected a turn number"),
            },
            _ => panic!("missing turn number"),
        };
        let land = if self.land.is_none() && main && mine {
            match state.property(DeltaKey::Player(player), "Hand") {
                Some(StateProperty::Collection(hand)) => match hand.first() {
                    Some(DeltaKey::Card(id)) => Some(*id),
                    _ => None,
                },
                _ => None,
            }
        } else {
            None
        };
        let input = (self.decide)(Prompt {
            land,
            ready_to_concede: self.land.is_some() && turn >= 3,
        });
        if let PlayerInput::SelectCard(id) = input {
            assert_eq!(land, Some(id));
            self.land = Some(id);
            self.before_land = Some(self.changed_states);
        }
        Ok(Some(input))
    }
}

fn run_client(decide: impl FnMut(Prompt) -> PlayerInput) -> (HashSet<ThreadId>, HashSet<ThreadId>) {
    let catalog = Catalog::installed().unwrap();
    let player = |name| {
        let card = parse_card(catalog.get(name).unwrap()).unwrap();
        Player::opening_hand(vec![card; 40]).unwrap()
    };
    let mut game = Game::new([player("Drifting Meadow"), player("Plains")]);
    let info = MatchInfo {
        id: 7,
        title: "Local match".into(),
        players: ["Embedded".into(), "AI".into()],
        viewer: Seat::One,
    };
    let mut client = RecordingClient {
        decide,
        state: None,
        opened_for: None,
        active_prompt: false,
        full_states: 0,
        changed_states: 0,
        land: None,
        before_land: None,
        raw: Vec::new(),
        input_threads: HashSet::new(),
        request_threads: HashSet::new(),
        requests: 0,
        ended: false,
    };
    let mut host =
        EmbeddedMatch::start(&mut client, &mut game, &info, [AiPolicy::default(); 2], 7).unwrap();
    for _ in 0..500 {
        let before = client.land;
        if host.step(&mut client).unwrap() != Outcome::InProgress {
            break;
        }
        if before.is_none() && client.land.is_some() {
            assert_eq!(
                client.requests, 1,
                "the selection answered its nested request in the same step"
            );
        }
    }
    assert_eq!(host.outcome(), Outcome::Win(Seat::Two));
    assert!(client.ended);
    drop(host);
    assert_eq!(client.opened_for, Some(0));
    assert!(client.full_states >= 1);
    assert!(client.changed_states >= 2);
    assert_eq!(client.requests, 1);
    assert!(client.changed_states > client.before_land.unwrap());
    let [played] = game.player(Seat::One).battlefield.as_slice() else {
        panic!("one land on the battlefield")
    };
    let id = played.card.game_id.unwrap();
    assert_eq!(client.land, Some(i32::try_from(id.get()).unwrap()));
    assert_eq!(played.card.name, "Drifting Meadow");
    assert!(client.raw.contains(&GameEvent::LandPlayed {
        player: Seat::One,
        card: id
    }));
    assert!(client.raw.contains(&GameEvent::PlayerConceded(Seat::One)));
    let state = client.state.as_ref().unwrap();
    assert_eq!(
        state.property(DeltaKey::Player(0), "Battlefield"),
        Some(&StateProperty::Collection(vec![DeltaKey::Card(
            i32::try_from(id.get()).unwrap()
        )]))
    );
    assert!(
        matches!(state.property(state.game_key().unwrap(), "GameOver"), Some(StateProperty::Data(value)) if value.as_ref() == &Value::Boolean(true))
    );
    (client.input_threads, client.request_threads)
}

pub(super) fn verify_in_process_client() {
    thread::scope(|scope| {
        let (prompt_tx, prompt_rx) = mpsc::channel::<Prompt>();
        let (input_tx, input_rx) = mpsc::channel();
        let controller = scope.spawn(move || {
            for prompt in prompt_rx {
                if input_tx.send(prompt.action()).is_err() {
                    break;
                }
            }
            thread::current().id()
        });
        let (inputs, dialogs) = run_client(move |prompt| {
            prompt_tx.send(prompt).unwrap();
            input_rx.recv_timeout(Duration::from_secs(5)).unwrap()
        });
        let controller = controller.join().unwrap();
        assert!(!inputs.contains(&controller));
        assert!(!dialogs.contains(&controller));
    });
}

pub(super) fn verify_single_threaded_client() {
    let (input_thread, dialog_thread) = run_client(Prompt::action);
    let host = HashSet::from([thread::current().id()]);
    assert_eq!(input_thread, host);
    assert_eq!(dialog_thread, host);
}
