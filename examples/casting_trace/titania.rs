use super::*;
use forge_native::game::{
    Destination, Phase, board_ability, card_identity::PlayerZone, depths::PermanentRef,
};
const TITANIA: &str = "Titania, Voice of Gaea";
const ARGOTH: &str = "Argoth, Sanctum of Nature";
const AVATAR: &str = "Titania, Gaea Incarnate";

fn trace(mode: &str, step: &str, g: &Game) {
    let p = g.player(One);
    let mut field: Vec<_> = p
        .battlefield
        .iter()
        .map(|b| {
            let stats = b.power_toughness().map_or_else(
                || "-".into(),
                |(power, toughness)| format!("{power}/{toughness}"),
            );
            format!(
                "{}/{stats}/{}/{}/{}/{}",
                b.card.name,
                b.card.is_land(),
                b.tapped,
                b.has_haste(),
                b.plus_one_counters
            )
        })
        .collect();
    field.sort_unstable();
    let names = |cards: &[Card]| {
        let mut names: Vec<_> = cards.iter().map(|c| c.name).collect();
        names.sort_unstable();
        names.join(",")
    };
    println!(
        "TRACE titania-{mode}-{step}|{}|{}|{}|{}|{}|{}",
        g.stack_size(),
        p.life,
        field.join(","),
        names(&p.hand),
        names(&p.graveyard),
        names(&p.exile)
    );
}

pub(super) fn run(db: &Catalog) -> Result<(), String> {
    let card = |name| {
        parse_card(db.get(name).ok_or("missing Titania scenario card")?)
            .map_err(|e| format!("{name}: {e}"))
    };
    for mode in [
        "meld",
        "three",
        "no-partner",
        "stifle",
        "stifle-return",
        "land-gone",
        "partner-gone",
        "animate",
        "stifle-animate",
        "animate-gone",
    ] {
        let mut p = Player::default();
        p.put_in_play(card(TITANIA)?);
        if mode != "no-partner" {
            p.put_in_play(card(ARGOTH)?);
        }
        p.put_in_play(card("Forest")?);
        let target = p.battlefield.last().unwrap().id;
        if mode.contains("animate") {
            for _ in 0..3 {
                p.put_in_play(card("Forest")?);
            }
        }
        let mut q = Player::default();
        q.put_in_play(card("Island")?);
        for name in ["Swamp", "Forest", "Mountain", "Grizzly Bears"] {
            p.graveyard.push(card(name)?);
        }
        if mode != "three" {
            p.graveyard.push(card("Plains")?);
        }
        q.graveyard.push(card("Island")?);
        let mut g = Game::new([p, q]);
        assert_eq!(g.phase, Phase::Upkeep);
        trace(mode, "upkeep", &g);
        match mode {
            "stifle" => super::meld::stifle(&mut g, card("Stifle")?)?,
            "land-gone" => g.exile_from_graveyard(One, 0)?,
            "partner-gone" => g.move_from_battlefield(One, 1, Destination::Hand)?,
            _ => {}
        }
        if g.stack_size() > 0 {
            g.resolve_top()?;
        }
        trace(mode, "after-meld", &g);
        if mode == "stifle-return" {
            super::meld::stifle(&mut g, card("Stifle")?)?;
        }
        g.resolve_stack()?;
        trace(mode, "returned", &g);
        if mode.contains("animate") {
            g.phase = Phase::Main1;
            let source = g
                .player(One)
                .battlefield
                .iter()
                .find(|b| b.card.name == AVATAR)
                .ok_or("missing combined Titania")?
                .id;
            g.activate_board_ability(board_ability::Play {
                source: PermanentRef {
                    controller: One,
                    id: source,
                },
                ability: 0,
                targets: board_ability::Targets::One(PermanentRef {
                    controller: One,
                    id: target,
                }),
            })?;
            trace(mode, "paid", &g);
            if mode == "stifle-animate" {
                super::meld::stifle(&mut g, card("Stifle")?)?;
            }
            if mode == "animate-gone" {
                g.move_from_battlefield(One, target, Destination::Hand)?;
            }
            g.resolve_stack()?;
            trace(mode, "animated", &g);
        }
    }
    for mode in [
        "land-alone",
        "land-green",
        "land-nonlegend",
        "bear",
        "bear-stifle",
        "mill-one",
        "mill-three",
        "mill-none",
    ] {
        let mut p = Player::default();
        let mut q = Player::default();
        if mode == "land-green" || mode.starts_with("mill") {
            p.put_in_play(card(TITANIA)?);
        }
        if mode == "land-nonlegend" {
            p.put_in_play(card("Grizzly Bears")?);
        }
        if mode.starts_with("land") {
            let mut g = Game::new([p, q]);
            g.phase = Phase::Main1;
            g.add_card_to_zone(One, PlayerZone::Hand, card(ARGOTH)?);
            g.play_land(0)?;
            g.resolve_stack()?;
            trace(mode, "entered", &g);
            continue;
        }
        p.put_in_play(card(ARGOTH)?);
        let id = p.battlefield.last().unwrap().id;
        for _ in 0..4 {
            p.put_in_play(card("Forest")?);
        }
        q.put_in_play(card("Island")?);
        let mut g = Game::new([p, q]);
        g.phase = Phase::Main1;
        for i in 0..3 {
            let land = mode == "mill-three" || mode == "mill-one" && i == 0;
            g.add_card_to_zone(
                One,
                PlayerZone::Library,
                card(if land { "Forest" } else { "Grizzly Bears" })?,
            );
        }
        g.activate_tokens(One, id)?;
        trace(mode, "paid", &g);
        if mode == "bear-stifle" {
            super::meld::stifle(&mut g, card("Stifle")?)?;
        }
        if g.stack_size() > 0 {
            g.resolve_top()?;
        }
        trace(mode, "milled", &g);
        g.resolve_stack()?;
        trace(mode, "settled", &g);
    }
    Ok(())
}
