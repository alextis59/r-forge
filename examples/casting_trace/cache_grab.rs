use super::*;
use forge_native::game::{
    Phase,
    board_ability::{Play, Targets},
    card_identity::PlayerZone,
    depths::PermanentRef,
};

fn state(mode: &str, step: &str, g: &Game) {
    let names = |cards: &[Card]| {
        let mut names: Vec<_> = cards.iter().map(|c| c.name).collect();
        names.sort_unstable();
        names.join(",")
    };
    let p = g.player(One);
    let food = p
        .battlefield
        .iter()
        .filter(|b| b.card.is_token && b.card.has_type("Food"))
        .count();
    println!(
        "TRACE cache-grab-{mode}-{step}|{}|{}|{food}|{}|{}|{}|{}",
        g.stack_size(),
        p.life,
        p.library.len(),
        names(&p.hand),
        names(&p.graveyard),
        names(&p.exile)
    );
}

pub(super) fn run(db: &Catalog) -> Result<(), String> {
    let card = |name| parse_card(db.get(name).ok_or("missing Cache Grab trace card")?);
    for mode in [
        "creature",
        "controlled",
        "returned",
        "exiled",
        "empty",
        "no-hit",
        "counter",
        "speaker-paid",
        "speaker-declined",
        "speaker-empty-hand",
        "speaker-no-creature",
        "speaker-stifled",
    ] {
        let (mut p, mut q) = (Player::default(), Player::default());
        for _ in 0..4 {
            p.put_in_play(card("Forest")?);
        }
        for _ in 0..2 {
            q.put_in_play(card("Island")?);
        }
        let speaker = mode.starts_with("speaker-");
        if speaker {
            let hand = match mode {
                "speaker-empty-hand" => 0,
                "speaker-declined" => 1,
                _ => 8,
            };
            p.hand = vec![card("Plains")?; hand];
            if mode != "speaker-no-creature" {
                p.library.push(card("Grizzly Bears")?);
            }
            p.library.push(card("Island")?);
        } else {
            if mode == "controlled" {
                p.put_in_play(card("Universal Automaton")?);
            }
            if mode == "exiled" {
                q.put_in_play(card("Leyline of the Void")?);
            }
            if mode != "empty" {
                p.library.push(card("Forest")?);
                p.library.push(card(match mode {
                    "returned" | "exiled" => "Universal Automaton",
                    "no-hit" => "Lightning Bolt",
                    _ => "Grizzly Bears",
                })?);
                p.library.extend(vec![card("Lightning Bolt")?; 3]);
            }
            p.graveyard.push(card("Llanowar Elves")?);
        }
        let index = p.hand.len();
        p.hand.push(card(if speaker {
            "Formidable Speaker"
        } else {
            "Cache Grab"
        })?);
        let mut g = Game::new([p, q]);
        g.phase = Phase::Main1;
        g.cast_from(CastFrom::Hand(index), Target::None)?;
        state(mode, "cast", &g);
        if speaker {
            g.resolve_top()?;
            state(mode, "trigger", &g);
        }
        if matches!(mode, "counter" | "speaker-stifled") {
            let target = if speaker {
                Target::Ability(
                    g.abilities_on_stack()
                        .last()
                        .ok_or("missing Speaker trigger")?
                        .id,
                )
            } else {
                Target::Spell(g.top_spell_id().ok_or("missing Cache Grab")?)
            };
            g.add_card_to_zone(
                Two,
                PlayerZone::Hand,
                card(if speaker { "Stifle" } else { "Counterspell" })?,
            );
            g.cast_with_priority(Two, CastFrom::Hand(0), target, 0)?;
        }
        g.resolve_stack()?;
        state(mode, "done", &g);
        if mode == "returned" {
            let token = g
                .player(One)
                .battlefield
                .iter()
                .find(|b| b.card.is_token)
                .ok_or("missing Food token")?;
            g.activate_board_ability(Play {
                source: PermanentRef {
                    controller: One,
                    id: token.id,
                },
                ability: 0,
                targets: Targets::All,
            })?;
            state(mode, "sacrificed", &g);
            g.resolve_stack()?;
            state(mode, "life", &g);
        }
    }
    let mut p = Player::default();
    p.put_in_play(card("Forest")?);
    p.put_in_play(card("Formidable Speaker")?);
    let mut q = Player::default();
    q.put_in_play(card("Island")?);
    q.battlefield[0].tapped = true;
    let source = PermanentRef {
        controller: One,
        id: p.battlefield[1].id,
    };
    let target = PermanentRef {
        controller: Two,
        id: q.battlefield[0].id,
    };
    let play = |r| Play {
        source,
        ability: 0,
        targets: Targets::One(r),
    };
    let mut sick_player = p.clone();
    sick_player.battlefield[1].summoning_sick = true;
    let mut sick_game = Game::before_first_upkeep([sick_player, q.clone()], One);
    sick_game.phase = Phase::Main1;
    let sick = sick_game.activate_board_ability(play(target)).is_ok();
    let mut g = Game::before_first_upkeep([p, q], One);
    g.phase = Phase::Main1;
    let self_legal = g.clone().activate_board_ability(play(source)).is_ok();
    g.activate_board_ability(play(target))?;
    println!("TRACE cache-grab-untap-legal|{sick}|{self_legal}|true");
    let tapped = |g: &Game| {
        (
            g.player(One).battlefield[1].tapped,
            g.player(Two).battlefield[0].tapped,
        )
    };
    let (s, t) = tapped(&g);
    println!("TRACE cache-grab-untap-cost|{s}|{t}");
    g.resolve_stack()?;
    let (s, t) = tapped(&g);
    println!("TRACE cache-grab-untap-result|{s}|{t}");
    Ok(())
}
