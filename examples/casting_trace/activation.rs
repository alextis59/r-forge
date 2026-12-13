use super::{CastFrom, Catalog, Game, One, Player, Two, parse_card};
use forge_native::game::{
    Phase, Target,
    board_ability::{Play, Targets},
    card_identity::PlayerZone,
    depths::PermanentRef,
};
pub(super) fn board(p: &Player) -> String {
    let mut list: Vec<_> = p
        .battlefield
        .iter()
        .map(|b| {
            let mut state = format!("{}/{}", b.card.name, b.tapped);
            if let Some((power, toughness)) = b.power_toughness() {
                state.push_str(&format!(
                    "/{power}/{toughness}/{}/{}/{}",
                    b.marked_damage(),
                    b.plus_one_counters,
                    b.minus_one_counters
                ));
            }
            if b.power_toughness().is_some() {
                state.push_str(&format!("/{}", b.keywords().flying));
            }
            if b.power_toughness().is_some() {
                state.push_str(&format!(
                    "/{}/{}",
                    b.has_vigilance(),
                    b.keywords().double_strike
                ));
            }
            if b.is_planeswalker() {
                state.push_str(&format!("/{}", b.loyalty_counters));
            }
            state
        })
        .collect();
    list.sort();
    list.join(",")
}
fn trace(mode: &str, step: &str, g: &Game) {
    println!(
        "TRACE activation-{mode}-{step}|{}|{}|{}|{}",
        g.player(One).life,
        board(g.player(One)),
        board(g.player(Two)),
        g.stack_size()
    );
}
fn ajani(catalog: &Catalog) -> Result<(), String> {
    use forge_native::game::loyalty;
    let card = |n| parse_card(catalog.get(n).ok_or_else(|| format!("missing {n}"))?);
    for mode in [
        "optional", "counter", "flight", "cats", "life", "team", "avatar",
    ] {
        let (mut p, mut q) = (Player::default(), Player::default());
        let name = if matches!(mode, "life" | "team" | "avatar") {
            "Ajani Goldmane"
        } else {
            "Ajani, Caller of the Pride"
        };
        p.put_in_play(card(name)?);
        p.battlefield[0].loyalty_counters = 9;
        if mode != "optional" {
            p.put_in_play(card("Grizzly Bears")?);
        }
        if mode == "team" {
            p.put_in_play(card("Runeclaw Bear")?);
            q.put_in_play(card("Runeclaw Bear")?);
        }
        let mut g = Game::new([p, q]);
        g.phase = Phase::Main2;
        g.set_life_total(One, 7);
        let source = g.player(One).battlefield[0].id;
        let targets = if matches!(mode, "counter" | "flight") {
            loyalty::Targets::Permanent(PermanentRef {
                controller: One,
                id: g.player(One).battlefield[1].id,
            })
        } else {
            loyalty::Targets::None
        };
        let ability = match mode {
            "flight" | "team" => 1,
            "cats" | "avatar" => 2,
            _ => 0,
        };
        g.activate_loyalty(
            One,
            loyalty::Play {
                source,
                targets,
                ability,
                x: 0,
            },
        )?;
        let label = format!("ajani-{mode}");
        trace(&label, "activated", &g);
        g.resolve_stack()?;
        trace(&label, "resolved", &g);
        if mode == "avatar" {
            g.set_life_total(One, 3);
            g.check_state_effects();
            trace(&label, "life-change", &g);
        }
    }
    Ok(())
}
fn mentor(catalog: &Catalog) -> Result<(), String> {
    use forge_native::game::{Destination, loyalty};
    let card = |n| parse_card(catalog.get(n).ok_or_else(|| format!("missing {n}"))?);
    for mode in [
        "divide", "partial", "three", "draw", "choose", "miss", "life",
    ] {
        let mut p = Player::default();
        for n in [
            "Ajani, Mentor of Heroes",
            "Ornithopter",
            "Runeclaw Bear",
            "Grizzly Bears",
        ] {
            p.put_in_play(card(n)?);
        }
        p.battlefield[0].loyalty_counters = 8;
        let dig = matches!(mode, "draw" | "choose" | "miss");
        if dig {
            for n in [
                "Swamp",
                "Forest",
                "Forest",
                if mode == "miss" {
                    "Forest"
                } else {
                    "Serra Angel"
                },
                if mode == "choose" {
                    "Ornithopter"
                } else {
                    "Forest"
                },
            ] {
                p.library.push(card(n)?);
            }
        }
        let mut g = Game::new([p, Player::default()]);
        g.phase = Phase::Main2;
        let body = |i: usize| PermanentRef {
            controller: One,
            id: g.player(One).battlefield[i].id,
        };
        let a = body(1);
        let (ability, targets) = if dig {
            (1, loyalty::Targets::None)
        } else if mode == "life" {
            (2, loyalty::Targets::None)
        } else {
            (
                0,
                loyalty::Targets::Divided([
                    Some((a, if mode == "three" { 1 } else { 2 })),
                    Some((body(2), 1)),
                    (mode == "three").then_some((body(3), 1)),
                ]),
            )
        };
        g.activate_loyalty(
            One,
            loyalty::Play {
                source: body(0).id,
                targets,
                ability,
                x: 0,
            },
        )?;
        let label = format!("mentor-{mode}");
        trace(&label, "activated", &g);
        if mode == "partial" {
            g.move_from_battlefield(One, a.id, Destination::Hand)?;
        }
        g.resolve_stack()?;
        trace(&label, "resolved", &g);
        if dig {
            println!(
                "TRACE mentor-{mode}-cards|{}|{}",
                g.player(One)
                    .hand
                    .iter()
                    .map(|c| c.name)
                    .collect::<Vec<_>>()
                    .join(","),
                g.player(One)
                    .library
                    .iter()
                    .rev()
                    .map(|c| c.name)
                    .collect::<Vec<_>>()
                    .join(",")
            );
        }
    }
    Ok(())
}
fn draw_and_lose_life(catalog: &Catalog) -> Result<(), String> {
    let card = |n| parse_card(catalog.get(n).ok_or_else(|| format!("missing {n}"))?);
    for target in [One, Two] {
        let (mut p, mut q) = (Player::default(), Player::default());
        for _ in 0..2 {
            p.put_in_play(card("Swamp")?);
        }
        p.hand.push(card("Sign in Blood")?);
        p.library = vec![card("Island")?; 4];
        q.library = p.library.clone();
        let mut g = Game::new([p, q]);
        g.phase = Phase::Main1;
        g.set_life_total(Two, 2);
        g.cast_with_priority(One, CastFrom::Hand(0), Target::Player(target), 0)?;
        g.resolve_stack()?;
        println!(
            "TRACE sign-in-blood-{}|{}|{}|{}|{}|{}|{}",
            if target == One { "self" } else { "opponent" },
            g.player(One).life,
            g.player(Two).life,
            g.player(One).hand.len(),
            g.player(Two).hand.len(),
            g.player(One).library.len(),
            g.player(Two).library.len()
        );
    }
    Ok(())
}
pub(super) fn run(catalog: &Catalog) -> Result<(), String> {
    ajani(catalog)?;
    mentor(catalog)?;
    draw_and_lose_life(catalog)?;
    let card = |n| parse_card(catalog.get(n).ok_or_else(|| format!("missing {n}"))?);
    for mode in [
        "oran",
        "idle",
        "doubled",
        "prohibited",
        "entry",
        "stifle",
        "damage",
        "pump",
        "curse",
        "myr",
        "assassin",
        "vanished",
        "elder",
        "decoy",
        "thunder-tap",
        "thunder-flight",
        "late-flight",
        "blood-host",
        "blood-host-gone",
    ] {
        let name = match mode {
            "damage" => "Ashen Firebeast",
            "pump" => "Akroan Phalanx",
            "curse" => "Carnifex Demon",
            "myr" => "Myr Galvanizer",
            "assassin" | "vanished" => "Royal Assassin",
            "elder" => "Argothian Elder",
            "decoy" => "Master Decoy",
            "thunder-tap" | "thunder-flight" | "late-flight" => "Thundercloud Elemental",
            "blood-host" | "blood-host-gone" => "Blood Host",
            _ => "Oran-Rief, the Vastwood",
        };
        let (mut p, mut q) = (Player::default(), Player::default());
        p.put_in_play(card(name)?);
        if mode != "idle" {
            p.put_in_play(card("Grizzly Bears")?);
        }
        q.put_in_play(card("Grizzly Bears")?);
        q.battlefield[0].tapped = matches!(mode, "assassin" | "vanished");
        q.put_in_play(card("Wind Drake")?);
        if mode == "doubled" {
            p.put_in_play(card("Doubling Season")?);
        }
        if mode == "prohibited" {
            q.put_in_play(card("Solemnity")?);
        }
        if mode == "myr" {
            p.put_in_play(card("Myr Galvanizer")?);
            p.battlefield.last_mut().unwrap().tapped = true;
        }
        let land = match mode {
            "damage" | "pump" => "Mountain",
            "curse" | "blood-host" | "blood-host-gone" => "Swamp",
            "thunder-tap" | "thunder-flight" | "late-flight" => "Island",
            "decoy" => "Plains",
            _ => "Forest",
        };
        let land_start = p.battlefield.len();
        for _ in 0..if mode == "late-flight" {
            5
        } else if name == "Thundercloud Elemental" {
            4
        } else {
            3
        } {
            p.put_in_play(card(land)?);
            p.battlefield.last_mut().unwrap().tapped = mode == "elder";
        }
        q.put_in_play(card("Island")?);
        let mut g = Game::new([p, q]);
        g.phase = Phase::Main2;
        g.check_state_effects();
        let body = |seat, i: usize| PermanentRef {
            controller: seat,
            id: g.player(seat).battlefield[i].id,
        };
        let source = body(One, 0);
        let victim = body(Two, 0);
        let targets = match mode {
            "assassin" | "vanished" | "decoy" => Targets::One(victim),
            "elder" => Targets::Two(body(One, land_start), body(One, land_start + 1)),
            _ => Targets::All,
        };
        if let Some(value) = forge_native::state_evaluator::creature(&g.player(One).battlefield[0])
        {
            println!("TRACE activation-{mode}-creature-value|{value}");
        }
        let ability = usize::from(matches!(mode, "thunder-flight" | "late-flight"));
        let problem = if name == "Blood Host" {
            g.sacrifice_counter_problem(One, source.id)
        } else {
            g.board_activation_problem(One, source, ability)
        };
        println!(
            "TRACE activation-{mode}-guard|{}",
            problem.unwrap_or("null")
        );
        if name == "Blood Host" {
            let fodder = g.player(One).battlefield[1].id;
            g.activate_sacrifice_counters(One, source.id, fodder)?;
        } else {
            g.activate_board_ability(Play {
                source,
                ability,
                targets,
            })?;
        }
        trace(mode, "activated", &g);
        if mode == "entry" {
            g.add_card_to_zone(Two, PlayerZone::Battlefield, card("Runeclaw Bear")?);
        }
        if matches!(mode, "stifle" | "vanished" | "blood-host-gone") {
            let (response, target) = if mode == "stifle" {
                (
                    "Stifle",
                    g.stack_targets().next().ok_or("missing ability")?.1,
                )
            } else if mode == "blood-host-gone" {
                ("Unsummon", source.target())
            } else {
                (
                    "Unsummon",
                    Target::Creature {
                        controller: Two,
                        id: victim.id,
                    },
                )
            };
            g.add_card_to_zone(Two, PlayerZone::Hand, card(response)?);
            g.cast_with_priority(Two, CastFrom::Hand(0), target, 0)?;
            g.resolve_top()?;
        }
        g.resolve_stack()?;
        trace(mode, "resolved", &g);
        if name == "Blood Host" {
            println!("TRACE activation-{mode}-life|{}", g.player(One).life);
        }
        if mode == "late-flight" {
            g.add_card_to_zone(One, PlayerZone::Hand, card("Flight")?);
            g.cast_with_priority(One, CastFrom::Hand(0), victim.target(), 0)?;
            g.resolve_stack()?;
            trace(mode, "granted", &g);
        }
    }
    Ok(())
}
