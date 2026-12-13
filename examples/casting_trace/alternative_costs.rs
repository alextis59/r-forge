use super::*;
use forge_native::game::{CastFrom, Phase, Player, SpellMana};

fn state(mode: &str, step: &str, game: &Game) {
    fn sorted(names: impl Iterator<Item = String>) -> String {
        let mut names: Vec<_> = names.collect();
        names.sort();
        names.join(",")
    }
    let board = |p: &Player| {
        sorted(
            p.battlefield
                .iter()
                .map(|b| format!("{}{}", b.card.name, if b.tapped { "*" } else { "" })),
        )
    };
    let zone = |cs: &[Card]| sorted(cs.iter().map(|c| c.name.to_owned()));
    let (p, q) = (game.player(Two), game.player(One));
    println!(
        "TRACE alt-{mode}-{step}|{}|{},{}|{}|{}|{}|{}|{}|{}|{}",
        game.stack_size(),
        p.life,
        q.life,
        zone(&p.hand),
        board(p),
        zone(&p.exile),
        zone(&p.graveyard),
        board(q),
        zone(&q.graveyard),
        zone(&q.exile)
    );
}

pub(super) fn run(db: &Catalog) -> Result<(), String> {
    let card = |n: &str| parse_card(db.get(n).ok_or("missing alternative cost card")?);
    for board in 0..5 {
        let (mut p, mut q) = (Player::default(), Player::default());
        let names = [
            "Force of Negation",
            "Snuff Out",
            "Fierce Guardianship",
            "Submerge",
        ];
        for name in names {
            p.hand.push(card(name)?);
        }
        let mut commander = card("Isamaru, Hound of Konda")?;
        commander.commander = Some(forge_native::game::CommanderId {
            owner: if board == 3 { One } else { Two },
            index: 0,
        });
        match board {
            1 => p.command_zone.push(commander),
            2 => {
                p.put_in_play(card("Underground Sea")?);
                q.put_in_play(card("Forest")?);
                p.put_in_play(commander);
            }
            3 => {
                p.put_in_play(card("Island")?);
                q.put_in_play(card("Mountain")?);
                q.put_in_play(commander);
            }
            4 => p.put_in_play(card("Swamp")?),
            _ => {}
        }
        let mut g = Game::with_starting_player([q, p], if board % 2 == 0 { Two } else { One });
        g.phase = Phase::Main1;
        for (i, name) in names.into_iter().enumerate() {
            let offered = g
                .spell_mana_options(Two, Two, CastFrom::Hand(i))
                .contains(&SpellMana::Alternative(0));
            println!("TRACE alt-condition-{board}-{name}|{offered}");
        }
    }
    for mode in ["lethal", "harmless", "short-mana"] {
        use forge_native::duel::{AiPolicy, PriorityPlay, choose_priority_play};
        let (mut p, mut q) = (Player::default(), Player::default());
        p.life = if mode == "harmless" { 20 } else { 3 };
        for _ in 0..if mode == "short-mana" { 4 } else { 5 } {
            p.put_in_play(card("Island")?);
        }
        p.hand.push(card("Force of Will")?);
        q.put_in_play(card("Mountain")?);
        q.hand.push(card("Lightning Bolt")?);
        p.library = vec![card("Island")?; 10];
        q.library = vec![card("Mountain")?; 10];
        let mut g = Game::new([q, p]);
        g.phase = Phase::Main1;
        g.cast_from(CastFrom::Hand(0), Target::Player(Two))?;
        let policy = AiPolicy {
            spell_search: Some(Default::default()),
            strength: forge_native::monte_carlo::Strength {
                maximum: true,
                ..Default::default()
            },
            ..Default::default()
        };
        let mana = match choose_priority_play(&mut g, Two, policy) {
            Some(PriorityPlay::Cast(source, _)) => source
                .card(g.player(Two))
                .ok_or("missing counterspell")?
                .printed_mana_value() as i32,
            Some(PriorityPlay::CastAlternative { .. }) => 0,
            None => -1,
            _ => return Err(format!("unexpected response in {mode}")),
        };
        println!("TRACE alt-only-printed-{mode}|{mana}");
    }
    for mode in [
        "pitch-before",
        "pitch-after",
        "pitch-spells",
        "pitch-power",
        "pitch-bodies",
        "force-printed",
        "negation",
        "daze",
        "daze-pay",
        "daze-ordered",
        "fireblast",
        "fireblast-countered",
        "fireblast-tax",
    ] {
        let (mut p, mut q) = (Player::default(), Player::default());
        let burn = mode.starts_with("fireblast");
        let daze = mode.starts_with("daze");
        let printed = mode == "force-printed";
        let name = if burn {
            "Fireblast"
        } else if daze {
            "Daze"
        } else if mode == "negation" {
            "Force of Negation"
        } else {
            "Force of Will"
        };
        p.library = vec![card("Island")?; 10];
        q.library = vec![card("Mountain")?; 10];
        if mode == "pitch-before" {
            p.hand.push(card("Brainstorm")?);
        }
        let index = p.hand.len();
        p.hand.push(card(name)?);
        if matches!(mode, "pitch-after" | "negation") || printed {
            p.hand.push(card("Brainstorm")?);
        }
        let pitches: &[&str] = match mode {
            "pitch-spells" => &["Divination", "Brainstorm"],
            "pitch-power" => &["Air Elemental", "Divination"],
            "pitch-bodies" => &["Air Elemental", "Wind Drake"],
            _ => &[],
        };
        for &pitch in pitches {
            p.hand.push(card(pitch)?);
        }
        if burn {
            for _ in 0..2 {
                p.put_in_play(card("Mountain")?);
            }
            if mode == "fireblast-tax" {
                q.put_in_play(card("Sphere of Resistance")?);
            }
            if mode == "fireblast-countered" {
                q.hand.push(card("Counterspell")?);
                for _ in 0..2 {
                    q.put_in_play(card("Island")?);
                }
            }
        } else {
            if mode == "daze-ordered" {
                p.put_in_play(card("Volcanic Island")?);
            }
            for _ in 0..if printed { 5 } else { usize::from(daze) } {
                p.put_in_play(card("Island")?);
            }
            if mode == "daze-ordered" {
                p.battlefield[1].tapped = true;
            }
            for _ in 0..if mode == "daze-pay" { 2 } else { 1 } {
                q.put_in_play(card("Mountain")?);
            }
            q.hand.push(card("Lightning Bolt")?);
        }
        let mut g = Game::with_starting_player([q, p], if burn { Two } else { One });
        g.phase = Phase::Main1;
        let target = if burn {
            Target::Player(One)
        } else {
            g.cast_with_priority(One, CastFrom::Hand(0), Target::Player(Two), 0)?;
            Target::Spell(g.top_spell_id().ok_or("missing burn spell")?)
        };
        g.cast_hand_with_mana(
            Two,
            index,
            target,
            0,
            if printed {
                SpellMana::Printed
            } else {
                SpellMana::Alternative(0)
            },
        )?;
        state(mode, "paid", &g);
        if mode == "fireblast-countered" {
            let id = g.top_spell_id().ok_or("missing Fireblast")?;
            g.cast_with_priority(One, CastFrom::Hand(0), Target::Spell(id), 0)?;
        }
        g.resolve_stack()?;
        state(mode, "resolved", &g);
    }
    Ok(())
}
