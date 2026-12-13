use super::*;
use forge_native::{
    duel::plan_main_casts,
    game::Phase,
    mana::Color::{Black, Blue, Colorless},
};

fn trace(mode: &str, stage: &str, g: &Game, paid: bool) {
    let taps: String = g
        .player(One)
        .battlefield
        .iter()
        .map(|b| if b.tapped { '1' } else { '0' })
        .collect();
    let mut mana = String::new();
    for seat in [One, Two] {
        let p = g.player(seat);
        for bit in [1, 2, 4, 8, 16, 32] {
            mana.push_str(
                &p.mana_pool
                    .iter()
                    .filter(|&&m| m & 63 == bit)
                    .count()
                    .to_string(),
            );
        }
        mana.push('/');
    }
    println!(
        "TRACE mana-refund-{mode}-{stage}|{taps}|{mana}|{paid}|{}",
        g.stack_size()
    );
}
pub(super) fn run(db: &Catalog) -> Result<(), String> {
    let card = |name: &str| parse_card(db.get(name).ok_or("missing refund card")?);
    for mode in [
        "coffers",
        "signet",
        "prefloated",
        "basic",
        "sol",
        "high-tide",
        "ancient-tomb",
        "petal",
        "tower",
    ] {
        let (host, producer) = match mode {
            "coffers" => ("Hymn to Tourach", "Cabal Coffers"),
            "sol" => ("Silvercoat Lion", "Sol Ring"),
            "basic" => ("Dark Ritual", "Swamp"),
            "high-tide" => ("Counterspell", "Island"),
            "ancient-tomb" => ("Silvercoat Lion", "Ancient Tomb"),
            "petal" => ("Walking Corpse", "Lotus Petal"),
            "tower" => ("Silvercoat Lion", "Urza's Tower"),
            _ => ("Walking Corpse", "Dimir Signet"),
        };
        let mut p = Player::default();
        p.put_in_play(card(if mode == "high-tide" {
            "Island"
        } else {
            "Swamp"
        })?);
        if mode == "coffers" {
            p.put_in_play(card("Swamp")?);
        }
        let id = p.battlefield.len() as u64;
        p.put_in_play(card(producer)?);
        p.hand.push(card(host)?);
        if mode == "high-tide" {
            p.hand.push(card("High Tide")?);
        }
        let mut g = Game::new([p, Player::default()]);
        g.phase = Phase::Main1;
        if mode == "high-tide" {
            g.cast_main(1, Target::None)?;
            g.resolve_stack()?;
        }
        trace(mode, "initial", &g, false);
        if mode == "prefloated" {
            g.activate_mana(One, 0, Black, None)?;
        }
        let mut pay = g.begin_spell_payment(One, 0)?;
        let units = match mode {
            "signet" | "prefloated" => pay.activate_filter(One, id, 0, &[Blue, Black])?,
            "sol" | "ancient-tomb" | "tower" => pay.activate(One, id, Colorless, None)?,
            "high-tide" => pay.activate(One, id, Blue, None)?,
            _ => pay.activate(One, id, Black, None)?,
        };
        println!(
            "TRACE mana-refund-{mode}-source|{}|{}",
            pay.from_undoable_ability(units[0]),
            pay.game().player(One).life
        );
        trace(mode, "activated", pay.game(), false);
        if matches!(mode, "sol" | "high-tide" | "ancient-tomb") {
            pay.pay(&units[..1])?;
        } else {
            pay.pay(&units)?;
        }
        let target = if mode == "coffers" {
            Target::Player(Two)
        } else {
            Target::None
        };
        trace(mode, "spent", pay.game(), pay.can_cast(target, 0));
        pay.cancel();
        trace(mode, "refund", &g, false);
    }
    let mut p = Player::default();
    p.hand.push(card("Bear Cub")?);
    let mut q = Player::default();
    q.put_in_play(card("Island")?);
    let mut g = Game::new([p, q]);
    g.activate_mana(Two, 0, Blue, None)?;
    let mut pay = g.begin_spell_payment(One, 0)?;
    let u = pay.floating(Two).next().ok_or("missing blue mana")?;
    pay.pay(&[u])?;
    pay.cancel();
    trace("foreign", "refund", &g, false);
    for name in [
        "Hymn to Tourach",
        "Mind Knives",
        "Stupor",
        "Specter's Wail",
        "Flay",
        "Skullscorch",
        "Resounding Scream",
        "Whispers of Emrakul",
    ] {
        for (n, self_target, phase) in [
            (3, false, Phase::Main1),
            (3, false, Phase::Main2),
            (0, false, Phase::Main2),
            (1, true, Phase::Main2),
        ] {
            let mode = format!(
                "{}-{n}-{self_target}-{}",
                name.replace(' ', "-"),
                if phase == Phase::Main1 {
                    "first"
                } else {
                    "second"
                }
            );
            let mut players = [Player::default(), Player::default()];
            for _ in 0..4 {
                players[0].put_in_play(card(if name == "Skullscorch" {
                    "Mountain"
                } else {
                    "Swamp"
                })?);
            }
            players[0].hand.push(card(name)?);
            let who = if self_target { One } else { Two };
            for _ in 0..n {
                players[who as usize].hand.push(card("Plains")?);
            }
            let mut g = Game::new(players);
            g.phase = phase;
            let cast = plan_main_casts(&g, 1)?.iter().any(|d| d.name == name);
            let legal = g.cast_main(0, who).is_ok();
            println!("TRACE discard-{mode}-legal|{legal}|{cast}");
            if legal {
                println!(
                    "TRACE discard-{mode}-cast|{}|{}|{}",
                    g.player(who).hand.len(),
                    g.player(who).graveyard.len(),
                    g.stack_size()
                );
                g.resolve_stack()?;
                println!(
                    "TRACE discard-{mode}-done|{}|{}|{}",
                    g.player(who).hand.len(),
                    g.player(who).graveyard.len(),
                    g.stack_size()
                );
            }
        }
    }
    for (name, life, resource) in [
        ("Flay", 20, false),
        ("Flay", 20, true),
        ("Whispers of Emrakul", 20, false),
        ("Whispers of Emrakul", 20, true),
        ("Skullscorch", 3, false),
        ("Skullscorch", 4, false),
        ("Skullscorch", 7, false),
        ("Skullscorch", 8, false),
        ("Skullscorch", 20, false),
    ] {
        let mut p = Player::default();
        for _ in 0..4 {
            p.put_in_play(card(if name == "Skullscorch" {
                "Mountain"
            } else {
                "Swamp"
            })?);
        }
        p.hand.push(card(name)?);
        if name == "Whispers of Emrakul" {
            for c in ["Ornithopter", "Swamp", "Forest"] {
                p.graveyard.push(card(c)?);
            }
        }
        let mut q = Player::default();
        q.life = life;
        if resource && name == "Flay" {
            q.put_in_play(card("Forest")?);
        }
        q.hand = vec![card("Plains")?; 3];
        let mut game = Game::new([p, q]);
        game.phase = Phase::Main2;
        game.cast_main(0, Two)?;
        if resource && name == "Whispers of Emrakul" {
            game.add_card_to_zone(
                One,
                forge_native::game::card_identity::PlayerZone::Graveyard,
                card("Shock")?,
            );
        }
        game.resolve_stack()?;
        let q = game.player(Two);
        println!(
            "TRACE discard-option-{}-{life}-{resource}|{}|{}|{}",
            name.replace(' ', "-"),
            q.hand.len(),
            q.life,
            q.battlefield.iter().filter(|b| b.tapped).count()
        );
    }
    let mut p = Player::default();
    for land in [
        "Swamp", "Swamp", "Swamp", "Swamp", "Swamp", "Swamp", "Mountain", "Island",
    ] {
        p.put_in_play(card(land)?);
    }
    p.hand.push(card("Resounding Scream")?);
    p.library.push(card("Forest")?);
    let mut q = Player::default();
    q.hand = vec![card("Plains")?; 3];
    let mut game = Game::new([p, q]);
    game.phase = Phase::Main2;
    game.cycle(One, 0)?;
    for stage in ["activated", "discarded", "drawn"] {
        if stage != "activated" {
            game.resolve_top()?;
        }
        println!(
            "TRACE discard-cycle-{stage}|{}|{}|{}|{}",
            game.player(One).hand.len(),
            game.player(Two).hand.len(),
            game.player(One).graveyard.len(),
            game.stack_size()
        );
    }
    Ok(())
}
