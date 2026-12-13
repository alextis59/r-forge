use super::*;
use forge_native::game::{Destination, Phase, card_identity::PlayerZone};

fn trace(mode: &str, step: &str, g: &Game) {
    let (p, q) = (g.player(One), g.player(Two));
    let mut creatures: Vec<_> = p
        .battlefield
        .iter()
        .filter_map(|b| {
            let (power, toughness) = b.power_toughness()?;
            Some(format!(
                "{}/{power}/{toughness}/{}/{}/{}",
                b.card.name,
                b.card.printed_mana_value(),
                b.keywords().menace,
                b.meld_partner().is_some()
            ))
        })
        .collect();
    creatures.sort();
    let names = |cards: &[Card]| {
        let mut names: Vec<_> = cards.iter().map(|c| c.name).collect();
        names.sort_unstable();
        names.join(",")
    };
    println!(
        "TRACE meld-{mode}-{step}|{}|{}|{}|{}|{}|{}",
        creatures.join(","),
        names(&p.hand),
        names(&p.exile),
        names(&p.graveyard),
        names(&q.graveyard),
        g.stack_size()
    );
}

pub(super) fn stifle<'a>(g: &mut Game<'a>, spell: Card<'a>) -> Result<(), String> {
    let trigger = g
        .abilities_on_stack()
        .last()
        .ok_or("missing triggered ability")?
        .id;
    g.add_card_to_zone(Two, PlayerZone::Hand, spell);
    g.cast_with_priority(Two, CastFrom::Hand(0), Target::Ability(trigger), 0)?;
    Ok(())
}

pub(super) fn run(db: &Catalog) -> Result<(), String> {
    let card = |name| parse_card(db.get(name).ok_or("missing meld scenario card")?);
    for mode in [
        "meld",
        "bounce",
        "destroy",
        "counter",
        "missing",
        "opponents",
        "interrupted",
        "entry-counter",
        "cleanup",
        "clone",
        "token",
        "extra-partner",
        "source-gone",
    ] {
        let (mut p, mut q) = (Player::default(), Player::default());
        p.put_in_play(card("Grizzly Bears")?);
        for _ in 0..3 {
            q.put_in_play(card("Swamp")?);
        }
        for _ in 0..2 {
            q.put_in_play(card("Island")?);
        }
        for _ in 0..4 {
            p.put_in_play(card("Island")?);
        }
        p.put_in_play(card("Graf Rats")?);
        let source = p.battlefield.last().unwrap().id;
        let mut partner = card("Midnight Scavengers")?;
        partner.is_token = mode == "token";
        if mode == "opponents" {
            q.put_in_play(partner);
        } else if mode != "missing" {
            p.put_in_play(partner);
        }
        if mode == "extra-partner" {
            p.put_in_play(card("Midnight Scavengers")?);
        }
        let partner = p.battlefield.last().unwrap().id;
        let mut g = Game::new([p, q]);
        g.phase = Phase::Main1;
        g.advance()?;
        trace(mode, "begin", &g);
        match mode {
            "interrupted" => g.move_from_battlefield(One, partner, Destination::Hand)?,
            "source-gone" => g.move_from_battlefield(One, source, Destination::Hand)?,
            "counter" => stifle(&mut g, card("Stifle")?)?,
            "entry-counter" => {
                g.resolve_top()?;
                trace(mode, "entered", &g);
                stifle(&mut g, card("Stifle")?)?;
            }
            _ => {}
        }
        g.resolve_stack()?;
        trace(mode, "resolved", &g);
        if matches!(mode, "destroy" | "bounce") {
            let id = g
                .player(One)
                .battlefield
                .iter()
                .find(|b| b.meld_partner().is_some())
                .ok_or("missing Chittering Host")?
                .id;
            g.add_card_to_zone(
                Two,
                PlayerZone::Hand,
                card(if mode == "destroy" {
                    "Murder"
                } else {
                    "Unsummon"
                })?,
            );
            g.cast_with_priority(
                Two,
                CastFrom::Hand(0),
                Target::Creature {
                    controller: One,
                    id,
                },
                0,
            )?;
            g.resolve_stack()?;
            trace(mode, "departed", &g);
        }
        if mode == "cleanup" {
            g.add_card_to_zone(One, PlayerZone::Battlefield, card("Hill Giant")?);
            g.phase = Phase::End;
            g.advance()?;
            trace(mode, "cleaned", &g);
        }
        if mode == "clone" {
            g.phase = Phase::Main2;
            g.add_card_to_zone(One, PlayerZone::Hand, card("Clone")?);
            g.cast_from(CastFrom::Hand(0), Target::None)?;
            g.resolve_stack()?;
            trace(mode, "copied", &g);
        }
    }
    for mode in ["recover", "no-target", "target-gone"] {
        let mut p = Player::default();
        for _ in 0..5 {
            p.put_in_play(card("Swamp")?);
        }
        let mut g = Game::new([p, Player::default()]);
        g.phase = Phase::Main1;
        g.add_card_to_zone(One, PlayerZone::Graveyard, card("Hill Giant")?);
        let target = if mode == "no-target" {
            None
        } else {
            Some(g.add_card_to_zone(One, PlayerZone::Graveyard, card("Centaur Courser")?))
        };
        g.add_card_to_zone(One, PlayerZone::Hand, card("Midnight Scavengers")?);
        g.cast_from(CastFrom::Hand(0), Target::None)?;
        g.resolve_top()?;
        trace(mode, "entered", &g);
        if mode == "target-gone" {
            let index = g
                .player(One)
                .graveyard
                .iter()
                .position(|c| c.game_id == target)
                .unwrap();
            g.exile_from_graveyard(One, index)?;
        }
        g.resolve_stack()?;
        trace(mode, "resolved", &g);
    }
    angels(db)?;
    Ok(())
}

fn angels(db: &Catalog) -> Result<(), String> {
    let card = |name| parse_card(db.get(name).ok_or("missing angel scenario card")?);
    for mode in [
        "angels",
        "human",
        "no-angel",
        "stifle-return",
        "stifle-meld",
        "counter-bruna",
        "angel-gone",
        "destroy-brisela",
        "restrict",
    ] {
        let (mut p, mut q) = (Player::default(), Player::default());
        for _ in 0..7 {
            p.put_in_play(card("Plains")?);
        }
        for _ in 0..2 {
            q.put_in_play(card("Island")?);
        }
        for _ in 0..4 {
            q.put_in_play(card("Mountain")?);
            q.put_in_play(card("Plains")?);
        }
        let mut g = Game::new([p, q]);
        g.phase = Phase::Main1;
        g.add_card_to_zone(One, PlayerZone::Graveyard, card("Grizzly Bears")?);
        g.add_card_to_zone(Two, PlayerZone::Graveyard, card("Serra Angel")?);
        let target = if mode == "no-angel" {
            None
        } else {
            Some(g.add_card_to_zone(
                One,
                PlayerZone::Graveyard,
                card(if mode == "human" {
                    "Midnight Scavengers"
                } else {
                    "Gisela, the Broken Blade"
                })?,
            ))
        };
        g.add_card_to_zone(One, PlayerZone::Hand, card("Bruna, the Fading Light")?);
        g.cast_from(CastFrom::Hand(0), Target::None)?;
        trace(mode, "cast", &g);
        if mode == "stifle-return" {
            stifle(&mut g, card("Stifle")?)?;
        }
        if mode == "angel-gone" {
            let index = g
                .player(One)
                .graveyard
                .iter()
                .position(|c| c.game_id == target)
                .unwrap();
            g.exile_from_graveyard(One, index)?;
        }
        if mode == "counter-bruna" {
            let spell = Target::Spell(g.top_spell_id().unwrap());
            g.add_card_to_zone(Two, PlayerZone::Hand, card("Counterspell")?);
            g.cast_with_priority(Two, CastFrom::Hand(0), spell, 0)?;
        }
        g.resolve_stack()?;
        trace(mode, "settled", &g);
        g.phase = Phase::Main2;
        g.advance()?;
        trace(mode, "end", &g);
        if mode == "stifle-meld" {
            stifle(&mut g, card("Stifle")?)?;
        }
        g.resolve_stack()?;
        trace(mode, "resolved", &g);
        if mode == "restrict" {
            for name in ["Lightning Bolt", "Lightning Blast"] {
                g.add_card_to_zone(Two, PlayerZone::Hand, card(name)?);
                let index = g.player(Two).hand.len() - 1;
                let allowed = g
                    .cast_with_priority(Two, CastFrom::Hand(index), Target::Player(One), 0)
                    .is_ok();
                g.resolve_stack()?;
                let mut graveyard: Vec<_> =
                    g.player(Two).graveyard.iter().map(|c| c.name).collect();
                graveyard.sort_unstable();
                println!(
                    "TRACE meld-restrict-{name}|{allowed}|{}",
                    graveyard.join(",")
                );
            }
        }
        if mode == "destroy-brisela" {
            g.active = Two;
            g.phase = Phase::Main1;
            g.add_card_to_zone(Two, PlayerZone::Hand, card("Wrath of God")?);
            g.cast_from(CastFrom::Hand(0), Target::None)?;
            g.resolve_stack()?;
            trace(mode, "departed", &g);
        }
    }
    for mode in ["rager", "stifle-rager"] {
        let (mut p, mut q) = (Player::default(), Player::default());
        for _ in 0..3 {
            p.put_in_play(card("Swamp")?);
        }
        q.put_in_play(card("Island")?);
        p.library.push(card("Plains")?);
        p.hand.push(card("Phyrexian Rager")?);
        let mut g = Game::new([p, q]);
        g.phase = Phase::Main1;
        g.cast_from(CastFrom::Hand(0), Target::None)?;
        g.resolve_top()?;
        if mode == "stifle-rager" {
            stifle(&mut g, card("Stifle")?)?;
        }
        g.resolve_stack()?;
        let p = g.player(One);
        println!(
            "TRACE meld-{mode}-draw|{}|{}",
            p.life,
            p.hand.iter().map(|c| c.name).collect::<Vec<_>>().join(",")
        );
    }
    Ok(())
}
