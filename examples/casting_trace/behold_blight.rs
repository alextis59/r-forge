use super::*;
use forge_native::game::{CastFrom, Destination, Phase, card_identity::PlayerZone};

fn state(mode: &str, step: &str, game: &Game) {
    let list = |cards: &[Card]| {
        let mut names = cards
            .iter()
            .filter(|c| !c.is_land())
            .map(|c| c.name)
            .collect::<Vec<_>>();
        names.sort();
        names.join(",")
    };
    let board = |p: &Player| {
        let mut names = p
            .battlefield
            .iter()
            .filter(|b| !b.card.is_land())
            .map(|b| format!("{}({})", b.card.name, b.minus_one_counters))
            .collect::<Vec<_>>();
        names.sort();
        names.join(",")
    };
    let (p, q) = (game.player(One), game.player(Two));
    println!(
        "TRACE behold-blight-{mode}-{step}|{}|{}|{}|{}|{}|{}|{}|{}",
        game.stack_size(),
        p.life,
        list(&p.hand),
        list(&p.exile),
        board(p),
        board(q),
        list(&p.graveyard),
        list(&q.graveyard)
    );
}

pub(super) fn run<'a>(db: &'a Catalog) -> Result<(), String> {
    let card = |n: &str| parse_card(db.get(n).ok_or_else(|| format!("missing {n}"))?);
    for mode in [
        "hand",
        "field",
        "counter",
        "stifle-leave",
        "missing",
        "stifle-blight",
        "respond",
        "three",
    ] {
        let (mut p, mut q) = (Player::default(), Player::default());
        for _ in 0..4 {
            p.put_in_play(card("Swamp")?);
        }
        for _ in 0..2 {
            q.put_in_play(card("Island")?);
        }
        if mode == "field" {
            p.put_in_play(card("Raging Goblin")?);
        } else if mode != "missing" {
            p.hand.push(card("Raging Goblin")?);
        }
        if matches!(mode, "three" | "respond" | "stifle-blight") {
            for _ in 0..3 {
                q.put_in_play(card("Blooming Stinger")?);
            }
        }
        let index = p.hand.len();
        p.hand.push(card("Champion of the Weird")?);
        let mut g = Game::new([p, q]);
        g.phase = Phase::Main1;
        let result = g.cast_from(CastFrom::Hand(index), Target::None);
        state(mode, "cast", &g);
        if mode == "missing" {
            result.expect_err("the only Goblin is the spell being cast");
            continue;
        }
        result?;
        let respond = |g: &mut Game<'a>, name: &str, target: Target| -> Result<(), String> {
            let index = g.player(Two).hand.len();
            g.add_card_to_zone(Two, PlayerZone::Hand, card(name)?);
            g.cast_with_priority(Two, CastFrom::Hand(index), target, 0)?;
            Ok(())
        };
        if mode == "counter" {
            let spell = Target::Spell(g.top_spell_id().ok_or("missing Champion spell")?);
            respond(&mut g, "Counterspell", spell)?;
        }
        g.resolve_stack()?;
        state(mode, "resolved", &g);
        if mode == "counter" {
            continue;
        }
        let champion = g
            .player(One)
            .battlefield
            .iter()
            .find(|b| b.card.name == "Champion of the Weird")
            .ok_or("missing Champion")?
            .id;
        if matches!(mode, "three" | "respond" | "stifle-blight") {
            for i in 0..if mode == "three" { 3 } else { 1 } {
                g.activate_player_ability(One, champion, Two)?;
                state(mode, &format!("activated{i}"), &g);
                if mode == "respond" {
                    let stinger = g
                        .player(Two)
                        .battlefield
                        .iter()
                        .find(|b| b.card.name == "Blooming Stinger")
                        .unwrap()
                        .id;
                    g.move_from_battlefield(Two, stinger, Destination::Hand)?;
                }
                if mode == "stifle-blight" {
                    let target = g
                        .stack_targets()
                        .next_back()
                        .ok_or("missing blight activation")?
                        .1;
                    respond(&mut g, "Stifle", target)?;
                }
                g.resolve_stack()?;
                state(mode, &format!("blighted{i}"), &g);
            }
        } else {
            respond(
                &mut g,
                "Unsummon",
                Target::Creature {
                    controller: One,
                    id: champion,
                },
            )?;
            g.resolve_top()?;
            state(mode, "left", &g);
            if mode == "stifle-leave" {
                let trigger = g
                    .stack_targets()
                    .next_back()
                    .ok_or("missing return trigger")?
                    .1;
                respond(&mut g, "Stifle", trigger)?;
            }
            g.resolve_stack()?;
            state(mode, "done", &g);
        }
    }
    Ok(())
}
