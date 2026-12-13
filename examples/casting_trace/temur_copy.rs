use super::{Catalog, Game, One, Player, Target, Two, parse_card};
use forge_native::game::{CastFrom, Destination, Phase};

fn trace(mode: &str, step: &str, game: &Game) {
    let p = game.player(One);
    let tokens = p.battlefield.iter().filter(|b| b.card.is_token);
    let tapped = p
        .battlefield
        .iter()
        .filter(|b| b.card.is_land() && b.tapped)
        .count();
    println!(
        "TRACE temur-copy-{mode}-{step}|{}|{tapped}|{}|{}|{}",
        game.stack_size(),
        tokens.clone().count(),
        tokens.filter(|b| b.has_haste()).count(),
        p.hand.len()
    );
}

pub(super) fn run(catalog: &Catalog) -> Result<(), String> {
    let card = |n: &str| parse_card(catalog.get(n).ok_or_else(|| format!("missing {n}"))?);
    for mode in [
        "zero",
        "two",
        "discount",
        "doubled",
        "lost",
        "artifact",
        "draw",
        "trailblazer",
        "stifle",
    ] {
        let mut p = Player::default();
        let mut q = Player::default();
        for _ in 0..5 {
            p.put_in_play(card("Mountain")?);
        }
        q.put_in_play(card("Island")?);
        q.hand.push(card("Stifle")?);
        p.library = vec![card("Forest")?; 10];
        if mode == "discount" {
            p.put_in_play(card("Temur Battlecrier")?);
        }
        if mode == "doubled" {
            p.put_in_play(card("Doubling Season")?);
        }
        let name = match mode {
            "artifact" => "Bonesplitter",
            "draw" => "Elvish Visionary",
            "trailblazer" => "Outcaster Trailblazer",
            _ => "Colossal Dreadmaw",
        };
        p.put_in_play(card(name)?);
        let id = p.battlefield.last().unwrap().id;
        p.hand.push(card("Devastating Onslaught")?);
        let mut game = Game::new([p, q]);
        game.phase = Phase::Main2;
        let x = if mode == "zero" { 0 } else { 2 };
        game.cast_from_x(
            CastFrom::Hand(0),
            Target::Creature {
                controller: One,
                id,
            },
            x,
        )?;
        trace(mode, "paid", &game);
        if mode == "lost" {
            game.move_from_battlefield(One, id, Destination::Hand)?;
        }
        game.resolve_top()?;
        trace(mode, "resolved", &game);
        game.resolve_stack()?;
        game.advance()?;
        trace(mode, "end", &game);
        if mode == "stifle" {
            let trigger = game
                .abilities_on_stack()
                .last()
                .ok_or("missing delayed sacrifice")?
                .id;
            game.cast_with_priority(Two, CastFrom::Hand(0), Target::Ability(trigger), 0)?;
        }
        game.resolve_stack()?;
        trace(mode, "settled", &game);
        if mode == "stifle" {
            game.advance()?;
            trace(mode, "cleanup", &game);
        }
    }
    cryptoplasm(catalog)?;
    graveyard(catalog)
}

fn cryptoplasm(catalog: &Catalog) -> Result<(), String> {
    use forge_native::game::card_identity::PlayerZone;
    let card = |n: &str| parse_card(catalog.get(n).ok_or_else(|| format!("missing {n}"))?);
    for mode in ["trap", "mixed", "safe", "lost", "stifled", "ours", "again"] {
        let mut p = Player::default();
        let mut q = Player::default();
        for _ in 0..5 {
            p.put_in_play(card("Island")?);
        }
        q.put_in_play(card("Island")?);
        q.hand.push(card("Stifle")?);
        if mode == "ours" {
            for _ in 0..3 {
                p.put_in_play(card("Swamp")?);
            }
        }
        if matches!(mode, "trap" | "mixed" | "ours") {
            q.put_in_play(card("Nightmare")?);
            for _ in 0..8 {
                q.put_in_play(card("Swamp")?);
            }
        }
        if !matches!(mode, "trap" | "ours") {
            q.put_in_play(card("Serra Angel")?);
        }
        if mode == "safe" {
            q.put_in_play(card("Grizzly Bears")?);
        }
        p.put_in_play(card("Cryptoplasm")?);
        let source = p.battlefield.last().unwrap().id;
        for player in [&mut p, &mut q] {
            player.library = vec![card("Island")?; 10];
        }
        let mut g = Game::with_starting_player([p, q], Two);
        for turn in 0..if mode == "again" { 2 } else { 1 } {
            if turn == 1 {
                g.phase = Phase::End;
                g.advance()?;
                g.add_card_to_zone(Two, PlayerZone::Battlefield, card("Serra Avatar")?);
            }
            g.phase = Phase::End;
            g.advance()?;
            let target = g.upkeep_copy_target().ok_or("missing Cryptoplasm target")?;
            let name = g
                .player(target.controller)
                .battlefield
                .iter()
                .find(|b| b.id == target.id)
                .unwrap()
                .card
                .name;
            println!(
                "TRACE cryptoplasm-{mode}-{turn}-upkeep|{}|{name}",
                g.stack_size()
            );
            if mode == "lost" {
                g.move_from_battlefield(target.controller, target.id, Destination::Hand)?;
            }
            if mode == "stifled" {
                let trigger = g.abilities_on_stack().last().unwrap().id;
                g.cast_with_priority(Two, CastFrom::Hand(0), Target::Ability(trigger), 0)?;
            }
            g.resolve_stack()?;
            let body = g
                .player(One)
                .battlefield
                .iter()
                .find(|b| b.id == source)
                .ok_or("Cryptoplasm died")?;
            let (power, toughness) = body.power_toughness().unwrap();
            println!(
                "TRACE cryptoplasm-{mode}-{turn}-resolved|{}|{power}|{toughness}",
                body.card.name
            );
        }
    }
    Ok(())
}

fn graveyard(catalog: &Catalog) -> Result<(), String> {
    let card = |n: &str| parse_card(catalog.get(n).ok_or_else(|| format!("missing {n}"))?);
    for mode in [
        "shuffle",
        "stifled",
        "exiled",
        "second-visit",
        "replacement",
    ] {
        let mut p = Player::default();
        let mut q = Player::default();
        q.put_in_play(card("Island")?);
        q.hand.push(card("Stifle")?);
        if mode == "replacement" {
            q.put_in_play(card("Rest in Peace")?);
        }
        p.put_in_play(card("Serra Avatar")?);
        let id = p.battlefield.last().unwrap().id;
        p.library.push(card("Forest")?);
        p.graveyard.push(card("Grizzly Bears")?);
        let mut g = Game::new([p, q]);
        g.phase = Phase::Main2;
        g.move_from_battlefield(One, id, Destination::Graveyard)?;
        for step in ["first", "response", "settled"] {
            if step == "response" {
                if mode == "exiled" {
                    g.exile_from_graveyard(One, 1)?;
                }
                if mode == "second-visit" {
                    g.move_from_graveyard(One, 1, Destination::Hand)?;
                    g.put_from_hand_onto_battlefield(One, 0)?;
                    let id = g.player(One).battlefield.last().unwrap().id;
                    g.move_from_battlefield(One, id, Destination::Graveyard)?;
                }
                if matches!(mode, "stifled" | "second-visit") {
                    let trigger = g
                        .abilities_on_stack()
                        .last()
                        .ok_or("missing graveyard trigger")?
                        .id;
                    g.cast_with_priority(Two, CastFrom::Hand(0), Target::Ability(trigger), 0)?;
                }
            }
            if step == "settled" {
                g.resolve_stack()?;
            }
            let p = g.player(One);
            println!(
                "TRACE serra-avatar-{mode}-{step}|{}|{}|{}|{}",
                g.stack_size(),
                p.library.len(),
                p.graveyard.len(),
                p.exile.len()
            );
        }
    }
    Ok(())
}
