use super::*;
use forge_native::game::{Phase, SpellMana};
fn state(mode: &str, step: &str, g: &Game) {
    let (p, q) = (g.player(One), g.player(Two));
    let top = g
        .top_spell_id()
        .and_then(|id| g.spell_on_stack(id))
        .map(|(card, _)| card);
    let list = |cards: &[Card]| {
        let mut names: Vec<_> = cards.iter().map(|c| c.name).collect();
        names.sort_unstable();
        names.join(",")
    };
    println!(
        "TRACE omen-{mode}-{step}|{}|{}|{}|{}|{}|{}|{}|{}|{}/{}",
        g.stack_size(),
        top.map_or("", |c| c.name),
        g.top_spell_id()
            .and_then(|id| g.targeted_spell_mana_value(Target::Spell(id)))
            .unwrap_or(0),
        p.battlefield
            .iter()
            .filter(|b| b.card.has_type("Creature"))
            .count(),
        q.battlefield
            .iter()
            .filter(|b| b.card.has_type("Creature"))
            .count(),
        list(&p.hand),
        list(&q.hand),
        list(&p.graveyard),
        p.library.len(),
        p.library
            .iter()
            .filter(|c| c.name == "Marang River Regent")
            .count()
    );
}
pub(super) fn run(db: &Catalog) -> Result<(), String> {
    let card = |name: &str| parse_card(db.get(name).ok_or("missing Omen trace card")?);
    for mode in [
        "resolve",
        "counter",
        "remand",
        "front",
        "front-empty",
        "two-copies",
    ] {
        let (mut p, mut q) = (Player::default(), Player::default());
        p.library = vec![card("Forest")?; 10];
        q.library = vec![card("Island")?; 10];
        for _ in 0..6 {
            p.put_in_play(card("Island")?);
        }
        for _ in 0..2 {
            q.put_in_play(card("Island")?);
        }
        if matches!(mode, "front" | "two-copies") {
            for _ in 0..3 {
                q.put_in_play(card("Grizzly Bears")?);
            }
        }
        if mode == "two-copies" {
            p.put_in_play(card("Mountain")?);
            p.put_in_play(card("Marang River Regent")?);
            p.hand.push(card("Devastating Onslaught")?);
        } else {
            p.hand.push(card("Marang River Regent")?);
        }
        let mut g = Game::new([p, q]);
        g.phase = Phase::Main1;
        if mode == "two-copies" {
            let id = g.player(One).battlefield.last().unwrap().id;
            g.cast_from_x(
                CastFrom::Hand(0),
                Target::Creature {
                    controller: One,
                    id,
                },
                2,
            )?;
        } else if mode.starts_with("front") {
            g.cast_from(CastFrom::Hand(0), Target::None)?;
        } else {
            g.cast_omen(One, CastFrom::Hand(0), Target::None, 0, SpellMana::Printed)?;
        }
        state(mode, "stack", &g);
        if matches!(mode, "counter" | "remand") {
            let spell = Target::Spell(g.top_spell_id().unwrap());
            g.add_card_to_zone(
                Two,
                forge_native::game::card_identity::PlayerZone::Hand,
                card(if mode == "counter" {
                    "Counterspell"
                } else {
                    "Remand"
                })?,
            );
            g.cast_with_priority(Two, CastFrom::Hand(0), spell, 0)?;
        }
        g.resolve_stack()?;
        state(mode, "done", &g);
    }
    for mode in ["hit", "lost", "flyer", "sorcery", "front"] {
        let (mut p, mut q) = (Player::default(), Player::default());
        for _ in 0..2 {
            p.put_in_play(card("Mountain")?);
        }
        for _ in 0..6 {
            p.put_in_play(card("Plains")?);
        }
        p.library = vec![card("Plains")?; 8];
        q.put_in_play(card(if mode == "flyer" {
            "Flying Men"
        } else {
            "Grizzly Bears"
        })?);
        p.hand.push(card("Twinmaw Stormbrood")?);
        let mut g = Game::with_starting_player([p, q], if mode == "sorcery" { Two } else { One });
        g.phase = if mode == "sorcery" {
            Phase::Combat
        } else {
            Phase::Main1
        };
        let id = g.player(Two).battlefield[0].id;
        let target = Target::Creature {
            controller: Two,
            id,
        };
        if mode == "front" {
            g.cast_from(CastFrom::Hand(0), Target::None)?;
        } else {
            let cast = g.cast_omen(One, CastFrom::Hand(0), target, 0, SpellMana::Printed);
            if matches!(mode, "sorcery" | "flyer") {
                println!("TRACE bite-{mode}|{}", cast.is_ok());
                continue;
            }
            cast?;
            if mode == "lost" {
                g.move_from_battlefield(Two, id, forge_native::game::Destination::Hand)?;
            }
        }
        g.resolve_stack()?;
        let (p, q) = (g.player(One), g.player(Two));
        println!(
            "TRACE bite-{mode}|{}|{}|{}|{}|{}|{}",
            p.life,
            p.battlefield
                .iter()
                .filter(|b| b.card.has_type("Creature"))
                .count(),
            q.battlefield.len(),
            p.library.len(),
            p.graveyard.len(),
            q.hand.len()
        );
    }
    for mode in ["first-main", "second-main", "opponent-end", "own-end"] {
        use forge_native::duel::{AiPolicy, PriorityPlay, choose_priority_play};
        let mut p = Player::default();
        for _ in 0..4 {
            p.put_in_play(card("Island")?);
        }
        p.library = vec![card("Forest")?; 20];
        p.hand.push(card("Marang River Regent")?);
        let mut g = Game::with_starting_player(
            [p, Player::default()],
            if mode == "opponent-end" { Two } else { One },
        );
        g.phase = match mode {
            "first-main" => Phase::Main1,
            "second-main" => Phase::Main2,
            _ => Phase::End,
        };
        let play = choose_priority_play(&mut g, One, AiPolicy::default());
        println!(
            "TRACE omen-ai-{mode}|{}",
            matches!(play, Some(PriorityPlay::Omen { .. }))
        );
    }
    Ok(())
}
