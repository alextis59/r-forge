use super::{card_id, fields, obj, player_ref};
use crate::{
    game::{CombatDefender, Game, InPlay, Seat, depths::PermanentRef},
    netplay::{
        gui::game_view,
        invalid,
        match_host::combat::Declaration,
        object_stream::{Object, ObjectReference, TrackedView, Value},
    },
};
use std::{io, sync::Arc};

pub(super) fn combat(
    game: &Game,
    players: &[Arc<Value>],
    refs: &[ObjectReference],
    declaration: Option<&Declaration>,
) -> io::Result<Object> {
    let active = game.active;
    let defending = active.opponent();
    let saved_blocks = game.block_declaration();
    let card = |seat: Seat, id: u64| battlefield_card(game, &players[seat as usize], seat, id);
    let mut combatants = Vec::new();
    for body in &game.player(active).battlefield {
        let target = match declaration {
            Some(Declaration::Attackers { attackers, .. }) => {
                let Some(&(_, defender)) = attackers.iter().find(|&&(id, _)| id == body.id) else {
                    continue;
                };
                defender
            }
            _ if body.is_attacking() => body.assigned_defender(),
            _ => continue,
        };
        let defender = match target {
            Some(
                CombatDefender::Planeswalker(permanent)
                | CombatDefender::Battle {
                    battle: permanent, ..
                },
            ) => {
                let Some(view) = card(permanent.controller, permanent.id)? else {
                    continue;
                };
                Some(view)
            }
            Some(CombatDefender::Player(seat)) => player_ref(refs, seat),
            None => player_ref(refs, defending),
        };
        let attacker = card(active, body.id)?;
        let (blocked, planned) = match declaration {
            Some(Declaration::Blockers { draft, .. }) => (&[][..], draft.blockers_of(body.id)),
            _ => (saved_blocks.blockers_of(body.id), &[][..]),
        };
        let blockers = |ids: &[u64]| -> io::Result<Object> {
            let cards = ids
                .iter()
                .map(|&id| card(defending, id))
                .collect::<io::Result<Vec<_>>>()?;
            Ok(group(cards.into_iter().flatten().map(Some).collect()))
        };
        combatants.push(Combatant {
            attacker,
            defender,
            blocked: blockers(blocked)?,
            planned: blockers(planned)?,
        });
    }
    Ok(combat_fields(combatants))
}

pub(super) fn table_combat(
    game: &Game,
    players: &[Arc<Value>],
    refs: &[ObjectReference],
) -> io::Result<Object> {
    let card = |permanent: PermanentRef| {
        let seat = permanent.controller;
        battlefield_card(game, &players[seat as usize], seat, permanent.id)
    };
    let mut combatants = Vec::new();
    for fight in game.table_fights() {
        if !game
            .permanent_by_ref(fight.attack.attacker)
            .is_some_and(InPlay::is_attacking)
        {
            continue;
        }
        let Some(attacker) = card(fight.attack.attacker)? else {
            continue;
        };
        let defender = match fight.attack.defender {
            CombatDefender::Player(seat) => player_ref(refs, seat),
            CombatDefender::Planeswalker(permanent)
            | CombatDefender::Battle {
                battle: permanent, ..
            } => {
                let Some(view) = card(permanent)? else {
                    continue;
                };
                Some(view)
            }
        };
        let blocked = fight
            .blockers
            .iter()
            .copied()
            .filter(|&blocker| {
                game.permanent_by_ref(blocker)
                    .is_some_and(InPlay::is_blocking)
            })
            .map(card)
            .collect::<io::Result<Vec<_>>>()?;
        combatants.push(Combatant {
            attacker: Some(attacker),
            defender,
            blocked: group(blocked.into_iter().flatten().map(Some).collect()),
            planned: group(Vec::new()),
        });
    }
    Ok(combat_fields(combatants))
}

struct Combatant {
    attacker: Object,
    defender: Object,
    blocked: Object,
    planned: Object,
}

fn combat_fields(combatants: Vec<Combatant>) -> Object {
    let mut attackers_with_defenders = Vec::new();
    let mut attackers_with_blockers = Vec::new();
    let mut attackers_with_planned = Vec::new();
    let mut bands_with_defenders = Vec::new();
    let mut bands_with_blockers = Vec::new();
    let mut bands_with_planned = Vec::new();
    for Combatant {
        attacker,
        defender,
        blocked,
        planned,
    } in combatants
    {
        let band = group(vec![attacker.clone()]);
        attackers_with_defenders.push((attacker.clone(), defender.clone()));
        attackers_with_blockers.push((attacker.clone(), blocked.clone()));
        attackers_with_planned.push((attacker, planned.clone()));
        bands_with_defenders.push((band.clone(), defender));
        bands_with_blockers.push((band.clone(), blocked));
        bands_with_planned.push((band, planned));
    }
    obj(Value::CombatView(fields(
        -2,
        vec![
            ("AttackersWithDefenders", map(attackers_with_defenders)),
            ("AttackersWithBlockers", map(attackers_with_blockers)),
            ("AttackersWithPlannedBlockers", map(attackers_with_planned)),
            ("BandsWithDefenders", map(bands_with_defenders)),
            ("BandsWithBlockers", map(bands_with_blockers)),
            ("BandsWithPlannedBlockers", map(bands_with_planned)),
        ],
    )))
}

fn battlefield_card(game: &Game, player: &Value, seat: Seat, id: u64) -> io::Result<Object> {
    let Some(body) = game
        .player(seat)
        .battlefield
        .iter()
        .find(|body| body.id == id)
    else {
        return Ok(None);
    };
    let id = card_id(&body.card)?;
    let Value::TrackedView(player) = player else {
        return Err(invalid("expected a player view"));
    };
    let TrackedView::Player(fields) = player.as_ref() else {
        return Err(invalid("expected a player view"));
    };
    let cards = game_view::collection(fields.property("Battlefield"))?;
    cards
        .iter()
        .find(|card| {
            matches!(card.as_deref(), Some(Value::TrackedView(view))
            if matches!(view.as_ref(), TrackedView::Card { fields, .. } if fields.id == id))
        })
        .cloned()
        .ok_or_else(|| invalid("missing combatant from battlefield view"))
}

fn group(cards: Vec<Object>) -> Object {
    obj(Value::FCollection(obj(Value::List(cards))))
}

fn map(entries: Vec<(Object, Object)>) -> Object {
    obj(Value::ConcurrentMap {
        segment_mask: 15,
        segment_shift: 28,
        segments: None,
        entries,
    })
}
