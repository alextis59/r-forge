use super::{CastFrom, Catalog, Game, One, Player, Target, Two, names, parse_card};
use forge_native::game::{Phase, Seat};

fn record(game: &Game, seat: Seat, mode: &str, step: &str) {
    let p = game.player(seat);
    let q = game.player(seat.opponent());
    static GAME_ID: std::sync::LazyLock<regex::Regex> =
        std::sync::LazyLock::new(|| regex::Regex::new(r"\([0-9]+\)").unwrap());
    let mut effects: Vec<_> = p
        .command_zone
        .iter()
        .map(|c| c.game_name())
        .filter(|name| name.starts_with("Soulfire Grand Master"))
        .map(|name| GAME_ID.replace_all(&name, "(#)").into_owned())
        .collect();
    effects.sort();
    let effects = effects.join(",");
    println!(
        "TRACE soulfire-{mode}-{step}|{}|{}|{}|{}|{}|{}|{}|{effects}|{}",
        p.life,
        q.life,
        names(&p.hand),
        names(&p.graveyard),
        names(&q.hand),
        names(&q.graveyard),
        names(&p.exile),
        game.stack_size()
    );
}

pub(super) fn run(catalog: &Catalog) -> Result<(), String> {
    let card = |name| parse_card(catalog.get(name).ok_or_else(|| format!("missing {name}"))?);
    for mode in [
        "resolve",
        "stifle",
        "counter",
        "fizzle",
        "source-leaves",
        "twice",
        "flashback",
        "opponent",
        "expires",
    ] {
        let seat = if mode == "opponent" { Two } else { One };
        let opponent = seat.opponent();
        let mut p = Player::default();
        let mut q = Player::default();
        p.put_in_play(card("Soulfire Grand Master")?);
        q.put_in_play(card("Runeclaw Bear")?);
        for _ in 0..10 {
            p.put_in_play(card("Mountain")?);
        }
        for _ in 0..2 {
            q.put_in_play(card("Island")?);
        }
        p.hand.extend([card("Shock")?, card("Lightning Bolt")?]);
        let answer = match mode {
            "stifle" => Some("Stifle"),
            "counter" => Some("Counterspell"),
            "fizzle" | "source-leaves" => Some("Unsummon"),
            _ => None,
        };
        if let Some(name) = answer {
            q.hand.push(card(name)?);
        }
        if mode == "flashback" {
            p.graveyard.push(card("Geistflame")?);
        }
        let mut g = Game::new(if seat == One { [p, q] } else { [q, p] });
        g.phase = Phase::Main1;
        let master = g.player(seat).battlefield[0].id;
        let bear = Target::Creature {
            controller: opponent,
            id: g.player(opponent).battlefield[0].id,
        };
        g.activate_spell_return(seat, master)?;
        if mode == "twice" {
            g.activate_spell_return(seat, master)?;
        }
        if mode == "stifle" {
            let ability = g
                .stack_targets()
                .next_back()
                .ok_or("missing Soulfire activation")?
                .1;
            g.cast_with_priority(opponent, CastFrom::Hand(0), ability, 0)?;
        }
        g.resolve_stack()?;
        record(&g, seat, mode, "activated");
        if mode == "expires" {
            g.phase = Phase::End;
            g.advance()?;
            record(&g, seat, mode, "next-turn");
        }
        if mode == "flashback" {
            g.cast_with_priority(
                seat,
                CastFrom::ManaFlashback(0),
                Target::Player(opponent),
                0,
            )?;
            g.resolve_stack()?;
            record(&g, seat, mode, "graveyard-cast");
        }
        g.cast_with_priority(
            seat,
            CastFrom::Hand(0),
            if mode == "fizzle" {
                bear
            } else {
                Target::Player(opponent)
            },
            0,
        )?;
        record(&g, seat, mode, "cast");
        let target = match mode {
            "fizzle" => Some(bear),
            "counter" => Some(Target::Spell(g.top_spell_id().ok_or("missing Shock")?)),
            "source-leaves" => Some(Target::Creature {
                controller: seat,
                id: master,
            }),
            _ => None,
        };
        if let Some(target) = target {
            g.cast_with_priority(opponent, CastFrom::Hand(0), target, 0)?;
        }
        g.resolve_stack()?;
        record(&g, seat, mode, "resolved");
        let bolt = g
            .player(seat)
            .hand
            .iter()
            .position(|c| c.name == "Lightning Bolt")
            .ok_or("missing Lightning Bolt")?;
        g.cast_with_priority(seat, CastFrom::Hand(bolt), Target::Player(opponent), 0)?;
        g.resolve_stack()?;
        record(&g, seat, mode, "second");
        if matches!(mode, "counter" | "fizzle" | "twice") {
            g.phase = Phase::End;
            g.advance()?;
            record(&g, seat, mode, "cleanup");
        }
    }
    Ok(())
}
