use super::*;
use forge_native::game::{
    Destination, Phase, board_ability, card_identity::PlayerZone, depths::PermanentRef, loyalty,
};

const URZA: &str = "Urza, Lord Protector";
const STONE: &str = "The Mightstone and Weakstone";

fn trace(mode: &str, step: &str, game: &Game) {
    let (p, q) = (game.player(One), game.player(Two));
    let names = |cards: &[Card]| {
        let mut names: Vec<_> = cards.iter().map(|c| c.name).collect();
        names.sort_unstable();
        names.join(",")
    };
    let mut field: Vec<_> = p
        .battlefield
        .iter()
        .filter(|b| !b.card.is_land())
        .map(|b| {
            format!(
                "{}/{}/{}/{}",
                b.card.name,
                b.loyalty_counters,
                b.tapped,
                b.card.commander.is_some()
            )
        })
        .collect();
    field.sort_unstable();
    let mut opposing: Vec<_> = q.battlefield.iter().map(|b| b.card.name).collect();
    opposing.sort_unstable();
    println!(
        "TRACE urza-{mode}-{step}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}",
        game.stack_size(),
        p.life,
        field.join(","),
        names(&p.hand),
        names(&p.graveyard),
        names(&p.exile),
        opposing.join(","),
        names(&q.graveyard),
        names(&q.exile),
        p.battlefield
            .iter()
            .filter(|b| b.card.is_land() && b.tapped)
            .count()
    );
}

pub(super) fn run(db: &Catalog) -> Result<(), String> {
    let card = |name| {
        parse_card(db.get(name).ok_or("missing Urza scenario card")?)
            .map_err(|e| format!("{name}: {e}"))
    };
    for mode in [
        "meld",
        "missing",
        "stifle",
        "source-gone",
        "partner-gone",
        "reduce",
        "loot",
        "soldiers",
        "exile",
        "ultimate",
        "twice",
        "stifle-loyalty",
    ] {
        let mut p = Player::default();
        p.put_in_play(card(URZA)?);
        if mode != "missing" {
            p.put_in_play(card(STONE)?);
        }
        if mode == "ultimate" {
            p.put_in_play(card("Doubling Season")?);
        }
        for _ in 0..if mode == "missing" { 5 } else { 3 } {
            p.put_in_play(card("Plains")?);
        }
        p.put_in_play(card("Sol Ring")?);
        let mut q = Player::default();
        q.put_in_play(card("Island")?);
        q.put_in_play(card("Grizzly Bears")?);
        let mut g = Game::new([p, q]);
        g.phase = Phase::Main1;
        for _ in 0..8 {
            g.add_card_to_zone(One, PlayerZone::Library, card("Island")?);
        }
        g.activate_board_ability(board_ability::Play {
            source: PermanentRef {
                controller: One,
                id: 0,
            },
            ability: 0,
            targets: board_ability::Targets::All,
        })?;
        trace(mode, "paid", &g);
        match mode {
            "stifle" => super::meld::stifle(&mut g, card("Stifle")?)?,
            "source-gone" | "partner-gone" => {
                g.move_from_battlefield(One, u64::from(mode == "partner-gone"), Destination::Hand)?;
            }
            _ => {}
        }
        g.resolve_stack()?;
        trace(mode, "resolved", &g);
        let ability = match mode {
            "reduce" => 0,
            "loot" => 1,
            "soldiers" | "twice" | "stifle-loyalty" => 2,
            "exile" => 3,
            "ultimate" => 4,
            _ => continue,
        };
        let source = g
            .player(One)
            .battlefield
            .iter()
            .find(|b| b.is_planeswalker())
            .ok_or("Urza failed to meld")?
            .id;
        let targets = if mode == "exile" {
            let victim = g
                .player(Two)
                .battlefield
                .iter()
                .find(|b| b.card.name == "Grizzly Bears")
                .unwrap();
            loyalty::Targets::Permanent(PermanentRef {
                controller: Two,
                id: victim.id,
            })
        } else {
            loyalty::Targets::None
        };
        let attempts = if mode == "twice" { 3 } else { 1 };
        for n in 1..=attempts {
            let play = loyalty::Play {
                source,
                ability,
                targets,
                x: 0,
            };
            if g.can_activate_loyalty(One, play) {
                g.activate_loyalty(One, play)?;
            }
            trace(mode, &format!("activated{n}"), &g);
            if mode == "stifle-loyalty" {
                super::meld::stifle(&mut g, card("Stifle")?)?;
            }
            g.resolve_stack()?;
            trace(mode, &format!("settled{n}"), &g);
        }
    }
    for mode in [
        "caster",
        "golem",
        "stone-mana",
        "unrestricted-ability",
        "cant-pay",
        "draw-entry",
        "shrink-entry",
    ] {
        let mut p = Player::default();
        let mut q = Player::default();
        if mode.ends_with("entry") {
            for _ in 0..5 {
                p.put_in_play(card("Plains")?);
            }
            if mode == "shrink-entry" {
                q.put_in_play(card("Serra Angel")?);
            }
        } else {
            p.put_in_play(card(if matches!(mode, "caster" | "golem") {
                URZA
            } else {
                STONE
            })?);
            match mode {
                "caster" => {
                    p.put_in_play(card("Island")?);
                }
                "golem" | "unrestricted-ability" => {
                    if mode == "unrestricted-ability" {
                        p.put_in_play(card("Jayemdae Tome")?);
                    }
                    for _ in 0..2 {
                        p.put_in_play(card("Plains")?);
                    }
                }
                "cant-pay" => {
                    p.put_in_play(card("Forest")?);
                }
                _ => {}
            }
        }
        let mut g = Game::new([p, q]);
        g.phase = Phase::Main1;
        for _ in 0..6 {
            g.add_card_to_zone(One, PlayerZone::Library, card("Island")?);
        }
        if mode == "unrestricted-ability" {
            g.activate_draw(One, 1)?;
        } else {
            let spell = match mode {
                "caster" => "Impulse",
                "golem" => "Steel Golem",
                "cant-pay" => "Centaur Courser",
                "stone-mana" => "Mind Stone",
                _ => STONE,
            };
            g.add_card_to_zone(One, PlayerZone::Hand, card(spell)?);
            let result = g.cast_from(CastFrom::Hand(0), Target::None);
            if mode == "cant-pay" {
                assert!(result.is_err());
            } else {
                result?;
            }
        }
        if mode.ends_with("entry") {
            g.resolve_top()?;
            trace(mode, "entered", &g);
        } else {
            trace(mode, "paid", &g);
        }
        g.resolve_stack()?;
        trace(mode, "settled", &g);
    }
    Ok(())
}
