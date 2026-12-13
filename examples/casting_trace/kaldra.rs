use super::{Card, Catalog, Game, One, Player, Target, Two, parse_card};
use forge_native::game::{Destination, Phase};

fn token_state(mode: &str, step: &str, g: &Game) {
    let mine = &g.player(One).battlefield;
    let avatars: Vec<_> = mine
        .iter()
        .filter(|b| b.card.is_token && b.card.name == "Kaldra")
        .collect();
    let mut stats = avatars
        .iter()
        .map(|b| {
            let (p, t) = b.power_toughness().unwrap();
            let k = b.keywords();
            format!(
                "{p}/{t}/{}/{}/{}/{}",
                k.first_strike, k.trample, k.haste, k.indestructible
            )
        })
        .collect::<Vec<_>>();
    stats.sort();
    let equipped = mine
        .iter()
        .filter(|b| {
            b.equipment_target(One)
                .is_some_and(|r| r.controller == One && avatars.iter().any(|a| a.id == r.id))
        })
        .count();
    let protected = mine
        .iter()
        .chain(&g.player(Two).battlefield)
        .filter(|b| b.card.has_type("Equipment") && b.has_indestructible())
        .count();
    let stats = if avatars.is_empty() {
        "-".to_owned()
    } else {
        stats.join(",")
    };
    println!(
        "TRACE kaldra-token-{mode}-{step}|{}|{equipped}|{stats}|{protected}|{}",
        avatars.len(),
        g.stack_size()
    );
}

pub(super) fn run(cat: &Catalog) -> Result<(), String> {
    let card = |n: &str| -> Result<Card, String> {
        parse_card(cat.get(n).ok_or("missing Kaldra trace card")?)
    };
    for mode in ["all", "missing", "response", "opponent", "double", "again"] {
        let (mut p, mut q) = (Player::default(), Player::default());
        p.put_in_play(card("Helm of Kaldra")?);
        p.put_in_play(card("Sword of Kaldra")?);
        if mode != "missing" {
            let owner = if mode == "opponent" { &mut q } else { &mut p };
            owner.put_in_play(card("Shield of Kaldra")?);
        }
        if mode == "double" {
            p.put_in_play(card("Doubling Season")?);
        }
        for _ in 0..3 {
            p.put_in_play(card("Plains")?);
        }
        let mut g = Game::new([p, q]);
        g.phase = Phase::Main1;
        token_state(mode, "before", &g);
        g.activate_tokens(One, 0)?;
        token_state(mode, "activated", &g);
        if mode == "response" {
            g.move_from_battlefield(One, 2, Destination::Hand)?;
        }
        g.resolve_stack()?;
        token_state(mode, "resolved", &g);
        if mode == "again" {
            g.activate_tokens(One, 0)?;
            g.resolve_stack()?;
            token_state(mode, "second", &g);
        }
    }
    for mode in ["hit", "left", "sword-left", "lethal", "player"] {
        let (mut p, mut q) = (Player::default(), Player::default());
        p.put_in_play(card("Sword of Kaldra")?);
        p.put_in_play(card("Prodigal Pyromancer")?);
        p.battlefield[0].attached_to = Some(1);
        q.put_in_play(card(if mode == "lethal" {
            "Llanowar Elves"
        } else {
            "Darksteel Myr"
        })?);
        let mut g = Game::new([p, q]);
        g.phase = Phase::Main1;
        let target = if mode == "player" {
            Target::Player(Two)
        } else {
            Target::Creature {
                controller: Two,
                id: 0,
            }
        };
        g.activate_damage(One, 1, target)?;
        for step in ["activated", "dealt", "response", "resolved"] {
            match step {
                "dealt" => g.resolve_top()?,
                "response" if mode == "left" => {
                    g.move_from_battlefield(Two, 0, Destination::Hand)?
                }
                "response" if mode == "sword-left" => {
                    g.move_from_battlefield(One, 0, Destination::Hand)?
                }
                "resolved" => g.resolve_stack()?,
                _ => {}
            }
            let q = g.player(Two);
            println!(
                "TRACE kaldra-damage-{mode}-{step}|{}|{}|{}|{}|{}|{}",
                q.battlefield.len(),
                q.hand.len(),
                q.graveyard.len(),
                q.exile.len(),
                q.life,
                g.stack_size()
            );
        }
    }
    let mut p = Player::default();
    for n in [
        "Cobbled Wings",
        "Grizzly Bears",
        "Squire",
        "Thundercloud Elemental",
    ] {
        p.put_in_play(card(n)?);
    }
    for _ in 0..8 {
        p.put_in_play(card("Island")?);
    }
    p.battlefield[0].attached_to = Some(1);
    let mut g = Game::new([p, Player::default()]);
    g.phase = Phase::Main1;
    for stage in ["attached", "grounded", "same", "moved", "returned"] {
        match stage {
            "grounded" => g.activate_board_ability(forge_native::game::board_ability::Play {
                source: forge_native::game::depths::PermanentRef {
                    controller: One,
                    id: 3,
                },
                ability: 1,
                targets: forge_native::game::board_ability::Targets::All,
            })?,
            "same" | "returned" => g.equip(0, 1)?,
            "moved" => g.equip(0, 2)?,
            _ => {}
        }
        g.resolve_stack()?;
        let board = &g.player(One).battlefield;
        println!(
            "TRACE equipment-flight-{stage}|{}|{}|{}",
            board[1].keywords().flying,
            board[2].keywords().flying,
            board[3].keywords().flying
        );
    }
    Ok(())
}
