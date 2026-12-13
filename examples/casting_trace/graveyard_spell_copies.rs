use super::*;
use forge_native::game::{CastFrom, Phase};

fn name(c: &Card) -> String {
    format!("{}{}", c.name, if c.is_token { "*" } else { "" })
}

fn zone<'c, 'a: 'c>(cards: impl Iterator<Item = &'c Card<'a>>) -> String {
    let mut names = cards.filter(|c| !c.is_land()).map(name).collect::<Vec<_>>();
    names.sort();
    names.join(",")
}

fn state(mode: &str, step: &str, game: &Game) {
    let mut stack = game.stack_cards().map(name).collect::<Vec<_>>();
    stack.reverse();
    let p = game.player(One);
    println!(
        "TRACE uldaros-{mode}-{step}|{}|{}|{}|{}|{}|{}",
        game.stack_size(),
        stack.join(","),
        zone(p.graveyard.iter()),
        zone(p.exile.iter()),
        zone(p.battlefield.iter().map(|b| &b.card)),
        game.player(Two).life
    );
}

pub(super) fn run(db: &Catalog) -> Result<(), String> {
    let card = |n: &str| parse_card(db.get(n).ok_or_else(|| format!("missing {n}"))?);
    for mode in [
        "default",
        "ordinary",
        "six",
        "seven",
        "lost",
        "stifle",
        "bounce",
        "reanimate",
    ] {
        let (mut p, mut q) = (Player::default(), Player::default());
        for _ in 0..5 {
            p.put_in_play(card("Swamp")?);
        }
        p.put_in_play(card("Island")?);
        for _ in 0..2 {
            q.put_in_play(card("Island")?);
        }
        p.library = vec![card("Plains")?; 8];
        q.graveyard.push(card("Llanowar Elves")?);
        let creature = match mode {
            "six" => "Air Elemental",
            "seven" => "Craw Wurm",
            _ => "Grizzly Bears",
        };
        p.graveyard = vec![card("Mountain")?, card(creature)?, card("Shock")?];
        if mode == "reanimate" {
            p.graveyard.push(card("Uldaros Theorix")?);
        }
        p.hand.push(card(if mode == "reanimate" {
            "Reanimate"
        } else {
            "Uldaros Theorix"
        })?);
        if matches!(mode, "stifle" | "bounce") {
            q.hand.push(card(if mode == "stifle" {
                "Stifle"
            } else {
                "Unsummon"
            })?);
        }
        let mut game = Game::new([p, q]);
        game.phase = Phase::Main1;
        let grave_id = |g: &Game, i: usize| g.player(One).graveyard[i].graveyard_id.unwrap();
        let target = if mode == "reanimate" {
            Target::Graveyard {
                owner: One,
                first: grave_id(&game, 3),
                second: None,
            }
        } else {
            Target::None
        };
        game.cast_from(CastFrom::Hand(0), target)?;
        game.resolve_top()?;
        state(mode, "entered", &game);
        if mode != "default" && game.stack_size() > 0 {
            game.choose_graveyard_spell_copy_targets(&[
                ("Creature", grave_id(&game, 1)),
                ("Instant", grave_id(&game, 2)),
            ])?;
        }
        if matches!(mode, "stifle" | "bounce") {
            let target = if mode == "stifle" {
                game.stack_targets()
                    .next_back()
                    .ok_or("missing entry trigger")?
                    .1
            } else {
                Target::Creature {
                    controller: One,
                    id: game.player(One).battlefield.last().unwrap().id,
                }
            };
            game.cast_with_priority(Two, CastFrom::Hand(0), target, 0)?;
            game.resolve_top()?;
        }
        if mode == "lost" {
            game.exile_from_graveyard(One, 1)?;
        }
        if game.stack_size() > 0 {
            game.resolve_top()?;
        }
        state(mode, "copies", &game);
        game.resolve_stack()?;
        state(mode, "done", &game);
    }
    Ok(())
}
