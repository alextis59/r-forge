use super::{CastFrom, Catalog, Game, One, Player, Target, Two, parse_card};
use forge_native::game::{Phase, cast_restriction::EntryChoice};

pub(super) fn run(catalog: &Catalog) -> Result<(), String> {
    let card = |n: &str| parse_card(catalog.get(n).ok_or_else(|| format!("missing {n}"))?);
    for mode in [
        "natural",
        "both",
        "two-rhythms",
        "lethal",
        "main-two",
        "haste",
        "mixed",
        "scales",
        "season",
        "solemnity",
        "protected",
        "lost-source",
        "opponent",
        "noncreature",
        "token",
    ] {
        let mut players = [Player::default(), Player::default()];
        let caster = if mode == "opponent" { Two } else { One };
        let opponent = caster.opponent();
        if mode != "natural" {
            players[0].put_in_play(card("Rhythm of the Wild")?);
        }
        if mode == "two-rhythms" {
            players[0].put_in_play(card("Rhythm of the Wild")?);
        }
        if mode == "scales" {
            players[0].put_in_play(card("Hardened Scales")?);
        }
        if mode == "season" {
            players[0].put_in_play(card("Doubling Season")?);
        }
        if mode == "solemnity" {
            players[1].put_in_play(card("Solemnity")?);
        }
        let response = matches!(
            mode,
            "protected" | "lost-source" | "opponent" | "noncreature"
        );
        let p = &mut players[caster as usize];
        for n in ["Mountain", "Mountain", "Forest", "Forest", "Plains"] {
            p.put_in_play(card(n)?);
        }
        p.hand.push(card(match mode {
            "noncreature" => "Disenchant",
            "token" => "Raise the Alarm",
            _ => "Zhur-Taa Goblin",
        })?);
        let q = &mut players[opponent as usize];
        for n in ["Island", "Island", "Forest", "Forest"] {
            q.put_in_play(card(n)?);
        }
        if response {
            q.hand.push(card("Counterspell")?);
        }
        if mode == "lost-source" {
            q.hand.push(card("Naturalize")?);
        }
        let mut g = Game::with_starting_player(players, caster);
        g.phase = if mode == "main-two" {
            Phase::Main2
        } else {
            Phase::Main1
        };
        if matches!(mode, "lethal" | "main-two") {
            g.set_life_total(Two, 1);
        }
        let rhythm = g
            .player(One)
            .battlefield
            .iter()
            .find(|b| b.card.name == "Rhythm of the Wild")
            .map(|b| Target::Creature {
                controller: One,
                id: b.id,
            });
        g.cast_main(
            0,
            if mode == "noncreature" {
                rhythm.ok_or("missing Rhythm")?
            } else {
                Target::None
            },
        )?;
        if response {
            let target = g.stack_targets().next_back().ok_or("missing spell")?.1;
            g.cast_with_priority(opponent, CastFrom::Hand(0), target, 0)?;
        }
        if mode == "lost-source" {
            g.cast_with_priority(
                opponent,
                CastFrom::Hand(0),
                rhythm.ok_or("missing Rhythm")?,
                0,
            )?;
        }
        if mode == "haste" || mode == "mixed" {
            g.with_entry_choices(
                &[
                    (caster, EntryChoice::RiotHaste(true)),
                    (caster, EntryChoice::RiotHaste(mode == "haste")),
                ],
                |g| g.resolve_stack(),
            )?;
        } else {
            g.resolve_stack()?;
        }
        let p = g.player(caster);
        let mut bodies: Vec<_> = p
            .battlefield
            .iter()
            .filter_map(|b| {
                let (power, _) = b.power_toughness()?;
                Some(format!(
                    "{}/{}/{}/{}/{power}",
                    b.card.name,
                    b.plus_one_counters,
                    u16::from(b.has_haste()),
                    p.riot_instances(&b.card)
                ))
            })
            .collect();
        bodies.sort();
        let mut grave: Vec<_> = p.graveyard.iter().map(|c| c.name).collect();
        grave.sort();
        println!(
            "TRACE riot-{mode}|{}|{}|{}",
            bodies.join(","),
            grave.join(","),
            g.stack_size()
        );
    }
    conditional_damage(&card)?;
    spider(&card)?;
    Ok(())
}

fn conditional_damage<'a>(
    card: &impl Fn(&str) -> Result<forge_native::game::Card<'a>, String>,
) -> Result<(), String> {
    for mode in [
        "counter",
        "haste",
        "mage-gone",
        "unrest-gone",
        "opposing-mage",
        "ordinary-spell",
    ] {
        let mut players = [Player::default(), Player::default()];
        let shooter = if mode == "opposing-mage" { Two } else { One };
        players[0].put_in_play(card("Uncivil Unrest")?);
        if shooter == Two {
            players[1].put_in_play(card("Rhythm of the Wild")?);
        }
        let owner = &mut players[shooter as usize];
        owner.put_in_play(card("Fervor")?);
        for _ in 0..4 {
            owner.put_in_play(card("Mountain")?);
        }
        owner.hand.push(card("Prodigal Pyromancer")?);
        if mode == "ordinary-spell" {
            players[0].hand.push(card("Shock")?);
        }
        for n in ["Island", "Forest", "Forest"] {
            players[1].put_in_play(card(n)?);
        }
        if mode == "mage-gone" {
            players[1].hand.push(card("Unsummon")?);
        }
        if mode == "unrest-gone" {
            players[1].hand.push(card("Naturalize")?);
        }
        let mut g = Game::with_starting_player(players, shooter);
        g.phase = Phase::Main1;
        g.cast_main(0, Target::None)?;
        if mode == "haste" {
            g.with_entry_choices(&[(shooter, EntryChoice::RiotHaste(true))], |g| {
                g.resolve_stack()
            })?;
        } else {
            g.resolve_stack()?;
        }
        let mage = permanent(&g, shooter, "Prodigal Pyromancer")?;
        if mode == "ordinary-spell" {
            g.cast_main(0, Target::Player(Two))?;
        } else {
            g.activate_damage(shooter, mage.id, Target::Player(Two))?;
        }
        if mode == "mage-gone" {
            g.cast_with_priority(Two, CastFrom::Hand(0), mage.target(), 0)?;
        }
        if mode == "unrest-gone" {
            let target = permanent(&g, One, "Uncivil Unrest")?;
            g.cast_with_priority(Two, CastFrom::Hand(0), target.target(), 0)?;
        }
        g.resolve_stack()?;
        super::record_creature_board("unrest", mode, &g);
    }
    Ok(())
}
fn permanent(
    g: &Game,
    controller: forge_native::game::Seat,
    name: &str,
) -> Result<forge_native::game::depths::PermanentRef, String> {
    let id = g
        .player(controller)
        .battlefield
        .iter()
        .find(|b| b.card.name == name)
        .ok_or_else(|| format!("missing {name}"))?
        .id;
    Ok(forge_native::game::depths::PermanentRef { controller, id })
}
fn spider<'a>(
    card: &impl Fn(&str) -> Result<forge_native::game::Card<'a>, String>,
) -> Result<(), String> {
    for mode in [
        "other-spider",
        "opposing-spider",
        "ordinary-creature",
        "counterspell",
        "stifle",
        "stifle-after-bounce",
        "prevention",
    ] {
        let actor = if mode == "opposing-spider" { Two } else { One };
        let mut players = [Player::default(), Player::default()];
        for _ in 0..2 {
            players[0].put_in_play(card("Mountain")?);
        }
        players[0].hand.push(card("Spider-Punk")?);
        for _ in 0..4 {
            players[actor as usize].put_in_play(card("Forest")?);
        }
        players[0].put_in_play(card("Mountain")?);
        for n in ["Island", "Island", "Island", "Plains"] {
            players[1].put_in_play(card(n)?);
        }
        if mode.contains("spider") || mode == "ordinary-creature" {
            players[actor as usize]
                .hand
                .push(card(if mode == "ordinary-creature" {
                    "Grizzly Bears"
                } else {
                    "Giant Spider"
                })?);
        } else if mode.starts_with("stifle") {
            players[0].put_in_play(card("Prodigal Pyromancer")?);
            players[1].hand.push(card("Stifle")?);
            if mode == "stifle-after-bounce" {
                players[1].hand.push(card("Unsummon")?);
            }
        } else {
            players[0].hand.push(card("Shock")?);
            players[1].hand.push(card(if mode == "prevention" {
                "Mending Hands"
            } else {
                "Counterspell"
            })?);
        }
        let mut g = Game::new(players);
        g.phase = Phase::Main1;
        g.cast_main(0, Target::None)?;
        g.resolve_stack()?;
        g.active = actor;
        if mode.contains("spider") || mode == "ordinary-creature" {
            g.cast_main(0, Target::None)?;
        } else if mode.starts_with("stifle") {
            let mage = permanent(&g, One, "Prodigal Pyromancer")?;
            g.activate_damage(One, mage.id, Target::Player(Two))?;
            let top = g.stack_targets().next_back().ok_or("missing ping")?.1;
            g.cast_with_priority(Two, CastFrom::Hand(0), top, 0)?;
            if mode == "stifle-after-bounce" {
                let punk = permanent(&g, One, "Spider-Punk")?;
                g.cast_with_priority(Two, CastFrom::Hand(0), punk.target(), 0)?;
            }
        } else {
            if mode == "prevention" {
                g.cast_with_priority(Two, CastFrom::Hand(0), Target::Player(Two), 0)?;
                g.resolve_stack()?;
            }
            g.cast_main(0, Target::Player(Two))?;
            if mode == "counterspell" {
                let top = g.stack_targets().next_back().ok_or("missing Shock")?.1;
                g.cast_with_priority(Two, CastFrom::Hand(0), top, 0)?;
            }
        }
        g.resolve_stack()?;
        super::record_creature_board("spider", mode, &g);
    }
    Ok(())
}
