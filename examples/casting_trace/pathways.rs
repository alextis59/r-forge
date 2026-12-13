use super::{Catalog, Game, One, Player, Target, parse_card};
use forge_native::mana::Color;
use forge_native::{
    duel::simulation_candidates,
    game::{
        Card, CardFace, Destination, Phase, SimulationKind,
        card_identity::PlayerZone,
        depths::{Action, PermanentRef},
    },
};

fn face_name(face: CardFace) -> &'static str {
    match face {
        CardFace::Front => "Original",
        CardFace::Back => "Backside",
    }
}

fn mana(card: &Card) -> Result<char, &'static str> {
    let source = card.mana_production().ok_or("missing Pathway mana")?;
    if card.mana_abilities().count() != 1 || source.colors.count_ones() != 1 || source.amount != 1 {
        return Err("expected one single-color Pathway mana ability");
    }
    "WUBRGC"
        .chars()
        .nth(source.colors.trailing_zeros() as usize)
        .ok_or("invalid Pathway color")
}

fn trace(db: &Catalog, name: &str, origin: &str, face: CardFace) -> Result<(), String> {
    let card = |n| parse_card(db.get(n).ok_or("missing Pathway fixture card")?);
    let mut g = Game::new([Player::default(), Player::default()]);
    g.phase = Phase::Main1;
    let zone = match origin {
        "yard" | "yard-two" => {
            g.add_card_to_zone(One, PlayerZone::Battlefield, card("Crucible of Worlds")?);
            if origin == "yard-two" {
                g.add_card_to_zone(One, PlayerZone::Battlefield, card("Ramunap Excavator")?);
            }
            PlayerZone::Graveyard
        }
        "exile" => {
            for _ in 0..2 {
                g.add_card_to_zone(One, PlayerZone::Battlefield, card("Mountain")?);
            }
            PlayerZone::Library
        }
        "moon" => {
            g.add_card_to_zone(One, PlayerZone::Battlefield, card("Blood Moon")?);
            PlayerZone::Hand
        }
        _ => PlayerZone::Hand,
    };
    let id = g.add_card_to_zone(One, zone, card(name)?);
    if origin == "exile" {
        g.add_card_to_zone(One, PlayerZone::Hand, card("Abbot of Keral Keep")?);
        g.cast_main(0, Target::None)?;
        g.resolve_stack()?;
    }
    g.check_state_effects();
    let actions = simulation_candidates(&g, One)
        .into_iter()
        .filter(|a| a.card == id && a.action.land_play().is_some())
        .collect::<Vec<_>>();
    let mut choices = Vec::new();
    for action in &actions {
        let desc = action
            .description(&g, false)
            .ok_or("missing Pathway action")?;
        let normalized = desc
            .rsplit_once(" (")
            .filter(|(_, s)| {
                s.strip_suffix(')')
                    .is_some_and(|v| v.parse::<u64>().is_ok())
            })
            .map_or(desc.as_str(), |(text, _)| text);
        choices.push(normalized.to_owned());
    }
    choices.sort();
    let key = format!(
        "{name}-{origin}-{}",
        if face == CardFace::Back {
            "back"
        } else {
            "front"
        }
    );
    println!("TRACE pathway-{key}-choices|{}", choices.join(";"));
    let action = actions
        .iter()
        .find(|a| a.action.land_play().is_some_and(|(_, f)| f == face))
        .ok_or("missing land face")?;
    let preview = action.simulate(&g, One)?;
    let preview_card = preview.card_by_id(id).ok_or("missing simulated land")?;
    println!(
        "TRACE pathway-{key}-preview|{}|{}|{}",
        preview_card.name,
        mana(preview_card)?,
        preview_card.is_transformed()
    );
    let (source, face) = action.action.land_play().unwrap();
    g.play_land_face(source, face)?;
    let body = g
        .player(One)
        .battlefield
        .iter()
        .find(|b| b.card.game_id == Some(id))
        .ok_or("missing played Pathway")?;
    let target = PermanentRef {
        controller: One,
        id: body.id,
    };
    let copy = g.simulation_copy(SimulationKind::Standard, true);
    let simulated = copy.card_by_id(id).ok_or("missing simulation Pathway")?;
    println!(
        "TRACE pathway-{key}-board|{}|{}|{}|{}|{}|{}|{}",
        body.card.name,
        mana(&body.card)?,
        body.card.is_transformed(),
        body.tapped,
        1 - g.player(One).remaining_land_plays(),
        simulated.name,
        simulated.is_transformed()
    );
    let color = match mana(&body.card)? {
        'W' => Color::White,
        'U' => Color::Blue,
        'B' => Color::Black,
        'R' => Color::Red,
        'G' => Color::Green,
        _ => return Err("invalid Pathway color".into()),
    };
    g.activate_mana(One, target.id, color, None)?;
    let owner = g.player(One);
    let pool = [1, 2, 4, 8, 16, 32].map(|unit| {
        owner
            .mana_pool
            .iter()
            .filter(|&&m| m == unit)
            .count()
            .to_string()
    });
    let tapped = owner
        .battlefield
        .iter()
        .find(|b| b.id == target.id)
        .unwrap()
        .tapped;
    println!(
        "TRACE pathway-{key}-mana|{}|{tapped}|{}",
        pool.join(","),
        g.stack_size()
    );
    if origin == "stage" {
        let stage_id = g.add_card_to_zone(One, PlayerZone::Battlefield, card("Thespian's Stage")?);
        for _ in 0..2 {
            g.add_card_to_zone(One, PlayerZone::Battlefield, card("Plains")?);
        }
        let stage = g
            .player(One)
            .battlefield
            .iter()
            .find(|b| b.card.game_id == Some(stage_id))
            .unwrap();
        let source = PermanentRef {
            controller: One,
            id: stage.id,
        };
        g.activate_permanent_ability(source, Action::CopyLand(target))?;
        g.resolve_stack()?;
        let copied = g
            .player(One)
            .battlefield
            .iter()
            .find(|b| b.id == source.id)
            .ok_or("missing Stage")?;
        println!(
            "TRACE pathway-{key}-stage|{}|{}|{}|{}",
            copied.card.name,
            mana(&copied.card)?,
            face_name(copied.card.displayed_face()),
            copied.can_transform()
        );
    }
    g.move_from_battlefield(One, target.id, Destination::Hand)?;
    let returned = g
        .player(One)
        .hand
        .last()
        .ok_or("missing returned Pathway")?;
    println!(
        "TRACE pathway-{key}-hand|{}|{}|{}|{}",
        returned.name,
        face_name(returned.displayed_face()),
        returned.is_transformed(),
        returned.game_id == Some(id)
    );
    Ok(())
}

pub(super) fn run(db: &Catalog) -> Result<(), String> {
    for name in include_str!("../../fixtures/pathways.txt").lines() {
        for face in [CardFace::Front, CardFace::Back] {
            trace(db, name, "hand", face)?;
        }
    }
    for origin in ["yard", "yard-two", "exile", "moon", "stage"] {
        for face in [CardFace::Front, CardFace::Back] {
            trace(db, "Barkchannel Pathway", origin, face)?;
        }
    }
    Ok(())
}
