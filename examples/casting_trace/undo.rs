use super::*;
use forge_native::game::Phase;

fn board<'a>(cat: &'a Catalog, extra: usize) -> Result<Game<'a>, String> {
    let card = |name| parse_card(cat.get(name).ok_or("missing checkpoint fixture card")?);
    let mut p = Player::default();
    p.put_in_play(card("Mountain")?);
    p.hand.push(card("Shock")?);
    p.library = vec![card("Forest")?; 1 + extra];
    let mut game = Game::new([p, Player::default()]);
    game.phase = Phase::Main1;
    Ok(game)
}
fn names(cards: &[Card]) -> String {
    let mut names: Vec<_> = cards.iter().map(|c| c.name).collect();
    names.sort_unstable();
    names.join(",")
}
fn state(stage: &str, g: &Game) {
    let p = g.player(One);
    println!(
        "TRACE undo-{stage}|{}|{}|{}|{}|{}|{}|{}",
        p.life,
        g.player(Two).life,
        g.stack_size(),
        names(&p.hand),
        names(&p.graveyard),
        names(&p.library),
        p.battlefield.iter().filter(|b| b.tapped).count()
    );
}
pub fn run(cat: &Catalog) -> Result<(), String> {
    let mut g = board(cat, 0)?;
    let mut h = g.checkpoint_history();
    let hand = h.capture(&g).ok_or("initial capture")?;
    state("hand", &g);
    g.cast_main(0, Two)?;
    let stack = h.capture(&g).ok_or("stack capture")?;
    state("paid", &g);
    g.resolve_stack()?;
    let resolved = h.capture(&g).ok_or("resolution capture")?;
    state("resolved", &g);
    if !h.restore(&mut g, &stack) {
        return Err("pending spell restore failed".into());
    }
    state("recover-stack", &g);
    g.resolve_stack()?;
    state("replay", &g);
    if !h.restore(&mut g, &hand) {
        return Err("hand restore failed".into());
    }
    state("recover-hand", &g);
    g.cast_main(0, One)?;
    g.resolve_stack()?;
    h.capture(&g).ok_or("branch capture")?;
    state("branch", &g);
    if h.restore(&mut g, &resolved) {
        return Err("restored abandoned checkpoint".into());
    }
    state("refused", &g);
    priority(cat)?;
    Ok(())
}
pub fn benchmark(cat: &Catalog) -> Result<(), String> {
    let mut g = board(cat, 60)?;
    let mut h = g.checkpoint_history();
    let root = h.capture(&g).ok_or("capture")?;
    for round in -1..7 {
        let start = std::time::Instant::now();
        for _ in 0..100 {
            g.set_life_total(One, 19);
            h.capture(&g).ok_or("capture")?;
            if !h.restore(&mut g, &root) || g.player(One).life != 20 {
                return Err("failed to restore life".into());
            }
        }
        if round >= 0 {
            println!("BENCH {}", start.elapsed().as_nanos());
        }
    }
    Ok(())
}

fn prompt(stage: &str, g: &Game) {
    println!(
        "TRACE priority-{stage}|{}|{}|{}|{}|{}|{}",
        g.player(One).life,
        g.player(Two).life,
        g.priority_undo_depth(),
        g.can_undo_priority(One),
        g.can_undo_priority(Two),
        g.undo_barrier_reason().unwrap_or("null")
    );
}
fn priority(cat: &Catalog) -> Result<(), String> {
    use forge_native::game::UndoMode;
    let mut g = board(cat, 0)?;
    g.checkpoint_priority(One);
    prompt("first", &g);
    g.set_life_total(One, 17);
    g.checkpoint_priority(One);
    prompt("second", &g);
    g.priority_undo_request(One)
        .ok_or("missing request handle")?
        .request();
    if !g.consume_priority_undo(One) || g.consume_priority_undo(One) {
        return Err("request".into());
    }
    prompt("undo", &g);
    g.checkpoint_priority(One);
    prompt("restored-prompt", &g);
    g.set_life_total(One, 19);
    g.checkpoint_priority(One);
    prompt("branch", &g);
    g.draw_cards(One, 1);
    prompt("draw", &g);
    g.checkpoint_priority(One);
    prompt("after-draw", &g);
    g.checkpoint_priority(Two);
    prompt("other-player", &g);
    g.set_undo_mode(UndoMode::SingleStep);
    g.checkpoint_priority(Two);
    g.set_life_total(Two, 16);
    g.checkpoint_priority(Two);
    g.set_life_total(Two, 15);
    g.checkpoint_priority(Two);
    prompt("single-step", &g);
    assert!(g.undo_priority(Two));
    prompt("single-undo", &g);
    g.set_undo_mode(UndoMode::Off);
    g.checkpoint_priority(Two);
    prompt("off", &g);
    g.set_undo_mode(UndoMode::Free);
    g.checkpoint_priority(One);
    g.set_life_total(One, 18);
    g.checkpoint_priority(One);
    g.set_life_total(One, 17);
    g.checkpoint_priority(One);
    prompt("free", &g);
    assert!(g.undo_priority(One) && g.undo_priority(One));
    prompt("twice", &g);
    g.checkpoint_priority(One);
    // Two cards require one random draw in the native Fisher-Yates shuffle.
    let forest = parse_card(cat.get("Forest").ok_or("Forest")?)?;
    for _ in 0..2 {
        g.add_card_to_zone(
            One,
            forge_native::game::card_identity::PlayerZone::Library,
            forest.clone(),
        );
    }
    g.shuffle_library(One);
    g.checkpoint_priority(One);
    prompt("random", &g);
    g.checkpoint_priority(One);
    let rollback = g.mark_for_rollback();
    g.set_life_total(One, 3);
    assert!(g.rollback_to(rollback));
    prompt("rollback", &g);
    for _ in 0..105 {
        g.checkpoint_priority(One);
    }
    prompt("cap", &g);
    Ok(())
}
