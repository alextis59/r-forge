use super::*;
use forge_native::game::{InPlay, Phase};

fn card<'a>(cat: &'a Catalog, name: &str) -> Result<Card<'a>, String> {
    parse_card(cat.get(name).ok_or("missing face trace card")?)
}
fn delver(cat: &Catalog, top: &str, bounce: bool) -> Result<(), String> {
    let mut p = Player::default();
    p.put_in_play(card(cat, "Delver of Secrets")?);
    if !top.is_empty() {
        p.library.push(card(cat, top)?);
    }
    let mut q = Player::default();
    q.put_in_play(card(cat, "Island")?);
    q.hand.push(card(cat, "Unsummon")?);
    let mut g = Game::new([p, q]);
    for phase in ["trigger", "resolved"] {
        if phase == "resolved" {
            if bounce {
                g.cast_without_paying(
                    Two,
                    0,
                    Target::Creature {
                        controller: One,
                        id: 0,
                    },
                )?;
            }
            g.resolve_stack()?;
        }
        let p = g.player(One);
        println!(
            "TRACE delver-{top}-{bounce}-{phase}|{}|{}|{}|{}",
            p.battlefield.first().map_or("gone", |b| b.card.name),
            p.library.len(),
            p.hand.len(),
            g.stack_size()
        );
    }
    Ok(())
}
fn body(b: Option<&InPlay>) -> String {
    let Some(b) = b else { return "-".into() };
    let name = if b.card.face_down {
        if b.card.has_type("Cyberman") {
            "Cyberman"
        } else {
            "down"
        }
    } else {
        b.card.name
    };
    let (p, t) = b.power_toughness().unwrap();
    format!("{name}/{p}/{t}")
}
fn face_changes(cat: &Catalog) -> Result<(), String> {
    let spells = [
        "Backslide",
        "Break Open",
        "Cyber Conversion",
        "Ixidron",
        "Showstopping Surprise",
    ];
    let mut p = Player::default();
    for _ in 0..7 {
        p.put_in_play(card(cat, "Island")?);
    }
    for _ in 0..5 {
        p.put_in_play(card(cat, "Mountain")?);
    }
    p.put_in_play(card(cat, "Grizzly Bears")?);
    p.put_in_play(card(cat, "Delver of Secrets")?);
    for _ in 0..6 {
        p.put_in_play(card(cat, "Mountain")?);
    }
    for spell in spells {
        p.hand.push(card(cat, spell)?);
    }
    let mut q = Player::default();
    q.put_in_play(card(cat, "Ruthless Ripper")?);
    let mut g = Game::before_first_upkeep([p, q], One);
    g.phase = Phase::Main1;
    for name in spells {
        let target = match name {
            "Ixidron" => Target::None,
            "Cyber Conversion" | "Showstopping Surprise" => Target::Creature {
                controller: One,
                id: 12,
            },
            _ => Target::Creature {
                controller: Two,
                id: 0,
            },
        };
        g.cast_main(0, target)?;
        for phase in ["cast", "resolves", "settled"] {
            if phase == "resolves" {
                g.resolve_top()?
            }
            if phase == "settled" {
                g.resolve_stack()?
            }
            let p = g.player(One);
            println!(
                "TRACE faces-{name}-{phase}|{}|{}|{}|{}|{}|{}",
                body(p.battlefield.iter().find(|b| b.id == 12)),
                body(p.battlefield.iter().find(|b| b.id == 13)),
                body(g.player(Two).battlefield.first()),
                body(p.battlefield.iter().find(|b| b.card.name == "Ixidron")),
                p.life,
                g.stack_size()
            );
        }
    }
    Ok(())
}
fn ponder(cat: &Catalog) -> Result<(), String> {
    let mut p = Player::default();
    for _ in 0..5 {
        p.put_in_play(card(cat, "Island")?);
    }
    for name in ["Young Pyromancer", "Talrand, Sky Summoner"] {
        p.put_in_play(card(cat, name)?);
    }
    for name in ["Shock", "Storm Crow", "Lightning Bolt", "Island"] {
        p.library.push(card(cat, name)?);
    }
    p.hand.push(card(cat, "Ponder")?);
    let mut g = Game::new([p, Player::default()]);
    g.phase = Phase::Main1;
    g.cast_main(0, Target::None)?;
    for phase in ["cast", "tokens", "resolved"] {
        if phase == "tokens" {
            while g.stack_size() > 1 {
                g.resolve_top()?;
            }
        }
        if phase == "resolved" {
            g.resolve_stack()?;
        }
        let p = g.player(One);
        let library = p
            .library
            .iter()
            .rev()
            .map(|c| c.name)
            .collect::<Vec<_>>()
            .join(",");
        let hand = p.hand.iter().map(|c| c.name).collect::<Vec<_>>().join(",");
        let mut tokens: Vec<_> = p
            .battlefield
            .iter()
            .filter(|b| b.card.is_token)
            .map(|b| {
                let (p, t) = b.power_toughness().unwrap();
                format!("{p}/{t}")
            })
            .collect();
        tokens.sort();
        println!(
            "TRACE ponder-{phase}|{library}|{hand}|{}|{}",
            tokens.join(","),
            g.stack_size()
        );
    }
    Ok(())
}
pub(super) fn run(cat: &Catalog) -> Result<(), String> {
    for top in ["Lightning Bolt", "Ponder", "Grizzly Bears", ""] {
        delver(cat, top, false)?;
    }
    delver(cat, "Lightning Bolt", true)?;
    face_changes(cat)?;
    ponder(cat)
}
