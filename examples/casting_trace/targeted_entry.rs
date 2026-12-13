use super::*;
use forge_native::game::{Phase, depths::PermanentRef};

fn trace(name: &str, step: &str, g: &Game) {
    let (p, q) = (g.player(Two), g.player(One));
    let host = p
        .battlefield
        .iter()
        .find(|b| b.card.name == name)
        .map_or("gone", |b| if b.tapped { "tapped" } else { "untapped" });
    let bear = q
        .battlefield
        .iter()
        .find(|b| b.card.name == "Grizzly Bears")
        .map_or("gone".to_owned(), |b| b.marked_damage().to_string());
    println!(
        "TRACE targeted-entry-{name}-{step}|{}|{},{}|{host}|{bear}|{},{}",
        g.stack_size(),
        p.life,
        q.life,
        p.graveyard.len(),
        q.graveyard.len()
    );
}

fn pump_state(mode: &str, step: &str, g: &Game, subject: PermanentRef) {
    let body = g
        .player(subject.controller)
        .battlefield
        .iter()
        .find(|b| b.id == subject.id);
    let stats = body
        .and_then(|b| b.power_toughness())
        .map_or_else(|| "gone".into(), |(p, t)| format!("{p}/{t}"));
    println!(
        "TRACE entry-pump-{mode}-{step}|{}|{stats}|{}|{}",
        g.stack_size(),
        body.is_some_and(|b| b.has_deathtouch()),
        body.is_some_and(|b| b.keywords().flying)
    );
}

fn target_pumps(db: &Catalog) -> Result<(), String> {
    let card = |n: &str| parse_card(db.get(n).ok_or("missing entry trigger card")?);
    for mode in [
        "stinger",
        "alone",
        "source-gone",
        "target-gone",
        "power",
        "flying",
        "curse",
    ] {
        let name = match mode {
            "power" => "Yeva's Forcemage",
            "flying" => "Welkin Guide",
            "curse" => "Blister Beetle",
            _ => "Blooming Stinger",
        };
        let (mut me, mut foe) = (Player::default(), Player::default());
        me.library = vec![card("Runeclaw Bear")?; 4];
        foe.library = me.library.clone();
        for basic in ["Forest", "Forest", "Forest", "Forest", "Plains", "Swamp"] {
            me.put_in_play(card(basic)?);
        }
        foe.put_in_play(card("Grizzly Bears")?);
        if mode != "alone" {
            me.put_in_play(card("Hill Giant")?);
        }
        let subject = if matches!(mode, "curse" | "alone") {
            PermanentRef {
                controller: One,
                id: foe.battlefield.last().unwrap().id,
            }
        } else {
            PermanentRef {
                controller: Two,
                id: me.battlefield.last().unwrap().id,
            }
        };
        me.hand.push(card(name)?);
        let mut g = Game::before_first_upkeep([foe, me], Two);
        g.phase = Phase::Main1;
        g.check_state_effects();
        g.cast_from(CastFrom::Hand(0), Target::None)?;
        g.resolve_top()?;
        pump_state(mode, "entered", &g, subject);
        if mode == "source-gone" {
            let source = g
                .top_entry_trigger_source()
                .ok_or("missing entry trigger")?;
            g.destroy_permanent(source, false)?;
        } else if mode == "target-gone" {
            g.destroy_permanent(subject, false)?;
        }
        g.resolve_stack()?;
        pump_state(mode, "resolved", &g, subject);
        g.phase = Phase::End;
        g.advance()?;
        pump_state(mode, "cleanup", &g, subject);
    }
    Ok(())
}

pub(super) fn run(db: &Catalog) -> Result<(), String> {
    target_pumps(db)?;
    let card = |n: &str| parse_card(db.get(n).ok_or("missing targeted entry fixture")?);
    for name in include_str!("../../fixtures/targeted-entry-cards.txt").lines() {
        let (mut me, mut foe) = (Player::default(), Player::default());
        me.library = vec![card("Runeclaw Bear")?; 4];
        foe.library = me.library.clone();
        for basic in ["Plains", "Island", "Swamp", "Mountain", "Forest"] {
            for _ in 0..3 {
                me.put_in_play(card(basic)?);
            }
        }
        me.put_in_play(card("Grizzly Bears")?);
        foe.put_in_play(card("Grizzly Bears")?);
        let friend = me.battlefield.last().unwrap().id;
        let host = card(name)?;
        let land = host.is_land();
        let target = if host.has_type("Aura") {
            Target::Creature {
                controller: Two,
                id: friend,
            }
        } else {
            Target::None
        };
        me.hand.push(host);
        let mut g = Game::before_first_upkeep([foe, me], Two);
        g.phase = Phase::Main1;
        g.check_state_effects();
        if land {
            g.play_land(0)?;
        } else {
            g.cast_from(CastFrom::Hand(0), target)
                .map_err(|why| format!("casting {name}: {why}"))?;
            g.resolve_top()?;
        }
        trace(name, "entered", &g);
        g.resolve_stack()?;
        trace(name, "resolved", &g);
    }
    Ok(())
}
