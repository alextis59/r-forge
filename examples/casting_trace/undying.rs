use super::*;
use forge_native::game::{Destination, Phase, Seat};

fn state(label: &str, step: &str, g: &Game) {
    let board = |seat: Seat| {
        let mut cards: Vec<_> = g
            .player(seat)
            .battlefield
            .iter()
            .filter(|b| !b.card.is_land())
            .map(|b| {
                format!(
                    "{}:{}:{}",
                    b.card.name,
                    b.plus_one_counters,
                    b.keywords().undying
                )
            })
            .collect();
        cards.sort();
        cards.join(",")
    };
    let names = |cards: &[Card]| {
        let mut names: Vec<_> = cards.iter().map(|c| c.name).collect();
        names.sort();
        names.join(",")
    };
    println!(
        "TRACE undying-{label}-{step}|{}|{}|{}|{}|{}|{}|{}",
        g.stack_size(),
        g.player(One).life,
        board(One),
        board(Two),
        names(&g.player(One).graveyard),
        names(&g.player(Two).graveyard),
        names(&g.player(Two).hand)
    );
}
pub(super) fn run(db: &Catalog) -> Result<(), String> {
    let card = |n: &str| parse_card(db.get(n).ok_or_else(|| format!("unknown card {n}"))?);
    for line in include_str!("../../fixtures/undying-damage.tsv")
        .lines()
        .filter(|l| !l.starts_with('#'))
    {
        let [watcher, creature, response]: [&str; 3] = line
            .split('\t')
            .collect::<Vec<_>>()
            .try_into()
            .map_err(|_| "invalid damage source fixture")?;
        let label = format!("{watcher}-{creature}-{response}");
        let (mut p, mut q) = (Player::default(), Player::default());
        p.put_in_play(card(watcher)?);
        q.put_in_play(card(creature)?);
        q.battlefield[0].summoning_sick = false;
        let id = q.battlefield[0].id;
        q.put_in_play(card("Island")?);
        if response != "pass" {
            q.hand.push(card(response)?);
        }
        let mut g = Game::with_starting_player([p, q], Two);
        g.phase = Phase::Main1;
        g.activate_damage(Two, id, Target::Player(One))?;
        if response == "Unsummon" {
            g.cast_with_priority(
                Two,
                CastFrom::Hand(0),
                Target::Creature {
                    controller: Two,
                    id,
                },
                0,
            )?;
            g.resolve_top()?;
        }
        g.resolve_top()?;
        state(&label, "hit", &g);
        if response == "Stifle" {
            let trigger = g
                .abilities_on_stack()
                .last()
                .ok_or("missing destroy trigger")?
                .id;
            g.cast_with_priority(Two, CastFrom::Hand(0), Target::Ability(trigger), 0)?;
        }
        g.resolve_stack()?;
        state(&label, "done", &g);
    }
    for depart_first in [false, true] {
        let (mut p, mut q) = (Player::default(), Player::default());
        for n in [
            "Mikaeus, the Unhallowed",
            "Grizzly Bears",
            "Prodigal Pyromancer",
        ] {
            p.put_in_play(card(n)?);
        }
        let lord = p.battlefield[0].id;
        for _ in 0..4 {
            p.put_in_play(card("Plains")?);
        }
        q.put_in_play(card("Young Wolf")?);
        p.hand.push(card("Wrath of God")?);
        let mut g = Game::new([p, q]);
        g.phase = Phase::Main1;
        let label = format!("wrath-{depart_first}");
        if depart_first {
            g.move_from_battlefield(One, lord, Destination::Hand)?;
        }
        state(&label, "board", &g);
        g.cast_from(CastFrom::Hand(0), Target::None)?;
        g.resolve_top()?;
        state(&label, "wrath", &g);
        g.resolve_stack()?;
        state(&label, "done", &g);
    }
    Ok(())
}
