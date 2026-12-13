use super::*;
use forge_native::{
    game::{Phase, card_identity::PlayerZone, player_effect::PlayerEffect},
    mana::Color::{Black, Blue, Red, White},
};

fn trace(mode: &str, step: &str, g: &Game) {
    let effects = |seat| {
        g.player(seat)
            .command_zone
            .iter()
            .filter(|c| {
                matches!(c.player_effect, Some(PlayerEffect::BonusLandMana(_)))
                    && c.effect_source.is_some_and(|(name, id)| {
                        matches!(name, "High Tide" | "Bubbling Muck")
                            && c.game_name() == format!("{name} ({id})'s Effect")
                    })
            })
            .count()
    };
    let pool = |seat| {
        let p = g.player(seat);
        let count = |mask| p.mana_pool.iter().filter(|&&m| m & mask != 0).count();
        format!(
            "{}/{}/{}/{}/{}",
            count(1),
            count(2),
            count(4),
            count(8),
            count(64)
        )
    };
    println!(
        "TRACE tide-{mode}-{step}|{}|{}/{}|{}|{}",
        g.stack_size(),
        effects(One),
        effects(Two),
        pool(One),
        pool(Two)
    );
}
pub(super) fn bench_board(db: &Catalog) -> Result<Game<'_>, String> {
    let card = |n: &str| parse_card(db.get(n).ok_or("missing High Tide benchmark card")?);
    let (mut p, mut q) = (Player::default(), Player::default());
    for _ in 0..8 {
        p.put_in_play(card("Island")?);
    }
    for name in ["High Tide", "Stroke of Genius", "Palinchron"] {
        p.hand.push(card(name)?);
    }
    q.library = vec![card("Plains")?; 20];
    let mut g = Game::new([p, q]);
    g.phase = Phase::Main1;
    Ok(g)
}
fn cycle_state(step: &str, g: &Game) {
    let p = g.player(One);
    let q = g.player(Two);
    println!(
        "TRACE tide-cycle-{step}|{}|{}|{}|{}|{}|{}",
        g.stack_size(),
        p.mana_pool.len(),
        p.battlefield
            .iter()
            .filter(|b| b.card.is_land() && b.tapped)
            .count(),
        p.battlefield
            .iter()
            .filter(|b| b.card.has_type("Creature"))
            .count(),
        q.library.len(),
        q.hand.len()
    );
}
pub(super) fn cycle(board: &Game, report: bool) -> Result<u128, String> {
    use forge_native::game::{
        board_ability::{Play, Targets},
        depths::PermanentRef,
    };
    let mut g = board.clone();
    let start = std::time::Instant::now();
    g.cast_main(0, Target::None)?;
    g.resolve_stack()?;
    for round in 0..3 {
        let lands: Vec<_> = g
            .player(One)
            .battlefield
            .iter()
            .filter(|b| b.card.is_land() && !b.tapped)
            .map(|b| b.id)
            .collect();
        for land in lands {
            g.activate_mana(One, land, Blue, None)?;
        }
        if report {
            cycle_state(&format!("float-{round}"), &g);
        }
        if round == 2 {
            break;
        }
        if round == 1 {
            let body = g
                .player(One)
                .battlefield
                .iter()
                .find(|b| b.card.name == "Palinchron")
                .ok_or("missing Palinchron")?;
            g.activate_board_ability(Play {
                source: PermanentRef {
                    controller: One,
                    id: body.id,
                },
                ability: 0,
                targets: Targets::All,
            })?;
            g.resolve_stack()?;
            if report {
                cycle_state("returned", &g);
            }
        }
        let source = g
            .player(One)
            .hand
            .iter()
            .position(|c| c.name == "Palinchron")
            .ok_or("missing Palinchron spell")?;
        g.cast_main(source, Target::None)?;
        g.resolve_stack()?;
        if report {
            cycle_state(&format!("untap-{round}"), &g);
        }
    }
    g.cast_from_x(CastFrom::Hand(0), Target::Player(Two), 20)?;
    g.resolve_stack()?;
    let elapsed = start.elapsed().as_nanos();
    if report {
        cycle_state("drawn", &g);
    }
    if g.stack_size() != 0
        || g.player(One).mana_pool.len() != 1
        || g.player(Two).hand.len() != 20
        || !g.player(Two).library.is_empty()
    {
        return Err("incomplete High Tide cycle".into());
    }
    Ok(elapsed)
}
fn dual_source(db: &Catalog) -> Result<(), String> {
    use forge_native::{
        duel::PriorityPlay,
        game::{mana_loops::Play, runaway::Activation},
    };
    let card = |n: &str| parse_card(db.get(n).ok_or("missing High Tide picker card")?);
    let (mut p, mut q) = (Player::default(), Player::default());
    p.put_in_play(card("Island")?);
    p.hand.push(card("High Tide")?);
    q.library.push(card("Plains")?);
    let mut g = Game::new([p, q]);
    g.phase = Phase::Main1;
    g.cast_main(0, Target::None)?;
    g.resolve_stack()?;
    g.add_card_to_zone(One, PlayerZone::Battlefield, card("Tundra")?);
    for spell in ["Stroke of Genius", "Palinchron"] {
        g.add_card_to_zone(One, PlayerZone::Hand, card(spell)?);
    }
    for i in 0..3 {
        let choice = g.high_tide_play(One);
        let (symbol, description) = match choice {
            Some(PriorityPlay::ManaLoop(Play::TapIsland { color: White, .. })) => ("W", "Add {W}."),
            Some(PriorityPlay::ManaLoop(Play::TapIsland { color: Blue, .. })) => ("U", "Add {U}."),
            None => ("none", ""),
            _ => return Err(format!("unexpected Tundra play {choice:?}")),
        };
        println!("TRACE tide-dual-ability-{i}|{symbol}");
        if choice.is_some() {
            for _ in 0..300 {
                g.note_ai_activation(
                    One,
                    Activation {
                        card: "Tundra",
                        description,
                    },
                );
            }
        }
    }
    Ok(())
}
fn first_play(db: &Catalog, mode: &str, phase: Phase, library: usize) -> Result<(), String> {
    use forge_native::duel::{AiPolicy, PriorityPlay, choose_priority_play};
    let card = |n: &str| parse_card(db.get(n).ok_or("missing High Tide picker card")?);
    let (mut p, mut q) = (Player::default(), Player::default());
    for name in ["Plains", "Island", "Swamp", "Mountain", "Forest"] {
        for _ in 0..5 {
            p.put_in_play(card(name)?);
        }
    }
    for name in ["High Tide", "Palinchron", "Stroke of Genius"] {
        p.hand.push(card(name)?);
    }
    p.library = vec![card("Plains")?; 20];
    q.library = vec![card("Plains")?; library];
    let mut g = Game::new([p, q]);
    g.phase = phase;
    let policy = AiPolicy {
        spell_search: Some(Default::default()),
        ..Default::default()
    };
    let Some(PriorityPlay::Cast(CastFrom::Hand(index), target)) =
        choose_priority_play(&mut g, One, policy)
    else {
        return Err(format!("expected a spell for {mode}"));
    };
    println!(
        "TRACE tide-picker-{mode}|{}|{}",
        g.player(One).hand[index].name,
        target == Target::Player(Two)
    );
    Ok(())
}
fn drum(db: &Catalog) -> Result<(), String> {
    let card = |n: &str| parse_card(db.get(n).ok_or("missing Drum trace card")?);
    for mode in [
        "empty",
        "opponent",
        "tapped",
        "sick",
        "choose",
        "two-short",
        "two-paid",
    ] {
        let mut p = Player::default();
        let mut q = Player::default();
        let two = mode.starts_with("two-");
        for _ in 0..if two { 2 } else { 1 } {
            p.put_in_play(card("Springleaf Drum")?);
        }
        if matches!(mode, "choose" | "two-paid") {
            p.put_in_play(card("Serra Angel")?);
        }
        if mode != "empty" {
            let owner = if mode == "opponent" { &mut q } else { &mut p };
            owner.put_in_play(card("Grizzly Bears")?);
            let small = owner.battlefield.last_mut().unwrap();
            small.summoning_sick = true;
            small.tapped = mode == "tapped";
        }
        p.hand
            .push(card(if two { "Grizzly Bears" } else { "Shock" })?);
        let mut g = Game::new([p, q]);
        g.phase = Phase::Main1;
        if mode == "two-short" {
            let board = &g.player(One).battlefield;
            g.activate_mana_tapping_creature(
                One,
                board[0].id,
                forge_native::mana::Color::Green,
                board[2].id,
            )?;
        }
        let played = g
            .cast_main(
                0,
                if two {
                    Target::None
                } else {
                    Target::Player(Two)
                },
            )
            .is_ok();
        let tapped = |name| {
            g.player(One)
                .battlefield
                .iter()
                .filter(|b| b.card.name == name && b.tapped)
                .count()
        };
        println!(
            "TRACE drum-{mode}|{played}|{}|{}|{}|{}",
            g.stack_size(),
            tapped("Springleaf Drum"),
            tapped("Grizzly Bears"),
            tapped("Serra Angel")
        );
    }
    let mut g = super::airbend::fixture::drum_game(db)?;
    g.phase = Phase::Main2;
    let heuristic = forge_native::duel::choose_priority_play(&mut g, Two, Default::default());
    println!(
        "TRACE drum-heuristic|{}",
        matches!(
            heuristic,
            Some(forge_native::duel::PriorityPlay::Cast(
                CastFrom::Hand(0),
                Target::None
            ))
        )
    );
    for step in ["hand", "play"] {
        if step == "play" {
            g.cast_from(CastFrom::Hand(0), Target::None)?;
            g.resolve_stack()?;
        }
        let score = forge_native::duel::position_scores(&g, Two);
        let adjustment = forge_native::monte_carlo::strategic_adjustment(&g, Two, 100);
        println!(
            "TRACE drum-score-{step}|{}|{}",
            score.strategic - adjustment,
            score.available - adjustment
        );
    }
    Ok(())
}
pub(super) fn run(db: &Catalog) -> Result<(), String> {
    drum(db)?;
    first_play(db, "before-combat-empty", Phase::Main1, 0)?;
    first_play(db, "after-combat-empty", Phase::Main2, 0)?;
    first_play(db, "before-combat-with-cards", Phase::Main1, 20)?;
    dual_source(db)?;
    cycle(&bench_board(db)?, true)?;
    let card = |n: &str| parse_card(db.get(n).ok_or("missing High Tide trace card")?);
    for mode in ["resolve", "copy", "counter", "two-casters", "mixed"] {
        let (mut p, mut q) = (Player::default(), Player::default());
        let mixed = mode == "mixed";
        p.put_in_play(card(if mixed { "Swamp" } else { "Island" })?);
        q.put_in_play(card("Island")?);
        q.put_in_play(card("Island")?);
        p.hand
            .push(card(if mixed { "Bubbling Muck" } else { "High Tide" })?);
        let mut g = Game::new([p, q]);
        g.phase = Phase::Main1;
        g.cast_main(0, Target::None)?;
        trace(mode, "cast", &g);
        if mode == "copy" || mode == "counter" {
            let response = if mode == "copy" {
                "Twincast"
            } else {
                "Counterspell"
            };
            g.add_card_to_zone(Two, PlayerZone::Hand, card(response)?);
            g.cast_with_priority(
                Two,
                CastFrom::Hand(0),
                Target::Spell(g.top_spell_id().unwrap()),
                0,
            )?;
            trace(mode, "response", &g);
            g.resolve_top()?;
            trace(mode, "response-resolved", &g);
        }
        g.resolve_stack()?;
        trace(mode, "resolved", &g);
        if mode == "two-casters" || mixed {
            g.add_card_to_zone(Two, PlayerZone::Hand, card("High Tide")?);
            g.cast_with_priority(Two, CastFrom::Hand(0), Target::None, 0)?;
            trace(mode, "second-cast", &g);
            g.resolve_stack()?;
            trace(mode, "second-resolved", &g);
        }
        for (seat, name, color, step) in [
            (One, "Tundra", White, "dual-white"),
            (Two, "Snow-Covered Island", Blue, "opposing-snow"),
            (Two, "Mountain", Red, "mountain"),
        ] {
            g.add_card_to_zone(seat, PlayerZone::Battlefield, card(name)?);
            let host = g.player(seat).battlefield.last().unwrap().id;
            g.activate_mana(seat, host, color, None)?;
            trace(mode, step, &g);
        }
        if mixed {
            g.add_card_to_zone(Two, PlayerZone::Battlefield, card("Underground Sea")?);
            let host = g.player(Two).battlefield.last().unwrap().id;
            g.activate_mana(Two, host, Black, None)?;
            trace(mode, "both-types", &g);
        }
        g.phase = Phase::End;
        g.advance()?;
        trace(mode, "cleanup", &g);
        g.add_card_to_zone(One, PlayerZone::Battlefield, card("Island")?);
        let host = g.player(One).battlefield.last().unwrap().id;
        g.activate_mana(One, host, Blue, None)?;
        trace(mode, "expired", &g);
    }
    Ok(())
}
