use super::*;
use forge_native::game::Phase;

fn card<'a>(cat: &'a Catalog, name: &str) -> Result<Card<'a>, String> {
    parse_card(cat.get(name).ok_or("missing guarded trace card")?)
}
fn names(cards: &[Card]) -> String {
    let mut names: Vec<_> = cards.iter().map(|c| c.name).collect();
    names.sort_unstable();
    names.join(",")
}
fn tutor(cat: &Catalog, name: &str, library: &[&str]) -> Result<(), String> {
    let mut p = Player::default();
    for land in ["Forest", "Island", "Swamp", "Plains"] {
        p.put_in_play(card(cat, land)?);
    }
    for n in library.iter().rev() {
        p.library.push(card(cat, n)?);
    }
    p.hand.push(card(cat, name)?);
    let mut g = Game::new([p, Player::default()]);
    g.phase = Phase::Main2;
    g.cast_main(0, Target::None)?;
    g.resolve_stack()?;
    let p = g.player(One);
    println!(
        "TRACE tutor-top-{name}|{}|{}|{}|{}|{}",
        p.library.last().map_or("-", |c| c.name),
        names(&p.library),
        p.hand.len(),
        p.life,
        g.stack_size()
    );
    Ok(())
}
fn refill(cat: &Catalog, held: usize) -> Result<(), String> {
    let mut p = Player::default();
    for _ in 0..10 {
        p.put_in_play(card(cat, "Wastes")?);
    }
    p.hand = vec![card(cat, "Forest")?; held];
    p.library = vec![card(cat, "Swamp")?; 12];
    p.hand.push(card(cat, "Kozilek, the Great Distortion")?);
    let mut g = Game::new([p, Player::default()]);
    g.phase = Phase::Main2;
    g.cast_main(held, Target::None)?;
    for stage in ["cast", "resolved"] {
        if stage == "resolved" {
            g.resolve_stack()?;
        }
        let p = g.player(One);
        println!(
            "TRACE kozilek-cast-{held}-{stage}|{}|{}|{}|{}",
            p.hand.len(),
            p.library.len(),
            p.battlefield
                .iter()
                .filter(|b| b.power_toughness().is_some())
                .count(),
            g.stack_size()
        );
    }
    Ok(())
}
fn counter(cat: &Catalog) -> Result<(), String> {
    let mut p = Player::default();
    p.put_in_play(card(cat, "Kozilek, the Great Distortion")?);
    for n in ["Island", "Rampant Growth", "Grizzly Bears"] {
        p.hand.push(card(cat, n)?);
    }
    let mut q = Player::default();
    for _ in 0..2 {
        q.put_in_play(card(cat, "Forest")?);
    }
    q.hand.push(card(cat, "Grizzly Bears")?);
    let mut g = Game::with_starting_player([p, q], Two);
    g.phase = Phase::Main2;
    g.cast_main(0, Target::None)?;
    let target = Target::Spell(g.top_spell_id().ok_or("missing target")?);
    let payment = g
        .choose_mv_discard(One, target, 1, &[])
        .ok_or("missing discard")?[0];
    g.activate_discard_counter(One, 0, target, payment)?;
    for stage in ["paid", "resolved"] {
        if stage == "resolved" {
            g.resolve_stack()?;
        }
        let p = g.player(One);
        println!(
            "TRACE kozilek-counter-{stage}|{}|{}|{}|{}",
            names(&p.hand),
            names(&p.graveyard),
            names(&g.player(Two).graveyard),
            g.stack_size()
        );
    }
    Ok(())
}
fn fireball(cat: &Catalog, x: u16, count: usize, bounce: bool) -> Result<(), String> {
    let mut p = Player::default();
    for _ in 0..8 {
        p.put_in_play(card(cat, "Mountain")?);
    }
    p.hand.push(card(cat, "Fireball")?);
    let mut q = Player::default();
    q.put_in_play(card(cat, "Grizzly Bears")?);
    q.put_in_play(card(cat, "Hill Giant")?);
    let mut g = Game::new([p, q]);
    g.phase = Phase::Main2;
    let targets = [
        Target::Player(Two),
        Target::Creature {
            controller: Two,
            id: 0,
        },
        Target::Creature {
            controller: Two,
            id: 1,
        },
    ];
    g.cast_evenly_divided_x(
        One,
        forge_native::game::CastFrom::Hand(0),
        x,
        &targets[..count],
    )?;
    for stage in ["cast", "resolved"] {
        if stage == "resolved" {
            if bounce {
                g.move_from_battlefield(Two, 0, forge_native::game::Destination::Hand)?;
            }
            g.resolve_stack()?;
        }
        let q = g.player(Two);
        let damage = |id| {
            q.battlefield
                .iter()
                .find(|b| b.id == id)
                .map_or(-1, |b| i64::from(b.marked_damage()))
        };
        println!(
            "TRACE even-x-{x}-{count}-{bounce}-{stage}|{}|{}|{}|{}|{}",
            g.player(One)
                .battlefield
                .iter()
                .filter(|b| b.tapped)
                .count(),
            q.life,
            damage(0),
            damage(1),
            g.stack_size()
        );
    }
    Ok(())
}
fn ulamog(cat: &Catalog, bounce: bool) -> Result<(), String> {
    let mut p = Player::default();
    for _ in 0..10 {
        p.put_in_play(card(cat, "Wastes")?);
    }
    p.hand.push(card(cat, "Ulamog, the Ceaseless Hunger")?);
    let mut q = Player::default();
    for n in ["Grizzly Bears", "Hill Giant"] {
        q.put_in_play(card(cat, n)?);
    }
    let mut g = Game::new([p, q]);
    g.phase = Phase::Main2;
    g.cast_main(0, Target::None)?;
    for stage in ["cast", "resolved"] {
        if stage == "resolved" {
            if bounce {
                g.move_from_battlefield(Two, 0, forge_native::game::Destination::Hand)?;
            }
            g.resolve_stack()?;
        }
        let q = g.player(Two);
        let mut board: Vec<_> = q.battlefield.iter().map(|b| b.card.name).collect();
        board.sort_unstable();
        println!(
            "TRACE exile-cast-{bounce}-{stage}|{}|{}|{}|{}|{}",
            board.join(","),
            names(&q.exile),
            names(&q.hand),
            g.player(One)
                .battlefield
                .iter()
                .filter(|b| b.power_toughness().is_some())
                .count(),
            g.stack_size()
        );
    }
    Ok(())
}
fn defending_library(cat: &Catalog, size: usize, bounce: bool) -> Result<(), String> {
    let mut p = Player::default();
    p.put_in_play(card(cat, "Ulamog, the Ceaseless Hunger")?);
    p.battlefield[0].summoning_sick = false;
    let mut q = Player::default();
    for i in (0..size).rev() {
        q.library
            .push(card(cat, if i < 20 { "Mountain" } else { "Island" })?);
    }
    let mut g = Game::new([p, q]);
    g.phase = Phase::Combat;
    g.declare_attackers(&[0], |_| true)?;
    for stage in ["declared", "resolved"] {
        if stage == "resolved" {
            if bounce {
                g.move_from_battlefield(One, 0, forge_native::game::Destination::Hand)?;
            }
            g.resolve_stack()?;
        }
        let q = g.player(Two);
        println!(
            "TRACE eldrazi-attack-{size}-{bounce}-{stage}|{}|{}|{}|{}",
            names(&q.library),
            q.exile.len(),
            q.life,
            g.stack_size()
        );
    }
    Ok(())
}
pub(super) fn run(cat: &Catalog) -> Result<(), String> {
    for mode in ["five", "six", "healthy", "cannot-lose", "frozen"] {
        let mut p = Player::default();
        p.put_in_play(card(cat, "Bringer of the Black Dawn")?);
        p.library.extend(vec![card(cat, "Forest")?; 6]);
        p.library.push(card(cat, "Griselbrand")?);
        p.life = match mode {
            "healthy" | "frozen" => 20,
            "six" => 6,
            _ => 5,
        };
        if mode == "cannot-lose" {
            p.put_in_play(card(cat, "Platinum Angel")?);
        }
        if mode == "frozen" {
            p.put_in_play(card(cat, "Platinum Emperion")?);
        }
        let mut g = Game::new([p, Player::default()]);
        let cost = g.player(One).battlefield[0]
            .card
            .upkeep_life_tutor
            .ok_or("missing tutor")?;
        println!(
            "TRACE bringer-{mode}-before|{}|{}|{}",
            g.wants_to_pay_for_upkeep_tutor(One, cost),
            g.player(One).life,
            g.stack_size()
        );
        g.resolve_stack()?;
        println!(
            "TRACE bringer-{mode}-after|{}|{}|{}",
            g.player(One).life,
            g.player(One).library.last().ok_or("lost library")?.name,
            g.stack_size()
        );
    }
    defending_library(cat, 23, false)?;
    defending_library(cat, 5, true)?;
    defending_library(cat, 0, false)?;
    fireball(cat, 5, 3, false)?;
    fireball(cat, 5, 3, true)?;
    fireball(cat, 1, 2, false)?;
    fireball(cat, 0, 0, false)?;
    ulamog(cat, false)?;
    ulamog(cat, true)?;
    tutor(cat, "Vampiric Tutor", &["Squire"])?;
    tutor(cat, "Worldly Tutor", &["Forest", "Squire", "Forest"])?;
    tutor(cat, "Mystical Tutor", &["Island", "Shock", "Island"])?;
    tutor(cat, "Enlightened Tutor", &["Island", "Island"])?;
    tutor(cat, "Imperial Seal", &[])?;
    for held in [0, 6, 7, 9] {
        refill(cat, held)?;
    }
    counter(cat)
}
