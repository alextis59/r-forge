use super::*;
use forge_native::game::{
    Destination, Permanent, Phase,
    card_identity::PlayerZone,
    depths::PermanentRef,
    loyalty::{Play, Targets},
};

fn state(mode: &str, step: &str, g: &Game, name: &str) {
    let mut locations = Vec::new();
    for seat in [One, Two] {
        let p = g.player(seat);
        locations.push(p.hand.iter().filter(|c| c.name == name).count());
        locations.push(p.battlefield.iter().filter(|b| b.card.name == name).count());
        for zone in [&p.exile, &p.graveyard, &p.library] {
            locations.push(zone.iter().filter(|c| c.name == name).count());
        }
    }
    let counts = locations
        .iter()
        .map(usize::to_string)
        .collect::<Vec<_>>()
        .join(",");
    println!(
        "TRACE karn-{mode}-{step}|{counts}|{}/{}|{}|{}",
        g.player(One).life,
        g.player(Two).life,
        g.phase == Phase::Restarted,
        g.active == One
    );
}

pub(super) fn run(db: &Catalog) -> Result<(), String> {
    let card = |name| parse_card(db.get(name).ok_or("missing Karn trace card")?);
    for mode in [
        "permanent",
        "hand-land",
        "hand-aura",
        "hand-spell",
        "unlinked",
        "new-karn",
        "stifle",
        "opponent-start",
    ] {
        let (mut p, mut q) = (Player::default(), Player::default());
        let mut karn = card("Karn Liberated")?;
        karn.permanent = Permanent::Planeswalker {
            starting_loyalty: 18,
        };
        p.put_in_play(karn);
        for _ in 0..2 {
            q.put_in_play(card("Island")?);
        }
        p.library = vec![card("Plains")?; 10];
        q.library = p.library.clone();
        let name = match mode {
            "hand-land" => "Mountain",
            "hand-aura" => "Lifelink",
            "hand-spell" => "Shock",
            _ => "Grizzly Bears",
        };
        if mode == "unlinked" {
            q.exile.push(card(name)?);
        } else if mode.starts_with("hand-") {
            q.hand.push(card(name)?);
        } else {
            q.put_in_play(card(name)?);
        }
        let mut game = Game::new([p, q]);
        game.phase = Phase::Main1;
        game.set_life_total(One, 7);
        game.set_life_total(Two, 12);
        let source = |g: &Game| {
            g.player(One)
                .battlefield
                .iter()
                .find(|b| b.card.name == "Karn Liberated")
                .unwrap()
                .id
        };
        if mode != "unlinked" {
            let (ability, targets) = if mode.starts_with("hand-") {
                (0, Targets::Player(Two))
            } else {
                (
                    1,
                    Targets::Permanent(PermanentRef {
                        controller: Two,
                        id: game.player(Two).battlefield[2].id,
                    }),
                )
            };
            game.activate_loyalty(
                One,
                Play {
                    source: source(&game),
                    ability,
                    targets,
                    x: 0,
                },
            )?;
            game.resolve_top()?;
        }
        if mode == "opponent-start" {
            game.active = Two;
        }
        state(mode, "exile", &game, name);
        game.active = One;
        game.turn += 1;
        if mode == "new-karn" {
            game.move_from_battlefield(One, source(&game), Destination::Hand)?;
            game.put_from_hand_onto_battlefield(One, 0)?;
        }
        game.activate_loyalty(
            One,
            Play {
                source: source(&game),
                ability: 2,
                targets: Targets::None,
                x: 0,
            },
        )?;
        if mode == "opponent-start" {
            game.active = Two;
        }
        if mode == "stifle" {
            let target = Target::Ability(game.abilities_on_stack().next().unwrap().id);
            game.add_card_to_zone(Two, PlayerZone::Hand, card("Stifle")?);
            game.cast_with_priority(Two, CastFrom::Hand(0), target, 0)?;
        }
        game.resolve_stack()?;
        state(mode, "done", &game, name);
    }
    Ok(())
}

pub(super) fn bench_board<'a>(db: &'a Catalog) -> Result<Game<'a>, String> {
    let card = |name| parse_card(db.get(name).ok_or("missing restart benchmark card")?);
    let (mut p, mut q) = (Player::default(), Player::default());
    p.library = vec![card("Plains")?; 10];
    q.library = p.library.clone();
    p.put_in_play(card("Karn Liberated")?);
    p.battlefield[0].loyalty_counters = 17;
    q.put_in_play(card("Grizzly Bears")?);
    let mut game = Game::new([p, q]);
    game.phase = Phase::Main1;
    game.set_life_total(One, 7);
    game.set_life_total(Two, 12);
    let source = game.player(One).battlefield[0].id;
    let target = Targets::Permanent(PermanentRef {
        controller: Two,
        id: game.player(Two).battlefield[0].id,
    });
    game.activate_loyalty(
        One,
        Play {
            source,
            ability: 1,
            x: 0,
            targets: target,
        },
    )?;
    game.resolve_top()?;
    game.turn += 1;
    game.activate_loyalty(
        One,
        Play {
            source,
            ability: 2,
            x: 0,
            targets: Targets::None,
        },
    )?;
    Ok(game)
}

pub(super) fn benchmark(board: &Game) -> Result<u128, String> {
    let mut game = board.clone();
    let start = std::time::Instant::now();
    game.resolve_top()?;
    let elapsed = start.elapsed().as_nanos();
    let (p, q) = (game.player(One), game.player(Two));
    if game.phase != Phase::Restarted
        || p.life != 20
        || q.life != 20
        || p.library.len() != 11
        || q.library.len() != 10
        || !q.exile.is_empty()
        || p.battlefield.len() != 1
        || p.battlefield[0].card.name != "Grizzly Bears"
        || p.battlefield[0].card.owner != Some(Two)
    {
        return Err("incorrect restart".into());
    }
    Ok(elapsed)
}
