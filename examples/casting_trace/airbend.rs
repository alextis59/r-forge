use forge_native::{
    catalog::Catalog,
    duel::parse_card,
    game::{
        CastFrom, Destination, Game, Phase, Player,
        Seat::{One, Two},
        Target,
        player_effect::PlayerEffect,
    },
};

#[path = "../../tests/scenarios/airbend.rs"]
pub(super) mod fixture;

fn trace(mode: &str, step: &str, g: &Game) {
    let p = g.player(Two);
    let q = g.player(One);
    let angels = q
        .battlefield
        .iter()
        .filter(|b| b.card.name == "Serra Angel")
        .count();
    let effects = q
        .command_zone
        .iter()
        .filter(|c| matches!(c.player_effect, Some(PlayerEffect::Airbent { .. })))
        .count();
    let mana = q
        .battlefield
        .iter()
        .filter(|b| b.tapped && b.card.is_land())
        .count();
    println!(
        "TRACE airbend-{mode}-{step}|{}|{angels}|{}|{effects}|{mana}|{}",
        g.stack_size(),
        q.exile.len(),
        p.experience
    );
}

pub(super) fn run(catalog: &Catalog) -> Result<(), String> {
    let card = |n: &str| parse_card(catalog.get(n).ok_or_else(|| format!("missing {n}"))?);
    for mode in ["two", "doc", "stifled", "lost", "source-left"] {
        let mut p = Player::default();
        let mut q = Player::default();
        for player in [&mut p, &mut q] {
            player.library = vec![card("Plains")?; 10];
        }
        for _ in 0..5 {
            p.put_in_play(card("Plains")?);
        }
        if mode == "doc" {
            q.put_in_play(card("Doc Aurlock, Grizzled Genius")?);
        } else {
            for _ in 0..2 {
                q.put_in_play(card("Island")?);
            }
        }
        if mode == "source-left" {
            p.put_in_play(card("Island")?);
        }
        q.put_in_play(card("Serra Angel")?);
        let angel = q.battlefield.last().unwrap().id;
        q.hand.push(card("Stifle")?);
        p.hand
            .extend([card("Aang, Airbending Master")?, card("Unsummon")?]);
        let mut g = Game::with_starting_player([q, p], Two);
        g.phase = Phase::Main1;
        g.cast_from(CastFrom::Hand(0), Target::None)?;
        g.resolve_top()?;
        trace(mode, "entered", &g);
        if mode == "stifled" {
            let ability = g
                .abilities_on_stack()
                .last()
                .ok_or("missing airbend trigger")?
                .id;
            g.cast_with_priority(One, CastFrom::Hand(0), Target::Ability(ability), 0)?;
        }
        if mode == "lost" {
            g.move_from_battlefield(One, angel, Destination::Hand)?;
        }
        if mode == "source-left" {
            let id = g
                .player(Two)
                .battlefield
                .iter()
                .find(|b| b.card.name.starts_with("Aang"))
                .ok_or("missing Master")?
                .id;
            g.cast_with_priority(
                Two,
                CastFrom::Hand(0),
                Target::Creature {
                    controller: Two,
                    id,
                },
                0,
            )?;
        }
        g.resolve_stack()?;
        trace(mode, "settled", &g);
        if !g.player(One).exile.is_empty() {
            g.active = One;
            let source = g
                .granted_exile_sources(One)
                .next()
                .ok_or("missing airbend permission")?;
            g.cast_from(source, Target::None)?;
            trace(mode, "recast", &g);
            g.resolve_stack()?;
        }
        trace(mode, "done", &g);
    }
    for mode in ["lesson", "lesson-fizzle", "reversal"] {
        let reversal = mode == "reversal";
        let owner = if reversal { Two } else { One };
        let mut p = Player::default();
        let mut q = Player::default();
        p.library = vec![card("Plains")?; 10];
        for _ in 0..3 {
            p.put_in_play(card("Plains")?);
        }
        let target = if reversal {
            p.put_in_play(card("Grizzly Bears")?);
            p.battlefield.last().unwrap().id
        } else {
            q.put_in_play(card("Bonesplitter")?);
            q.battlefield.last().unwrap().id
        };
        p.hand.push(card(if reversal {
            "Airbender's Reversal"
        } else {
            "Airbending Lesson"
        })?);
        let mut g = Game::with_starting_player([q, p], Two);
        g.phase = Phase::Main1;
        let t = Target::Creature {
            controller: owner,
            id: target,
        };
        if reversal {
            g.cast_modal(
                Two,
                CastFrom::Hand(0),
                &[forge_native::game::modal::ModeChoice {
                    index: 1,
                    targets: vec![(t, 1)],
                }],
            )?;
        } else {
            g.cast_from(CastFrom::Hand(0), t)?;
        }
        for step in ["cast", "settled"] {
            if step == "settled" {
                if mode == "lesson-fizzle" {
                    g.move_from_battlefield(owner, target, Destination::Hand)?;
                }
                g.resolve_stack()?;
            }
            let p = g.player(Two);
            let permanent_owner = g.player(owner);
            let permissions = permanent_owner
                .command_zone
                .iter()
                .filter(|c| matches!(c.player_effect, Some(PlayerEffect::Airbent { .. })))
                .count();
            println!(
                "TRACE airbend-{mode}-{step}|{}|{}|{}|{permissions}|{}",
                g.stack_size(),
                p.hand.len(),
                permanent_owner.exile.len(),
                p.library.len()
            );
        }
    }
    for rescue in [false, true] {
        let mut active = Player::default();
        let mut caster = Player::default();
        active.put_in_play(card("Grizzly Bears")?);
        active.put_in_play(card("Serra Angel")?);
        active.battlefield[0].summoning_sick = false;
        caster.hand.push(card("Airbender's Reversal")?);
        for _ in 0..3 {
            caster.put_in_play(card("Plains")?);
        }
        let mut g = Game::with_starting_player([active, caster], One);
        g.phase = Phase::Combat;
        g.declare_attackers(&[0], |_| false)?;
        let mode = |index: usize| forge_native::game::modal::ModeChoice {
            index: 0,
            targets: vec![(
                Target::Creature {
                    controller: One,
                    id: g.player(One).battlefield[index].id,
                },
                1,
            )],
        };
        let attacker = mode(0);
        let other = mode(1);
        let id = g.player(One).battlefield[0].id;
        let can_hit_other = g
            .clone()
            .cast_modal(Two, CastFrom::Hand(0), &[other])
            .is_ok();
        g.cast_modal(Two, CastFrom::Hand(0), &[attacker])?;
        println!("TRACE airbend-attacker-{rescue}-targets|true|{can_hit_other}");
        if rescue {
            g.move_from_battlefield(One, id, Destination::Hand)?;
        }
        g.resolve_stack()?;
        let p = g.player(One);
        println!(
            "TRACE airbend-attacker-{rescue}-done|{}|{}|{}",
            p.graveyard.len(),
            p.hand.len(),
            p.battlefield.len()
        );
    }
    for extra in ["Bonesplitter", "Llanowar Elves", "Cancel"] {
        let mut p = Player::default();
        for _ in 0..3 {
            p.put_in_play(card("Plains")?);
        }
        for name in ["Semblance Anvil", "Serra Angel", "Shock", extra, "Island"] {
            p.hand.push(card(name)?);
        }
        let mut g = Game::with_starting_player([Player::default(), p], Two);
        g.phase = Phase::Main1;
        g.cast_from(CastFrom::Hand(0), Target::None)?;
        g.resolve_stack()?;
        let p = g.player(Two);
        println!(
            "TRACE airbend-imprint-{extra}|{}|{}",
            p.exile.first().map_or("none", |c| c.name),
            p.hand.len(),
        );
    }
    for (mode, doc, monument) in [
        ("loop", true, false),
        ("no-doc", false, false),
        ("monument", true, true),
    ] {
        let mut g = fixture::airbend_game(catalog, doc, monument)?;
        fixture::first_main_to_end(&mut g)?;
        let p = g.player(Two);
        let tokens = p.battlefield.iter().filter(|b| b.card.is_token).count();
        let appa = p
            .battlefield
            .iter()
            .filter(|b| b.card.name.starts_with("Appa"))
            .count();
        let aang = p
            .battlefield
            .iter()
            .filter(|b| b.card.name.starts_with("Aang"))
            .count();
        println!(
            "TRACE airbend-turn-{mode}|{tokens}|{appa}|{aang}|{}|{}",
            g.player(One).life,
            p.hand.len()
        );
    }
    Ok(())
}
