use super::*;
use forge_native::{
    duel::main_phase_with_limit,
    game::{
        CastFrom, Phase,
        depths::PermanentRef,
        rooms::Door::{self, Left, Right},
    },
};

fn state(label: &str, g: &Game, room: &Card) {
    let p = g.player(One);
    let doors = u8::from(room.door_is_open(Left)) + 2 * u8::from(room.door_is_open(Right));
    let keys = p
        .battlefield
        .iter()
        .filter(|b| b.card.name == "Keys to the House")
        .count();
    let tokens = p.battlefield.iter().filter(|b| b.card.is_token).count();
    println!(
        "TRACE room-{label}|{}|{}|{doors}|{}|{}|{}|{keys}|{tokens}|{}|{}",
        room.display_name(),
        room.printed_mana_value(),
        p.life,
        p.hand.len(),
        g.player(Two).battlefield.len(),
        g.stack_size(),
        g.player(Two).life
    );
}
pub(super) fn run(cat: &Catalog) -> Result<(), String> {
    let card = |n: &str| parse_card(cat.get(n).ok_or_else(|| format!("missing {n}"))?);
    for refresh in [false, true] {
        for mode in ["already-open", "one-locked", "bounce", "lethal"] {
            let mut p = Player::default();
            p.life = if mode == "lethal" { 2 } else { 20 };
            p.put_in_play(card(if mode == "lethal" {
                "Derelict Attic"
            } else {
                "Bottomless Pool"
            })?);
            p.put_in_play(card("Keys to the House")?);
            for _ in 0..5 {
                p.put_in_play(card("Island")?)
            }
            let mut q = Player::default();
            if mode == "bounce" {
                q.put_in_play(card("Grizzly Bears")?)
            }
            if mode == "lethal" {
                p.library = vec![card("Swamp")?; 20];
            }
            let mut g = Game::new([p, q]);
            g.phase = Phase::Main1;
            let open: &[Door] = match mode {
                "already-open" => &[Left, Right],
                "one-locked" => &[Left],
                _ => &[],
            };
            g.set_room_snapshot(
                PermanentRef {
                    controller: One,
                    id: 0,
                },
                if refresh { open } else { &[Left, Right] },
                open,
            )?;
            let mode = format!("{}-{mode}", if refresh { "current" } else { "snapshot" });
            state(
                &format!("{mode}-before"),
                &g,
                &g.player(One).battlefield[0].card,
            );
            main_phase_with_limit(&mut g, Default::default(), 1)?;
            state(
                &format!("{mode}-after"),
                &g,
                &g.player(One).battlefield[0].card,
            );
        }
    }
    for (name, land, eerie) in [
        ("Bottomless Pool", "Island", false),
        ("Derelict Attic", "Swamp", false),
        ("Glassworks", "Mountain", false),
        ("Grand Entryway", "Plains", false),
        ("Grand Entryway", "Plains", true),
    ] {
        for (door, side) in [(Left, "left"), (Right, "right")] {
            let mut p = Player::default();
            for _ in 0..8 {
                p.put_in_play(card(land)?);
            }
            p.library = vec![card(land)?; 8];
            p.put_in_play(card("Grizzly Bears")?);
            let mut q = Player::default();
            q.put_in_play(card("Grizzly Bears")?);
            if eerie {
                p.put_in_play(card("Balemurk Leech")?);
                q.put_in_play(card("Balemurk Leech")?);
            }
            p.hand.push(card(name)?);
            let mut g = Game::new([p, q]);
            g.phase = Phase::Main1;
            let label = format!("{name}-{side}{}", if eerie { "-eerie" } else { "" });
            state(&format!("{label}-hand"), &g, &g.player(One).hand[0]);
            g.cast_room_door(CastFrom::Hand(0), door)?;
            state(
                &format!("{label}-stack"),
                &g,
                g.stack_cards().next().unwrap(),
            );
            g.resolve_top()?;
            let room = |s: &Game| {
                s.player(One)
                    .battlefield
                    .iter()
                    .position(|b| b.card.room.is_some())
                    .unwrap()
            };
            state(
                &format!("{label}-enters"),
                &g,
                &g.player(One).battlefield[room(&g)].card,
            );
            g.resolve_stack()?;
            state(
                &format!("{label}-resolved"),
                &g,
                &g.player(One).battlefield[room(&g)].card,
            );
            if eerie {
                let other = if door == Left { Right } else { Left };
                let id = g.player(One).battlefield[room(&g)].id;
                g.play_room_action(
                    One,
                    forge_native::game::rooms::Action::Unlock {
                        room: id,
                        door: other,
                    },
                )?;
                state(
                    &format!("{label}-unlocked"),
                    &g,
                    &g.player(One).battlefield[room(&g)].card,
                );
                g.resolve_stack()?;
                state(
                    &format!("{label}-complete"),
                    &g,
                    &g.player(One).battlefield[room(&g)].card,
                );
            }
        }
    }
    Ok(())
}
