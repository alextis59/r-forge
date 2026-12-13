use super::*;
use forge_native::game::{Destination, Phase, card_identity::PlayerZone};

pub(super) fn run(db: &Catalog) -> Result<(), String> {
    let card = |n: &str| parse_card(db.get(n).ok_or_else(|| format!("unknown {n}"))?);
    for mode in [
        "guardian",
        "angel",
        "lost",
        "lost-source",
        "stifle",
        "stolen",
        "none",
    ] {
        let angel = matches!(mode, "angel" | "none");
        let source = if angel {
            "Restoration Angel"
        } else {
            "Felidar Guardian"
        };
        let name = match mode {
            "angel" => "Wall of Omens",
            "none" => "Universal Automaton",
            _ => "Saheeli Rai",
        };
        let (mut p, mut q) = (Player::default(), Player::default());
        let mut subject = card(name)?;
        subject.owner = Some(if mode == "stolen" { Two } else { One });
        p.put_in_play(subject);
        let id = p.battlefield[0].id;
        if !angel {
            p.battlefield[0].loyalty_counters = 1;
        }
        for _ in 0..4 {
            p.put_in_play(card("Plains")?);
        }
        q.put_in_play(card("Island")?);
        p.library.push(card("Forest")?);
        p.hand.push(card(source)?);
        let mut g = Game::new([p, q]);
        g.phase = Phase::Main1;
        g.cast_with_priority(One, CastFrom::Hand(0), Target::None, 0)?;
        g.resolve_top()?;
        let trace = |g: &Game, step: &str| {
            let mut target = String::from("absent");
            for s in [One, Two] {
                for b in g
                    .player(s)
                    .battlefield
                    .iter()
                    .filter(|b| b.card.name == name)
                {
                    target = format!(
                        "{}:{}:{}:{}",
                        s == One,
                        b.card.owner.unwrap_or(s) == One,
                        b.id != id,
                        b.loyalty_counters
                    );
                }
            }
            let cards = |cs: &[Card]| {
                let mut rows: Vec<_> = cs.iter().map(|c| c.name).collect();
                rows.sort();
                rows.join(",")
            };
            println!(
                "TRACE blink-{mode}-{step}|{}|{}|{}|{}|{}|{}",
                g.stack_size(),
                target,
                cards(&g.player(One).hand),
                cards(&g.player(Two).hand),
                cards(&g.player(One).exile),
                cards(&g.player(Two).exile)
            );
        };
        trace(&g, "entered");
        match mode {
            "lost" => g.move_from_battlefield(One, id, Destination::Hand)?,
            "lost-source" => {
                let r = g
                    .player(One)
                    .battlefield
                    .iter()
                    .find(|b| b.card.name == source)
                    .unwrap()
                    .id;
                g.move_from_battlefield(One, r, Destination::Hand)?;
            }
            "stifle" => {
                let trigger = g
                    .abilities_on_stack()
                    .last()
                    .ok_or("missing blink trigger")?
                    .id;
                g.add_card_to_zone(Two, PlayerZone::Hand, card("Stifle")?);
                g.cast_with_priority(Two, CastFrom::Hand(0), Target::Ability(trigger), 0)?;
            }
            _ => {}
        }
        if g.stack_size() > 0 {
            g.resolve_top()?;
        }
        trace(&g, "resolved");
        g.resolve_stack()?;
        trace(&g, "done");
    }
    Ok(())
}

pub(super) fn bench_board(db: &Catalog) -> Result<Game<'_>, String> {
    let mut p = Player::default();
    for n in ["Saheeli Rai", "Felidar Guardian"] {
        p.put_in_play(parse_card(
            db.get(n).ok_or("missing blink benchmark card")?,
        )?);
    }
    let mut g = Game::new([p, Player::default()]);
    g.phase = Phase::Main1;
    Ok(g)
}
pub(super) fn benchmark(board: &Game) -> Result<u128, String> {
    use forge_native::game::{
        depths::PermanentRef,
        loyalty::{Play, Targets},
    };
    let mut g = board.clone();
    let source = g.player(One).battlefield[0].id;
    let target = PermanentRef {
        controller: One,
        id: g.player(One).battlefield[1].id,
    };
    let started = std::time::Instant::now();
    g.activate_loyalty(
        One,
        Play {
            source,
            ability: 1,
            x: 0,
            targets: Targets::Permanent(target),
        },
    )?;
    g.resolve_stack()?;
    let elapsed = started.elapsed().as_nanos();
    let p = g.player(One);
    if !p
        .battlefield
        .iter()
        .any(|b| b.card.name == "Saheeli Rai" && b.id != source && b.loyalty_counters == 3)
        || p.battlefield
            .iter()
            .filter(|b| {
                b.card.is_token
                    && b.card.name == "Felidar Guardian"
                    && b.card.has_type("Artifact")
                    && b.has_haste()
            })
            .count()
            != 1
        || g.stack_size() != 0
    {
        return Err("incomplete Saheeli and Guardian loop".into());
    }
    Ok(elapsed)
}
