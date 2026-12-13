use super::{CastFrom, Catalog, Game, One, Player, Two, parse_card};
use forge_native::game::Phase;
use forge_native::game::{board_ability, depths::PermanentRef, rule_counters::Kind};

fn state(mode: &str, step: &str, game: &Game) {
    let a = &game.player(One).battlefield[0];
    let b = &game.player(Two).battlefield[0];
    println!(
        "TRACE exit-combat-{mode}-{step}|{}|{}|{}|{}|{}|{}|{}|{}",
        a.is_attacking(),
        b.is_blocking(),
        a.tapped,
        a.stun_counters,
        a.marked_damage(),
        b.marked_damage(),
        game.player(Two).life,
        game.stack_size()
    );
}

pub(super) fn run(catalog: &Catalog) -> Result<(), String> {
    let card = |n: &str| parse_card(catalog.get(n).ok_or_else(|| format!("missing {n}"))?);
    for mode in [
        "lab-attacker",
        "lab-blocker",
        "trample",
        "recon",
        "stun",
        "stifled",
        "twice",
        "after-damage",
        "self",
        "savior",
        "decline",
        "counter-trigger",
        "two-sources",
        "two-blockers",
        "unblocked",
        "auto",
        "savior-vigilance",
    ] {
        let lab = mode.starts_with("lab-") || mode == "trample";
        let trigger = matches!(
            mode,
            "self"
                | "savior"
                | "decline"
                | "counter-trigger"
                | "two-sources"
                | "two-blockers"
                | "unblocked"
                | "auto"
                | "savior-vigilance"
        );
        let mut p = Player::default();
        let mut q = Player::default();
        p.put_in_play(card(match mode {
            "trample" => "Stampeding Rhino",
            "savior-vigilance" => "Serra Angel",
            "self" | "decline" | "counter-trigger" | "two-sources" | "two-blockers"
            | "unblocked" | "auto" => "Gustcloak Sentinel",
            _ => "Hill Giant",
        })?);
        q.put_in_play(card(if mode == "savior-vigilance" {
            "Sporecap Spider"
        } else {
            "Giant Spider"
        })?);
        if mode == "two-blockers" {
            q.put_in_play(card("Wall of Wood")?);
        }
        if matches!(mode, "savior" | "savior-vigilance" | "two-sources") {
            p.put_in_play(card("Gustcloak Savior")?);
        }
        if lab {
            q.put_in_play(card("Labyrinth of Skophos")?);
        } else if !trigger {
            p.put_in_play(card("Reconnaissance")?);
        }
        for _ in 0..5 {
            q.put_in_play(card("Island")?);
        }
        if matches!(mode, "stifled" | "counter-trigger") {
            q.hand.push(card("Stifle")?);
        }
        let mut g = Game::new([p, q]);
        g.phase = Phase::Combat;
        let a = PermanentRef {
            controller: One,
            id: g.player(One).battlefield[0].id,
        };
        let b = PermanentRef {
            controller: Two,
            id: g.player(Two).battlefield[0].id,
        };
        g.declare_attackers(&[0], |_| false)?;
        g.resolve_stack()?;
        if mode == "stun" {
            g.put_rule_counters(a, Kind::Stun, 1)?;
        }
        let mut declaration = g.block_declaration();
        if mode != "unblocked" {
            declaration.add_blocker(a.id, b.id)?;
        }
        if mode == "two-blockers" {
            declaration.add_blocker(a.id, g.player(Two).battlefield[1].id)?;
        }
        g.confirm_block_declaration(&declaration)?;
        state(mode, "blocked", &g);
        if mode == "after-damage" {
            g.advance_combat_damage()?;
        }
        if !trigger {
            let seat = if lab { Two } else { One };
            let source = PermanentRef {
                controller: seat,
                id: g.player(seat).battlefield[1].id,
            };
            let target = if matches!(mode, "lab-blocker" | "trample") {
                b
            } else {
                a
            };
            for _ in 0..if mode == "twice" { 2 } else { 1 } {
                g.activate_board_ability(board_ability::Play {
                    source,
                    ability: 0,
                    targets: board_ability::Targets::One(target),
                })?;
            }
        }
        if matches!(mode, "counter-trigger" | "stifled") {
            let target = g
                .stack_targets()
                .next_back()
                .ok_or("missing Stifle target")?
                .1;
            g.cast_with_priority(Two, CastFrom::Hand(0), target, 0)?;
        }
        state(mode, "pending", &g);
        if trigger && !matches!(mode, "auto" | "savior-vigilance" | "counter-trigger") {
            while g.stack_size() > 0 {
                g.resolve_blocked_withdrawal(mode != "decline")?;
            }
        } else {
            g.resolve_stack()?;
        }
        state(mode, "resolved", &g);
        if mode != "after-damage" {
            g.advance_combat_damage()?;
        }
        state(mode, "damage", &g);
        g.advance_combat_damage()?;
        g.advance()?;
        state(mode, "main", &g);
    }
    targeted(catalog)?;
    defending_draw(catalog)
}

fn targeted(catalog: &Catalog) -> Result<(), String> {
    let card = |n: &str| parse_card(catalog.get(n).ok_or_else(|| format!("missing {n}"))?);
    for mode in [
        "cavalier-tap",
        "cavalier-decline",
        "spirit-attacker",
        "spirit-blocker",
        "spirit-main",
        "spirit-stifled",
        "spirit-fizzle",
        "spirit-unopposed",
    ] {
        let cavalier = mode.starts_with("cavalier");
        let mut p = Player::default();
        p.put_in_play(card(if cavalier {
            "Gustcloak Cavalier"
        } else {
            "Hill Giant"
        })?);
        p.put_in_play(card("Reconnaissance")?);
        let mut q = Player::default();
        q.put_in_play(card("Sporecap Spider")?);
        for n in ["Plains", "Plains", "Plains", "Plains", "Island", "Island"] {
            q.put_in_play(card(n)?);
        }
        if !cavalier {
            q.hand.push(card("Hollowhenge Spirit")?);
        }
        if mode == "spirit-stifled" {
            q.hand.push(card("Stifle")?);
        }
        let mut g = Game::new([p, q]);
        let a = PermanentRef {
            controller: One,
            id: g.player(One).battlefield[0].id,
        };
        let b = PermanentRef {
            controller: Two,
            id: g.player(Two).battlefield[0].id,
        };
        if mode == "spirit-main" {
            g.phase = Phase::Main1;
        } else {
            g.phase = Phase::Combat;
            g.declare_attackers(&[0], |_| false)?;
            if cavalier {
                g.choose_triggered_combat_target(b)?;
                state(mode, "pending", &g);
                g.resolve_optional_attack_tap(mode == "cavalier-tap")?;
                println!(
                    "TRACE exit-combat-{mode}-tap|{}|{}",
                    g.player(Two).battlefield[0].tapped,
                    g.stack_size()
                );
            }
            let mut blocks = g.block_declaration();
            if !g.player(Two).battlefield[0].tapped && mode != "spirit-unopposed" {
                blocks.add_blocker(a.id, b.id)?;
            }
            g.confirm_block_declaration(&blocks)?;
            state(mode, "blocked", &g);
        }
        if !cavalier {
            g.cast_with_priority(
                Two,
                CastFrom::Hand(0),
                forge_native::game::Target::Player(Two),
                0,
            )?;
            g.resolve_top()?;
            if mode != "spirit-main" {
                g.choose_triggered_combat_target(if mode == "spirit-blocker" { b } else { a })?;
            }
            state(mode, "pending", &g);
            if mode == "spirit-stifled" {
                let target = g
                    .stack_targets()
                    .next_back()
                    .ok_or("missing spirit trigger")?
                    .1;
                g.cast_with_priority(Two, CastFrom::Hand(0), target, 0)?;
            }
            if mode == "spirit-fizzle" {
                let source = PermanentRef {
                    controller: One,
                    id: g.player(One).battlefield[1].id,
                };
                g.activate_board_ability(board_ability::Play {
                    source,
                    ability: 0,
                    targets: board_ability::Targets::One(a),
                })?;
            }
        }
        if mode == "cavalier-decline" {
            // Resolve flanking before choosing whether to withdraw the Cavalier.
            g.resolve_top()?;
            g.resolve_blocked_withdrawal(true)?;
        }
        g.resolve_stack()?;
        state(mode, "resolved", &g);
        if mode != "spirit-main" {
            g.advance_combat_damage()?;
            state(mode, "damage", &g);
        }
    }
    Ok(())
}

fn defending_draw(catalog: &Catalog) -> Result<(), String> {
    let card = |n: &str| parse_card(catalog.get(n).ok_or_else(|| format!("missing {n}"))?);
    for mode in [
        "pay",
        "decline",
        "auto",
        "empty",
        "limit",
        "stun",
        "stifle",
        "return",
        "return-auto",
    ] {
        let mut p = Player::default();
        p.put_in_play(card("Shakedown Heavy")?);
        if mode != "empty" {
            for _ in 0..3 {
                p.library.push(card("Plains")?);
            }
        }
        if mode == "limit" {
            p.put_in_play(card("Spirit of the Labyrinth")?);
        }
        let mut q = Player::default();
        q.put_in_play(card("Island")?);
        if mode == "stifle" {
            q.hand.push(card("Stifle")?);
        } else if mode.starts_with("return") {
            q.hand.push(card("Unsummon")?);
        }
        let mut g = Game::new([p, q]);
        g.phase = Phase::Combat;
        if mode == "limit" {
            g.draw_cards(One, 1);
        }
        let a = PermanentRef {
            controller: One,
            id: g.player(One).battlefield[0].id,
        };
        g.declare_attackers(&[0], |_| false)?;
        if mode == "stun" {
            g.put_rule_counters(a, Kind::Stun, 1)?;
        }
        if mode == "stifle" || mode.starts_with("return") {
            let target = if mode == "stifle" {
                g.stack_targets()
                    .next_back()
                    .ok_or("missing draw trigger")?
                    .1
            } else {
                a.target()
            };
            g.cast_with_priority(Two, CastFrom::Hand(0), target, 0)?;
            g.resolve_top()?;
        }
        if mode == "auto" || mode == "return-auto" {
            g.resolve_stack()?;
        } else if g.stack_size() > 0 {
            if mode == "limit" && g.resolve_attack_draw_payment(true).is_ok() {
                return Err("paid a prohibited draw".into());
            }
            g.resolve_attack_draw_payment(mode != "decline" && mode != "limit")?;
        }
        let p = g.player(One);
        let b = p.battlefield.iter().find(|b| b.id == a.id);
        println!(
            "TRACE exit-draw-{mode}|{}|{}|{}|{}|{}|{}",
            b.is_some_and(|b| b.is_attacking()),
            b.is_some_and(|b| b.tapped),
            b.map_or(0, |b| b.stun_counters),
            p.hand.len(),
            p.library.len(),
            g.outcome != forge_native::game::Outcome::InProgress
        );
    }
    Ok(())
}
