use super::*;
use forge_native::game::{
    Destination, Phase, SpellMana, card_identity::PlayerZone, depths::PermanentRef,
};

fn trace(mode: &str, step: &str, game: &Game) {
    let (p, q) = (game.player(One), game.player(Two));
    let mut creatures: Vec<_> = p
        .battlefield
        .iter()
        .filter_map(|b| {
            let (power, toughness) = b.power_toughness()?;
            Some(format!(
                "{}/{power}/{toughness}/{}/{}/{}",
                b.card.name,
                b.mutation_count(),
                b.keywords().reach,
                b.keywords().flying
            ))
        })
        .collect();
    creatures.sort();
    let names = |cards: &[Card]| {
        let mut list: Vec<_> = cards.iter().map(|c| c.name).collect();
        list.sort_unstable();
        list.join(",")
    };
    println!(
        "TRACE mutate-{mode}-{step}|{}|{}|{}|{}|{}|{}",
        creatures.join(","),
        game.stack_size(),
        names(&p.hand),
        names(&p.graveyard),
        names(&q.graveyard),
        names(&p.exile)
    );
}

pub(super) fn run(db: &Catalog) -> Result<(), String> {
    let card = |name| parse_card(db.get(name).ok_or("missing mutation card")?);
    for mode in [
        "above", "below", "lost", "counter", "stifle", "twice", "bounce", "exile",
    ] {
        let (mut p, mut q) = (Player::default(), Player::default());
        for _ in 0..7 {
            p.put_in_play(card("Forest")?);
        }
        for _ in 0..3 {
            p.put_in_play(card("Island")?);
        }
        for _ in 0..2 {
            q.put_in_play(card("Island")?);
        }
        q.put_in_play(card("Sol Ring")?);
        p.put_in_play(card(if mode == "below" {
            "Colossal Dreadmaw"
        } else {
            "Grizzly Bears"
        })?);
        p.library = vec![card("Plains")?; 5];
        let target = PermanentRef {
            controller: One,
            id: p.battlefield.last().unwrap().id,
        };
        p.hand.push(card("Gemrazer")?);
        let mut g = Game::new([p, q]);
        g.phase = Phase::Main1;
        g.cast_from_with_mana(
            One,
            CastFrom::Hand(0),
            target.target(),
            0,
            SpellMana::Mutate,
        )?;
        trace(mode, "cast", &g);
        if mode == "lost" {
            g.move_from_battlefield(One, target.id, Destination::Hand)?;
        }
        if mode == "counter" {
            let spell = Target::Spell(g.top_spell_id().unwrap());
            g.add_card_to_zone(Two, PlayerZone::Hand, card("Counterspell")?);
            g.cast_from_with_mana(Two, CastFrom::Hand(0), spell, 0, SpellMana::Printed)?;
            g.resolve_stack()?;
        } else {
            g.resolve_top()?;
        }
        trace(mode, "merged", &g);
        if mode == "stifle" {
            let trigger = Target::Ability(
                g.abilities_on_stack()
                    .next()
                    .ok_or("missing mutate trigger")?
                    .id,
            );
            g.add_card_to_zone(Two, PlayerZone::Hand, card("Stifle")?);
            g.cast_from_with_mana(Two, CastFrom::Hand(0), trigger, 0, SpellMana::Printed)?;
        }
        g.resolve_stack()?;
        if mode == "twice" {
            g.add_card_to_zone(Two, PlayerZone::Battlefield, card("Mind Stone")?);
            g.add_card_to_zone(One, PlayerZone::Hand, card("Dreamtail Heron")?);
            g.cast_from_with_mana(
                One,
                CastFrom::Hand(0),
                target.target(),
                0,
                SpellMana::Mutate,
            )?;
            g.resolve_top()?;
            trace(mode, "second", &g);
            g.resolve_stack()?;
        }
        if mode == "bounce" {
            g.move_from_battlefield(One, target.id, Destination::Hand)?;
        }
        if mode == "exile" {
            g.move_from_battlefield(One, target.id, Destination::Exile)?;
        }
        trace(mode, "done", &g);
    }
    for name in [
        "Gemrazer",
        "Cubwarden",
        "Glowstone Recluse",
        "Vulpikeet",
        "Migratory Greathorn",
        "Insatiable Hemophage",
        "Chittering Harvester",
        "Majestic Auricorn",
        "Dirge Bat",
        "Trumpeting Gnarr",
    ] {
        let (mut p, mut q) = (Player::default(), Player::default());
        for land in ["Plains", "Island", "Swamp", "Forest"] {
            for _ in 0..4 {
                p.put_in_play(card(land)?);
            }
        }
        p.library = vec![card("Mountain")?; 5];
        q.put_in_play(card("Grizzly Bears")?);
        p.put_in_play(card("Young Wolf")?);
        let target = PermanentRef {
            controller: One,
            id: p.battlefield.last().unwrap().id,
        };
        p.hand.push(card(name)?);
        let mut g = Game::new([p, q]);
        g.phase = Phase::Main1;
        g.cast_from_with_mana(
            One,
            CastFrom::Hand(0),
            target.target(),
            0,
            SpellMana::Mutate,
        )?;
        g.resolve_top()?;
        trace(name, "trigger", &g);
        g.resolve_stack()?;
        trace(name, "resolved", &g);
        let p = g.player(One);
        println!(
            "TRACE mutate-{name}-outcome|{}/{}|{}|{}",
            p.life,
            g.player(Two).life,
            p.library.len(),
            p.battlefield
                .iter()
                .filter(|b| b.card.name == "Mountain" && b.tapped)
                .count()
        );
        if name == "Gemrazer" {
            for _ in 0..3 {
                g.add_card_to_zone(Two, PlayerZone::Battlefield, card("Swamp")?);
            }
            g.add_card_to_zone(Two, PlayerZone::Hand, card("Murder")?);
            g.cast_with_priority(Two, CastFrom::Hand(0), target.target(), 0)?;
            g.resolve_stack()?;
            trace(name, "undying", &g);
        }
    }
    Ok(())
}
