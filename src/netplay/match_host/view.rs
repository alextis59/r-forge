mod combat_view;
mod details;

use super::{MatchInfo, SnapshotInfo, combat::Declaration, priority::RemotePriority};
use crate::{
    game::{Card, CombatStep, Controller, Game, InPlay, Outcome, Phase, Seat, Target},
    netplay::{
        gui::{delta::DeltaKey, game_view::GameSnapshot},
        invalid,
        object_stream::{
            CardState, Class, EnumClass, EnumMap, EnumValue, Object, ObjectReference,
            TrackableFields, TrackedView, Value, wire_record,
        },
    },
};
use std::{io, sync::Arc};

pub(super) fn snapshot(
    game: &Game,
    info: &MatchInfo,
    sequence: i64,
    remote: Option<&RemotePriority>,
) -> io::Result<GameSnapshot> {
    let info = SnapshotInfo {
        id: info.id,
        title: &info.title,
        players: &info.players,
        viewer: info.viewer,
    };
    build_snapshot(game, &info, sequence, remote)
}

pub(super) fn build_snapshot(
    game: &Game,
    info: &SnapshotInfo<'_>,
    sequence: i64,
    remote: Option<&RemotePriority>,
) -> io::Result<GameSnapshot> {
    DeltaKey::Game(info.id).to_wire()?;
    let seats = game.seats();
    if seats.len() != info.players.len() || !seats.contains(&info.viewer) {
        return Err(invalid("snapshot roster does not match the game"));
    }
    let links = details::Links::from_game(game)?;
    let holder = remote.and_then(|remote| remote.holder(game));
    let players: Vec<_> = seats
        .iter()
        .map(|&seat| player(game, info, seat, &links, holder))
        .collect::<io::Result<_>>()?;
    for (reference, player) in links.players.iter().zip(&players) {
        reference.bind(player);
    }
    let constructed = seats
        .iter()
        .all(|&seat| game.player(seat).commanders.is_empty());
    let declaration = remote.and_then(|remote| remote.combat.as_ref());
    let selected_phase = declaration.map_or_else(|| phase(game), Declaration::phase);
    let in_combat = matches!(game.phase, Phase::Combat | Phase::CombatEnd);
    let combat = if seats.len() > 2 && in_combat {
        Some(combat_view::table_combat(game, &players, &links.players)?)
    } else if remote.is_some() && in_combat {
        Some(combat_view::combat(
            game,
            &players,
            &links.players,
            declaration,
        )?)
    } else {
        None
    };
    let mut props = vec![
        ("Title", obj(Value::Text(info.title.clone()))),
        (
            "GameType",
            enum_value(
                EnumClass::GameType,
                if constructed {
                    "Constructed"
                } else {
                    "Commander"
                },
            ),
        ),
        (
            "Turn",
            obj(Value::Integer(
                i32::try_from(game.turn).map_err(io::Error::other)?,
            )),
        ),
        ("PlayerTurn", links.player(game.active)),
        ("Phase", enum_value(EnumClass::PhaseType, selected_phase)),
        (
            "Players",
            collection(players.into_iter().map(Some).collect()),
        ),
        ("Stack", stack(game, info, &links)?),
    ];
    if let Some(combat) = combat {
        props.push(("CombatView", combat));
    }
    if game.outcome != Outcome::InProgress {
        props.extend([
            ("GameOver", obj(Value::Boolean(true))),
            ("MatchOver", obj(Value::Boolean(true))),
        ]);
        if let Outcome::Win(seat) = game.outcome {
            props.push((
                "WinningPlayerName",
                obj(Value::Text(info.players[seat as usize].clone())),
            ));
        }
    }
    Ok(GameSnapshot::from_view(fields(info.id, props), sequence))
}

fn player(
    game: &Game,
    info: &SnapshotInfo<'_>,
    seat: Seat,
    links: &details::Links,
    holder: Option<Seat>,
) -> io::Result<Arc<Value>> {
    let p = game.player(seat);
    let cards = |zone, iter: &[Card]| -> io::Result<Object> {
        Ok(collection(
            iter.iter()
                .map(|card| view_card(game, card, None, info.viewer, seat, zone, links))
                .collect::<io::Result<_>>()?,
        ))
    };
    let library = collection(
        p.library
            .iter()
            .rev()
            .map(|card| view_card(game, card, None, info.viewer, seat, "Library", links))
            .collect::<io::Result<_>>()?,
    );
    let battlefield = collection(
        p.battlefield_including_phased()
            .map(|body| {
                view_card(
                    game,
                    &body.card,
                    Some(body),
                    info.viewer,
                    seat,
                    "Battlefield",
                    links,
                )
            })
            .collect::<io::Result<_>>()?,
    );
    let mut props = vec![
        (
            "Name",
            obj(Value::Text(info.players[seat as usize].clone())),
        ),
        ("Life", obj(Value::Integer(p.life))),
        ("IsAI", obj(Value::Boolean(p.controller == Controller::Ai))),
        (
            "Opponents",
            collection(
                game.opponents(seat)
                    .map(|other| links.player(other))
                    .collect(),
            ),
        ),
        ("Hand", cards("Hand", &p.hand)?),
        ("Library", library),
        ("Battlefield", battlefield),
        ("Graveyard", cards("Graveyard", &p.graveyard)?),
        ("Exile", cards("Exile", &p.exile)?),
        ("Command", cards("Command", &p.command_zone)?),
    ];
    if let Some(holder) = holder {
        props.push(("HasPriority", obj(Value::Boolean(seat == holder))));
    }
    let chooser = game.decision_controller(seat);
    if chooser != seat {
        props.push(("MindSlaveMaster", links.player(chooser)));
    }
    if let Some(children) = links.children(DeltaKey::Player(seat as i32)) {
        props.push(("AttachedCards", Some(children)));
    }
    Ok(Arc::new(Value::TrackedView(Arc::new(TrackedView::Player(
        fields(seat as i32, props),
    )))))
}

fn view_card(
    game: &Game,
    card: &Card,
    body: Option<&InPlay>,
    viewer: Seat,
    controller: Seat,
    zone: &str,
    links: &details::Links,
) -> io::Result<Object> {
    let id = card_id(card)?;
    DeltaKey::CardState {
        card: id,
        ordinal: 0,
    }
    .to_wire()?;
    let owner = card.owner.unwrap_or(controller);
    let visible = match zone {
        "Library" => false,
        "Hand" => {
            card.revealed_in_hand
                || game.can_view_hand(viewer, controller)
                || game.shared_partner(viewer) == Some(controller)
        }
        "Exile" => {
            !card.face_down
                || card.draw_exile_link.is_some_and(|link| {
                    game.seats()
                        .iter()
                        .any(|&seat| game.can_view_hand(viewer, seat) && link.visible_to(seat))
                })
        }
        _ => !card.face_down || game.can_view_hand(viewer, controller),
    };
    let name = if visible {
        card.game_name().into_owned()
    } else {
        String::new()
    };
    let name = obj(Value::Text(name.as_str().into()));
    let mut state_props = vec![("Name", name.clone())];
    if visible
        && !card.intrinsic_abilities_removed
        && let Some(oracle) = card
            .script
            .lines()
            .find_map(|line| line.strip_prefix("Oracle:"))
        && !oracle.is_empty()
    {
        let oracle = oracle.replace("\\n", "\r\n\r\n");
        let text = obj(Value::Text(oracle.as_str().into()));
        state_props.push(("OracleText", text.clone()));
        state_props.push(("AbilityText", text));
    }
    let stats = body.and_then(InPlay::signed_power_toughness);
    if let Some((power, toughness)) = stats {
        state_props.push((
            "Power",
            obj(Value::Integer(
                i32::try_from(power).map_err(io::Error::other)?,
            )),
        ));
        state_props.push((
            "Toughness",
            obj(Value::Integer(
                i32::try_from(toughness).map_err(io::Error::other)?,
            )),
        ));
    }
    if let Some(body) = body {
        let keywords = body.keywords();
        let damage_keywords = [
            (keywords.trample, "TRAMPLE", "Trample"),
            (body.has_deathtouch(), "DEATHTOUCH", "Deathtouch"),
            (keywords.infect, "INFECT", "Infect"),
        ];
        if damage_keywords.iter().any(|&(enabled, _, _)| enabled) {
            state_props.push(("Keywords", keyword_collection(&damage_keywords)));
        }
    }
    let state = CardState {
        fields: fields(id, state_props),
        foil_index: -1,
        state: enum_value(EnumClass::CardStateName, "Original"),
    };
    let mut props = vec![
        ("Name", name),
        ("Owner", links.player(owner)),
        ("Controller", links.player(controller)),
        ("Zone", enum_value(EnumClass::ZoneType, zone)),
        ("Facedown", obj(Value::Boolean(card.face_down))),
        ("CurrentState", obj(Value::CardState(state))),
    ];
    if zone == "Exile" && card.face_down && visible {
        props.push(("PlayerMayLook", collection(vec![links.player(viewer)])));
    }
    if card.is_token {
        props.push(("Token", obj(Value::Boolean(true))));
    }
    if let Some(parent) = links.parent(id) {
        props.push(("EntityAttachedTo", Some(parent)));
    }
    if let Some(children) = links.children(DeltaKey::Card(id)) {
        props.push(("AttachedCards", Some(children)));
    }
    if let Some(body) = body {
        props.extend([
            ("Tapped", obj(Value::Boolean(body.tapped))),
            ("Sickness", obj(Value::Boolean(body.summoning_sick))),
            ("Attacking", obj(Value::Boolean(body.is_attacking()))),
            ("Blocking", obj(Value::Boolean(body.is_blocking()))),
        ]);
        if game.player(controller).is_permanent_phased_out(body.id) {
            props.push(("PhasedOut", obj(Value::Boolean(true))));
        }
        if let Some(counters) = details::counters(body) {
            props.push(("Counters", Some(counters)));
        }
        let shields = body.regeneration_shields();
        if shields > 0 {
            props.push(("ShieldCount", obj(Value::Integer(i32::from(shields)))));
        }
        if let Some((_, toughness)) = stats {
            let marked = i32::try_from(body.marked_damage()).map_err(io::Error::other)?;
            let lethal = i32::try_from(toughness)
                .map_err(io::Error::other)?
                .saturating_sub(marked);
            if marked != 0 {
                props.push(("Damage", obj(Value::Integer(marked))));
            }
            props.push(("LethalDamage", obj(Value::Integer(lethal))));
        }
    }
    let view = Arc::new(Value::TrackedView(Arc::new(TrackedView::Card {
        fields: fields(id, props),
        zone_text: Some("".into()),
    })));
    links.bind_card(id, &view);
    Ok(Some(view))
}

fn keyword_collection(keywords: &[(bool, &str, &str)]) -> Object {
    let entries = keywords
        .iter()
        .filter(|&&(enabled, _, _)| enabled)
        .map(|&(_, name, title)| {
            let key = enum_value(EnumClass::Keyword, name);
            let title = obj(Value::Text(title.into()));
            let keyword = wire_record(
                Class::DefaultKeywordView,
                vec![
                    key.clone(),
                    title.clone(),
                    obj(Value::Text("".into())),
                    title,
                ],
            );
            (
                key,
                obj(Value::Set {
                    ordered: true,
                    entries: vec![keyword],
                }),
            )
        })
        .collect();
    wire_record(
        Class::KeywordCollectionView,
        vec![obj(Value::SetMultimap {
            factory: wire_record(Class::LinkedHashSetSupplier, vec![obj(Value::Integer(2))]),
            backing_map: obj(Value::Map(entries)),
        })],
    )
}

pub(super) fn card_id(card: &Card) -> io::Result<i32> {
    let id = card
        .game_id
        .ok_or_else(|| invalid("match card has no game ID"))?;
    i32::try_from(id.get()).map_err(io::Error::other)
}

pub(super) fn stack_item_id(key: Target) -> io::Result<i32> {
    let (serial, kind) = match key {
        Target::Spell(id) => (id, 0),
        Target::Ability(id) => (id, 1),
        _ => return Err(invalid("expected the identity of a stack item")),
    };
    // Spell and ability counters are independent in the engine.
    let id = serial
        .checked_mul(2)
        .and_then(|id| id.checked_add(kind))
        .ok_or_else(|| invalid("stack view ID overflow"))?;
    i32::try_from(id).map_err(io::Error::other)
}

fn stack(game: &Game, info: &SnapshotInfo<'_>, links: &details::Links) -> io::Result<Object> {
    let mut entries: Vec<(Target, Object)> = Vec::new();
    for (controller, key) in game.stack_targets() {
        let id = stack_item_id(key)?;
        DeltaKey::StackItem(id).to_wire()?;
        let mut props = vec![("ActivatingPlayer", links.player(controller))];
        if let Target::Spell(serial) = key {
            let (card, target) = game
                .spell_on_stack(serial)
                .ok_or_else(|| invalid("missing stack spell"))?;
            props.push((
                "SourceCard",
                view_card(game, card, None, info.viewer, controller, "Stack", links)?,
            ));
            if !card.face_down || game.can_view_hand(info.viewer, controller) {
                props.push((
                    "Description",
                    obj(Value::Text(card.game_name().as_ref().into())),
                ));
            }
            match target {
                Target::Player(seat) => {
                    props.push(("TargetPlayers", collection(vec![links.player(seat)])));
                }
                Target::Creature { controller, id } => {
                    if let Some(body) = game
                        .player(controller)
                        .battlefield
                        .iter()
                        .find(|b| b.id == id)
                    {
                        let card = view_card(
                            game,
                            &body.card,
                            Some(body),
                            info.viewer,
                            controller,
                            "Battlefield",
                            links,
                        )?;
                        props.push(("TargetCards", collection(vec![card])));
                    }
                }
                Target::Graveyard {
                    owner,
                    first,
                    second,
                } => {
                    let mut targets = Vec::new();
                    for target in [Some(first), second].into_iter().flatten() {
                        if let Some(card) = game
                            .player(owner)
                            .graveyard
                            .iter()
                            .find(|c| c.graveyard_id == Some(target))
                        {
                            targets.push(view_card(
                                game,
                                card,
                                None,
                                info.viewer,
                                owner,
                                "Graveyard",
                                links,
                            )?);
                        }
                    }
                    props.push(("TargetCards", collection(targets)));
                }
                Target::Spell(_) | Target::Ability(_) => {
                    if let Some((_, item)) = entries.iter().find(|(key, _)| *key == target) {
                        props.push(("TargetStackItems", collection(vec![item.clone()])));
                    }
                }
                _ => {}
            }
        }
        entries.push((key, obj(Value::StackItem(fields(id, props)))));
    }
    Ok(collection(
        entries.into_iter().rev().map(|(_, item)| item).collect(),
    ))
}

pub(super) fn fields(id: i32, props: Vec<(&str, Object)>) -> TrackableFields {
    TrackableFields {
        id,
        version: 0,
        copying_properties: false,
        properties: obj(Value::EnumMap(EnumMap {
            class: EnumClass::TrackableProperty,
            entries: props
                .into_iter()
                .map(|(name, val)| (enum_value(EnumClass::TrackableProperty, name), val))
                .collect(),
        })),
    }
}

fn player_ref(refs: &[ObjectReference], seat: Seat) -> Object {
    obj(Value::Reference(refs[seat as usize].clone()))
}

fn obj(value: Value) -> Object {
    Some(Arc::new(value))
}

fn enum_value(class: EnumClass, name: &str) -> Object {
    obj(Value::Enum(EnumValue {
        class,
        name: name.into(),
    }))
}

pub(super) fn collection(objects: Vec<Object>) -> Object {
    obj(Value::TrackableCollection(obj(Value::List(objects))))
}

fn phase(game: &Game) -> &'static str {
    match game.phase {
        Phase::Restarted | Phase::Upkeep => "UPKEEP",
        Phase::Draw => "DRAW",
        Phase::Main1 => "MAIN1",
        Phase::Combat => match game.combat_step {
            CombatStep::Begin => "COMBAT_BEGIN",
            CombatStep::DeclareAttackers => "COMBAT_DECLARE_ATTACKERS",
            CombatStep::DeclareBlockers => "COMBAT_DECLARE_BLOCKERS",
            CombatStep::FirstStrikeDamage => "COMBAT_FIRST_STRIKE_DAMAGE",
            CombatStep::Damage => "COMBAT_DAMAGE",
        },
        Phase::CombatEnd => "COMBAT_END",
        Phase::Main2 => "MAIN2",
        Phase::End => "END_OF_TURN",
    }
}
