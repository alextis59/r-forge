use super::*;
use forge_native::game::{Phase, card_identity::PlayerZone};

fn trace(mode: &str, step: &str, game: &Game) {
    let p = game.player(One);
    let names = |cards: &[Card]| {
        let mut v = cards.iter().map(|c| c.name).collect::<Vec<_>>();
        v.sort_unstable();
        v.join(",")
    };
    let mut tokens = p
        .battlefield
        .iter()
        .filter(|b| b.card.is_token)
        .map(|b| {
            format!(
                "{}/{}/{}/{}",
                b.card.name,
                b.tapped,
                b.has_vigilance(),
                b.lifelink_instances() > 0
            )
        })
        .collect::<Vec<_>>();
    tokens.sort_unstable();
    println!(
        "TRACE zone-{mode}-{step}|{}|{}|{}|{}|{}|{}|{}",
        game.player(Two).life,
        game.stack_size(),
        p.battlefield.len(),
        names(&p.hand),
        names(&p.graveyard),
        names(&p.exile),
        tokens.join(",")
    );
}
fn phase_sacrifices(cat: &Catalog) -> Result<(), String> {
    use forge_native::{
        ai_timeout::Sessions,
        duel::{AiPolicy, play_ai_phase},
        game::Outcome,
    };
    let card = |n: &str| parse_card(cat.get(n).ok_or_else(|| format!("missing {n}"))?);
    for spells in 0..=2 {
        for life in 1..=5 {
            let mut opponent = Player::default();
            opponent.life = life;
            let mut g = Game::before_first_upkeep([Player::default(), opponent], One);
            g.phase = Phase::Main1;
            g.add_card_to_zone(One, PlayerZone::Hand, card("Fandaniel, Telophoroi Ascian")?);
            g.put_from_hand_onto_battlefield(One, 0)?;
            let victim = g.add_card_to_zone(Two, PlayerZone::Hand, card("Adelbert Steiner")?);
            g.put_from_hand_onto_battlefield(Two, 0)?;
            for name in ["The Crystal's Chosen", "Opt"].into_iter().take(spells) {
                g.add_card_to_zone(One, PlayerZone::Graveyard, card(name)?);
            }
            for seat in [One, Two] {
                for _ in 0..10 {
                    g.add_card_to_zone(seat, PlayerZone::Library, card("Plains")?);
                }
            }
            let sessions = Sessions::default();
            while g.active == One && g.outcome == Outcome::InProgress {
                play_ai_phase(&mut g, &sessions, &[AiPolicy::default(); 2], 42)?;
            }
            println!(
                "TRACE phase-sacrifice-{spells}-{life}|{}|{}|{}",
                g.player(Two).life,
                g.player(Two)
                    .graveyard
                    .iter()
                    .any(|c| c.game_id == Some(victim)),
                g.outcome != Outcome::InProgress
            );
        }
    }
    Ok(())
}
pub(super) fn run(cat: &Catalog) -> Result<(), String> {
    phase_sacrifices(cat)?;
    run_control(cat)?;
    stolen_casts(cat)?;
    land_deaths(cat)?;
    let card = |n: &str| parse_card(cat.get(n).ok_or_else(|| format!("missing {n}"))?);
    for mode in [
        "plain",
        "naban",
        "pan",
        "both",
        "hush",
        "hush-pan",
        "hush-wizard",
        "hush-book",
        "hush-enters",
        "doorkeeper",
        "norn",
        "enemy-norn",
        "stifle",
        "wrath",
        "legend",
        "hush-wrath",
    ] {
        let mut p = Player::default();
        let mut q = Player::default();
        let spell = if mode == "legend" || mode.ends_with("wrath") {
            for name in [
                "Teysa Karlov",
                "Xathrid Necromancer",
                "Plains",
                "Plains",
                "Plains",
                "Swamp",
            ] {
                p.put_in_play(card(name)?);
            }
            if mode == "hush-wrath" {
                q.put_in_play(card("Hushbringer")?);
            }
            if mode == "legend" {
                "Teysa Karlov"
            } else {
                "Wrath of God"
            }
        } else {
            p.put_in_play(card("Ingenious Artillerist")?);
            if matches!(
                mode,
                "naban" | "both" | "hush" | "hush-wizard" | "hush-book" | "hush-enters"
            ) {
                p.put_in_play(card("Naban, Dean of Iteration")?);
            }
            if matches!(mode, "pan" | "both" | "hush-pan" | "stifle") {
                p.put_in_play(card("Panharmonicon")?);
            }
            if matches!(mode, "hush" | "hush-pan" | "hush-wizard" | "hush-book") {
                q.put_in_play(card("Hushbringer")?);
            }
            if mode == "doorkeeper" {
                q.put_in_play(card("Doorkeeper Thrull")?);
            }
            if matches!(mode, "norn" | "enemy-norn") {
                (if mode == "norn" { &mut p } else { &mut q })
                    .put_in_play(card("Elesh Norn, Mother of Machines")?);
            }
            if mode != "hush-wizard" {
                p.library.push(card("Spellbook")?);
            }
            if mode != "hush-book" {
                p.library.push(card("Memnarch")?);
            }
            if mode == "hush-enters" {
                p.library.push(card("Hushbringer")?);
            }
            p.library.push(card("Lightning Bolt")?);
            p.library.reverse();
            for name in [
                "Island", "Island", "Island", "Forest", "Forest", "Mountain", "Mountain",
            ] {
                p.put_in_play(card(name)?);
            }
            q.put_in_play(card("Island")?);
            "Genesis Ultimatum"
        };
        p.hand.push(card(spell)?);
        let mut g = Game::new([p, q]);
        g.phase = Phase::Main2;
        g.cast_main(0, Target::None)?;
        trace(mode, "cast", &g);
        g.resolve_top()?;
        trace(mode, "resolves", &g);
        if mode == "stifle" {
            let target = g
                .stack_targets()
                .next_back()
                .ok_or("missing triggered ability")?
                .1;
            g.add_card_to_zone(Two, PlayerZone::Hand, card("Stifle")?);
            g.cast_with_priority(Two, CastFrom::Hand(0), target, 0)?;
            g.resolve_top()?;
            trace(mode, "countered", &g);
        }
        if g.stack_size() > 0 {
            g.resolve_top()?;
        }
        trace(mode, "first", &g);
        while g.stack_size() > 0 {
            g.resolve_top()?;
        }
        trace(mode, "done", &g);
    }
    Ok(())
}

fn control_state(mode: &str, step: &str, g: &Game) {
    let bear = [One, Two].into_iter().find_map(|s| {
        g.player(s)
            .battlefield
            .iter()
            .find(|b| b.card.name == "Grizzly Bears")
            .map(|b| (s, b))
    });
    let state = bear.map_or_else(
        || "-".into(),
        |(s, b)| {
            format!(
                "{}/{}/{}/{}/{}",
                if s == One { "A" } else { "B" },
                b.card.owner.unwrap_or(s) == Two,
                b.card.has_type("Artifact"),
                b.power_toughness().unwrap().0,
                b.marked_damage()
            )
        },
    );
    let names = |cards: &[Card]| {
        let mut v = cards.iter().map(|c| c.name).collect::<Vec<_>>();
        v.sort_unstable();
        v.join(",")
    };
    let tapped = g
        .player(One)
        .battlefield
        .iter()
        .filter(|b| b.card.is_land() && b.tapped)
        .count();
    println!(
        "TRACE control-{mode}-{step}|{state}|{tapped}|{}|{}|{}|{}",
        names(&g.player(One).hand),
        names(&g.player(Two).hand),
        names(&g.player(Two).graveyard),
        g.stack_size()
    );
}
fn run_control(cat: &Catalog) -> Result<(), String> {
    use forge_native::game::{
        artifact_control::{Action, Play},
        depths::PermanentRef,
    };
    let card = |n: &str| parse_card(cat.get(n).ok_or_else(|| format!("missing {n}"))?);
    let source = PermanentRef {
        controller: One,
        id: 0,
    };
    let bear = PermanentRef {
        controller: Two,
        id: 0,
    };
    let target = Target::Creature {
        controller: Two,
        id: 0,
    };
    for mode in [
        "take",
        "target-bounced",
        "source-bounced",
        "stifle",
        "in-response",
        "equipment",
        "returned",
    ] {
        let mut p = Player::default();
        let mut q = Player::default();
        p.put_in_play(card("Memnarch")?);
        for _ in 0..7 {
            p.put_in_play(card("Island")?);
        }
        q.put_in_play(card("Grizzly Bears")?);
        q.put_in_play(card("Island")?);
        q.put_in_play(card("Mountain")?);
        if mode == "equipment" {
            q.put_in_play(card("Bonesplitter")?);
            q.battlefield.last_mut().unwrap().attached_to = Some(0);
        }
        let mut g = Game::new([p, q]);
        g.phase = Phase::Main2;
        g.activate_artifact_control(Play {
            source,
            target: bear,
            action: Action::MakeArtifact,
        })?;
        g.resolve_top()?;
        control_state(mode, "typed", &g);
        if mode == "in-response" {
            g.add_card_to_zone(Two, PlayerZone::Hand, card("Shock")?);
            g.cast_with_priority(Two, CastFrom::Hand(0), target, 0)?;
        }
        g.activate_artifact_control(Play {
            source,
            target: bear,
            action: Action::GainControl,
        })?;
        if matches!(mode, "target-bounced" | "source-bounced" | "stifle") {
            let (spell, chosen) = match mode {
                "stifle" => ("Stifle", g.stack_targets().next_back().unwrap().1),
                "source-bounced" => (
                    "Unsummon",
                    Target::Creature {
                        controller: One,
                        id: 0,
                    },
                ),
                _ => ("Unsummon", target),
            };
            g.add_card_to_zone(Two, PlayerZone::Hand, card(spell)?);
            g.cast_with_priority(Two, CastFrom::Hand(0), chosen, 0)?;
            g.resolve_top()?;
        }
        if g.stack_size() > 0 {
            g.resolve_top()?;
        }
        control_state(mode, "control", &g);
        if mode == "returned" {
            let stolen = g
                .player(One)
                .battlefield
                .iter()
                .find(|b| b.card.name == "Grizzly Bears")
                .unwrap()
                .id;
            g.add_card_to_zone(Two, PlayerZone::Hand, card("Unsummon")?);
            g.cast_with_priority(
                Two,
                CastFrom::Hand(0),
                Target::Creature {
                    controller: One,
                    id: stolen,
                },
                0,
            )?;
        }
        while g.stack_size() > 0 {
            g.resolve_top()?;
        }
        control_state(mode, "done", &g);
    }
    Ok(())
}

fn stolen_casts(cat: &Catalog) -> Result<(), String> {
    use forge_native::game::{
        BlitzOrigin, SpellMana,
        artifact_control::{Action, Play},
        depths::PermanentRef,
    };
    let card = |n: &str| parse_card(cat.get(n).ok_or_else(|| format!("missing {n}"))?);
    for mode in ["dash", "blitz"] {
        let dashed = mode == "dash";
        let name = if dashed {
            "Mardu Scout"
        } else {
            "Tenacious Underdog"
        };
        let mut p = Player::default();
        let mut q = Player::default();
        p.put_in_play(card("Memnarch")?);
        for _ in 0..7 {
            p.put_in_play(card("Island")?);
        }
        for _ in 0..7 {
            q.put_in_play(card(if dashed { "Mountain" } else { "Swamp" })?);
        }
        q.hand.push(card(name)?);
        p.library.push(card("Wastes")?);
        q.library.push(card("Plains")?);
        let mut g = Game::with_starting_player([p, q], Two);
        g.phase = Phase::Main2;
        g.cast_hand_with_mana(
            Two,
            0,
            Target::None,
            0,
            if dashed {
                SpellMana::Dash
            } else {
                SpellMana::Blitz(BlitzOrigin::Printed)
            },
        )?;
        g.resolve_top()?;
        let source = PermanentRef {
            controller: One,
            id: 0,
        };
        let target = PermanentRef {
            controller: Two,
            id: g.player(Two).battlefield.last().unwrap().id,
        };
        for action in [Action::MakeArtifact, Action::GainControl] {
            g.activate_artifact_control(Play {
                source,
                target,
                action,
            })?;
            g.resolve_top()?;
        }
        let trace = |g: &Game, step: &str| {
            let cards = |cs: &[Card]| {
                let mut v = cs.iter().map(|c| c.name).collect::<Vec<_>>();
                v.sort_unstable();
                v.join(",")
            };
            println!(
                "TRACE stolen-{mode}-{step}|{}|{}|{}|{}|{}|{}",
                g.player(One)
                    .battlefield
                    .iter()
                    .any(|b| b.card.name == name),
                g.stack_size(),
                cards(&g.player(One).hand),
                cards(&g.player(Two).hand),
                cards(&g.player(One).graveyard),
                cards(&g.player(Two).graveyard)
            )
        };
        g.advance()?;
        trace(&g, "end");
        g.resolve_top()?;
        trace(&g, "resolved");
        if !dashed {
            let id = g
                .player(One)
                .battlefield
                .iter()
                .find(|b| b.card.name == name)
                .ok_or("missing stolen creature")?
                .id;
            g.add_card_to_zone(Two, PlayerZone::Hand, card("Murder")?);
            g.cast_with_priority(
                Two,
                CastFrom::Hand(0),
                Target::Creature {
                    controller: One,
                    id,
                },
                0,
            )?;
            g.resolve_top()?;
            trace(&g, "dies");
            g.resolve_top()?;
            trace(&g, "draw");
        }
    }
    Ok(())
}

fn land_deaths(cat: &Catalog) -> Result<(), String> {
    use forge_native::game::depths::PermanentRef;
    let card = |n: &str| parse_card(cat.get(n).ok_or_else(|| format!("missing {n}"))?);
    for mode in [
        "armageddon",
        "protect-teysa",
        "protect-gitrog",
        "wrath-both",
        "hush-mixed",
        "hush-arbor",
        "stifle-land",
        "mill-lands",
        "discard-lands",
    ] {
        let mut p = Player::default();
        let mut q = Player::default();
        for n in ["Teysa Karlov", "The Gitrog Monster", "Dryad Arbor"] {
            p.put_in_play(card(n)?);
        }
        if mode.starts_with("protect-") {
            let id = p.battlefield[usize::from(mode == "protect-gitrog")].id;
            p.put_in_play(card("Indestructibility")?);
            p.battlefield.last_mut().unwrap().enchanted = Some(PermanentRef {
                controller: One,
                id,
            });
        }
        if mode.starts_with("hush-") {
            q.put_in_play(card("Hushbringer")?);
        }
        for n in ["Plains", "Plains", "Plains", "Plains", "Swamp", "Island"] {
            p.put_in_play(card(n)?);
        }
        q.put_in_play(card("Island")?);
        p.library = vec![card("Plains")?; 8];
        let (spell, target) = match mode {
            "protect-teysa" | "protect-gitrog" | "wrath-both" => ("Wrath of God", Target::None),
            "hush-arbor" | "stifle-land" => (
                "Doom Blade",
                Target::Creature {
                    controller: One,
                    id: p.battlefield[2].id,
                },
            ),
            "mill-lands" => ("Tome Scour", Target::Player(One)),
            "discard-lands" => ("Mind Rot", Target::Player(One)),
            _ => ("Armageddon", Target::None),
        };
        p.hand.push(card(spell)?);
        if mode == "discard-lands" {
            p.hand.extend([card("Forest")?, card("Mountain")?]);
        }
        let mut g = Game::with_starting_player([p, q], Two);
        g.active = One;
        g.phase = Phase::Main2;
        g.check_state_effects();
        g.cast_main(0, target)?;
        trace(mode, "cast", &g);
        g.resolve_top()?;
        trace(mode, "resolves", &g);
        if mode == "stifle-land" {
            let target = g
                .stack_targets()
                .next_back()
                .ok_or("missing Gitrog draw")?
                .1;
            g.add_card_to_zone(Two, PlayerZone::Hand, card("Stifle")?);
            g.cast_with_priority(Two, CastFrom::Hand(0), target, 0)?;
        }
        if g.stack_size() > 0 {
            g.resolve_top()?;
        }
        trace(mode, "first", &g);
        while g.stack_size() > 0 {
            g.resolve_top()?;
        }
        trace(mode, "done", &g);
    }
    Ok(())
}
