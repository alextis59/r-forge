use super::*;
use forge_native::game::{Destination, Phase, SpellMana, card_identity::PlayerZone};

fn state(mode: &str, step: &str, game: &Game) {
    let (p, q) = (game.player(One), game.player(Two));
    let top = game
        .top_spell_id()
        .and_then(|id| game.spell_on_stack(id))
        .map(|(card, _)| card);
    let list = |cards: &[Card]| {
        let mut names: Vec<_> = cards.iter().map(|card| card.name).collect();
        names.sort_unstable();
        names.join(",")
    };
    let effect = p
        .command_zone
        .iter()
        .map(|c| c.game_name())
        .find(|n| n.ends_with("'s Adventure"))
        .map(|name| {
            let (prefix, rest) = name.split_once(" (").unwrap();
            format!("{}{}", prefix, rest.split_once(')').unwrap().1)
        })
        .unwrap_or_default();
    println!(
        "TRACE adventure-{mode}-{step}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}",
        top.map_or("", |card| card.name),
        game.top_spell_id()
            .and_then(|id| game.targeted_spell_mana_value(Target::Spell(id)))
            .unwrap_or(0),
        list(&p.hand),
        list(&p.exile),
        list(&p.graveyard),
        list(&q.graveyard),
        p.battlefield
            .iter()
            .filter(|b| b.card.has_type("Creature"))
            .count(),
        q.library.len(),
        game.granted_exile_sources(One).next().is_some(),
        game.granted_exile_sources(Two).next().is_some(),
        effect
    );
}

pub(super) fn run(db: &Catalog) -> Result<(), String> {
    let card = |name| parse_card(db.get(name).ok_or("missing Adventure card")?);
    for mode in [
        "resolve",
        "wrong-mana",
        "counter",
        "remand",
        "front",
        "lost-target",
    ] {
        let (mut p, mut q) = (Player::default(), Player::default());
        let trick = mode == "lost-target";
        p.put_in_play(card(if trick { "Mountain" } else { "Island" })?);
        p.put_in_play(card(if mode == "wrong-mana" {
            "Forest"
        } else {
            "Island"
        })?);
        for _ in 0..2 {
            q.put_in_play(card("Island")?);
        }
        q.library = vec![card("Forest")?; 10];
        if trick {
            q.put_in_play(card("Grizzly Bears")?);
        }
        p.hand.push(card(if trick {
            "Rimrock Knight"
        } else {
            "Merfolk Secretkeeper"
        })?);
        let mut game = Game::new([p, q]);
        game.phase = Phase::Main1;
        let target = if trick {
            Target::Creature {
                controller: Two,
                id: game.player(Two).battlefield[2].id,
            }
        } else {
            Target::Player(Two)
        };
        if mode == "front" {
            game.cast_from(CastFrom::Hand(0), Target::None)?;
        } else {
            game.cast_adventure(One, CastFrom::Hand(0), target, 0, SpellMana::Printed)?;
        }
        state(mode, "stack", &game);
        if let Target::Creature { id, .. } = target {
            game.move_from_battlefield(Two, id, Destination::Hand)?;
        }
        if matches!(mode, "counter" | "remand") {
            let spell = Target::Spell(game.top_spell_id().unwrap());
            game.add_card_to_zone(
                Two,
                PlayerZone::Hand,
                card(if mode == "counter" {
                    "Counterspell"
                } else {
                    "Remand"
                })?,
            );
            game.cast_with_priority(Two, CastFrom::Hand(0), spell, 0)?;
        }
        game.resolve_stack()?;
        state(mode, "done", &game);
        if matches!(mode, "resolve" | "wrong-mana") {
            let source = game
                .granted_exile_sources(One)
                .next()
                .ok_or("missing Adventure permission")?;
            let back = game
                .clone()
                .cast_adventure(One, source, Target::Player(Two), 0, SpellMana::Printed)
                .is_ok();
            let front = game.cast_from(source, Target::None).is_ok();
            println!("TRACE adventure-{mode}-recast|{back}|{front}");
            game.resolve_stack()?;
            state(mode, "after-recast", &game);
        }
    }
    for spent in [false, true] {
        let mut p = Player::default();
        for _ in 0..4 {
            p.put_in_play(card("Mountain")?);
        }
        p.hand.push(card("Lindblum, Industrial Regency")?);
        p.hand.push(card("Forest")?);
        let mut game = Game::new([p, Player::default()]);
        game.phase = Phase::Main1;
        if spent {
            game.play_land(1)?;
        }
        game.cast_adventure(One, CastFrom::Hand(0), Target::None, 0, SpellMana::Printed)?;
        game.resolve_stack()?;
        let (grant, _) = game
            .granted_exile_lands(One)
            .next()
            .ok_or("missing land permission")?;
        let legal = game.play_land_from_exile(grant).is_ok();
        let p = game.player(One);
        let town = p
            .battlefield
            .iter()
            .find(|b| b.card.name == "Lindblum, Industrial Regency");
        println!(
            "TRACE adventure-land-{spent}|{legal}|{}|{}|{}|{}",
            town.is_some(),
            town.is_some_and(|b| b.tapped),
            p.battlefield
                .iter()
                .filter(|b| b.card.has_type("Creature"))
                .count(),
            p.exile.len()
        );
        let life = game.player(Two).life;
        game.add_card_to_zone(One, PlayerZone::Hand, card("Memnite")?);
        game.cast_from(
            CastFrom::Hand(game.player(One).hand.len() - 1),
            Target::None,
        )?;
        game.resolve_stack()?;
        let after_creature = game.player(Two).life;
        game.add_card_to_zone(One, PlayerZone::Hand, card("Shock")?);
        game.cast_from(
            CastFrom::Hand(game.player(One).hand.len() - 1),
            Target::Player(Two),
        )?;
        game.resolve_stack()?;
        println!(
            "TRACE adventure-wizard-{spent}|{}|{}",
            life - after_creature,
            after_creature - game.player(Two).life
        );
    }
    Ok(())
}
