use super::*;
use forge_native::game::{Destination, Phase, SpellMana, card_identity::PlayerZone};

fn state(mode: &str, step: &str, g: &Game) {
    let mut fields = Vec::new();
    for seat in [One, Two] {
        let p = g.player(seat);
        for zone in [&p.hand, &p.graveyard, &p.exile] {
            let mut names = zone.iter().map(|c| c.name).collect::<Vec<_>>();
            names.sort();
            fields.push(names.join(","));
        }
        fields.push(
            p.library
                .iter()
                .rev()
                .map(|c| c.name)
                .collect::<Vec<_>>()
                .join(","),
        );
        let mut names = p
            .battlefield
            .iter()
            .filter(|b| b.power_toughness().is_some())
            .map(|b| b.card.name)
            .collect::<Vec<_>>();
        names.sort();
        fields.push(names.join(","));
        fields.push(
            p.battlefield
                .iter()
                .filter(|b| b.card.is_land() && b.tapped)
                .count()
                .to_string(),
        );
    }
    println!(
        "TRACE evoke-{mode}-{step}|{}|{}",
        g.stack_size(),
        fields.join("|")
    );
}

pub(super) fn run(cat: &Catalog) -> Result<(), String> {
    let card = |n: &str| parse_card(cat.get(n).ok_or("missing evoke trace card")?);
    for mode in [
        "regular",
        "evoke",
        "pan",
        "hush",
        "remove",
        "stifle",
        "counter",
        "remand",
        "lapse",
        "remand-flashback",
        "lapse-flashback",
        "remand-herald",
        "lapse-herald",
        "remand-fizzle",
    ] {
        let mut p = Player::default();
        let mut q = Player::default();
        p.library = vec![card("Plains")?; 6];
        q.library = vec![card("Forest")?; 2];
        for _ in 0..5 {
            p.put_in_play(card("Island")?);
        }
        for _ in 0..3 {
            q.put_in_play(card("Island")?);
        }
        if mode == "pan" {
            p.put_in_play(card("Panharmonicon")?);
        }
        if mode == "hush" {
            q.put_in_play(card("Hushbringer")?);
        }
        if mode.ends_with("herald") {
            q.put_in_play(card("Gaea's Herald")?);
        }
        let mut g = Game::new([p, q]);
        g.phase = Phase::Main1;
        if mode.ends_with("flashback") {
            g.add_card_to_zone(One, PlayerZone::Graveyard, card("Think Twice")?);
            g.cast_with_priority(One, CastFrom::ManaFlashback(0), Target::None, 0)?;
        } else {
            g.add_card_to_zone(One, PlayerZone::Hand, card("Mulldrifter")?);
            g.cast_from_with_mana(
                One,
                CastFrom::Hand(0),
                Target::None,
                0,
                if mode == "regular" {
                    SpellMana::Printed
                } else {
                    SpellMana::Evoke(None)
                },
            )?;
        }
        state(mode, "cast", &g);
        let target = Target::Spell(g.top_spell_id().unwrap());
        if mode.starts_with("remand") || mode.starts_with("lapse") || mode == "counter" {
            let name = if mode.starts_with("remand") {
                "Remand"
            } else if mode.starts_with("lapse") {
                "Memory Lapse"
            } else {
                "Counterspell"
            };
            g.add_card_to_zone(Two, PlayerZone::Hand, card(name)?);
            g.cast_with_priority(Two, CastFrom::Hand(0), target, 0)?;
            if mode.ends_with("fizzle") {
                g.add_card_to_zone(One, PlayerZone::Hand, card("Counterspell")?);
                g.cast_with_priority(One, CastFrom::Hand(0), target, 0)?;
            }
            state(mode, "answer", &g);
        }
        g.resolve_top()?;
        state(mode, "first", &g);
        if mode == "remove" {
            let id = g
                .player(One)
                .battlefield
                .iter()
                .find(|b| b.card.name == "Mulldrifter")
                .ok_or("missing evoked creature")?
                .id;
            g.move_from_battlefield(One, id, Destination::Hand)?;
        }
        if mode == "stifle" {
            let (_, sacrifice) = g
                .stack_targets()
                .next()
                .ok_or("missing sacrifice trigger")?;
            g.add_card_to_zone(Two, PlayerZone::Hand, card("Stifle")?);
            g.cast_with_priority(Two, CastFrom::Hand(0), sacrifice, 0)?;
        }
        g.resolve_stack()?;
        state(mode, "resolved", &g);
    }
    grief(cat)
}

fn grief(cat: &Catalog) -> Result<(), String> {
    let card = |n: &str| parse_card(cat.get(n).ok_or("missing Grief trace card")?);
    for mode in [
        "grief-regular",
        "grief-pitch",
        "grief-land",
        "grief-remove",
        "grief-stifle",
        "grief-counter",
    ] {
        let mut p = Player::default();
        let mut q = Player::default();
        p.library.push(card("Plains")?);
        q.library.clone_from(&p.library);
        let pitch = mode != "grief-regular";
        if !pitch {
            for _ in 0..4 {
                p.put_in_play(card("Swamp")?);
            }
        }
        for _ in 0..2 {
            q.put_in_play(card("Island")?);
        }
        p.hand = vec![card("Gravedigger")?, card("Grief")?];
        q.hand.push(card("Forest")?);
        if mode != "grief-land" {
            q.hand.push(card("Serra Angel")?);
        }
        let mut g = Game::new([p, q]);
        g.phase = Phase::Main1;
        let mana = if pitch {
            SpellMana::Evoke(g.player(One).hand[0].game_id)
        } else {
            SpellMana::Printed
        };
        g.cast_hand_with_mana(One, 1, Target::None, 0, mana)?;
        state(mode, "cast", &g);
        if mode == "grief-counter" {
            let t = Target::Spell(g.top_spell_id().unwrap());
            let i = g.player(Two).hand.len();
            g.add_card_to_zone(Two, PlayerZone::Hand, card("Counterspell")?);
            g.cast_with_priority(Two, CastFrom::Hand(i), t, 0)?;
        }
        g.resolve_top()?;
        state(mode, "first", &g);
        if mode == "grief-remove" {
            let id = g
                .player(One)
                .battlefield
                .iter()
                .find(|b| b.card.name == "Grief")
                .ok_or("missing evoked Grief")?
                .id;
            g.move_from_battlefield(One, id, Destination::Hand)?;
        }
        if mode == "grief-stifle" {
            let (_, t) = g
                .stack_targets()
                .next_back()
                .ok_or("missing discard trigger")?;
            let i = g.player(Two).hand.len();
            g.add_card_to_zone(Two, PlayerZone::Hand, card("Stifle")?);
            g.cast_with_priority(Two, CastFrom::Hand(i), t, 0)?;
        }
        g.resolve_stack()?;
        state(mode, "resolved", &g);
    }
    Ok(())
}
