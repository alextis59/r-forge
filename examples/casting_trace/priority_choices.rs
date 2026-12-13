use super::*;
use forge_native::{
    duel::{AiPolicy, PriorityPlay, choose_priority_play},
    game::{Destination, Phase, board_ability::Targets, card_identity::PlayerZone},
};

pub(super) fn run(db: &Catalog) -> Result<(), String> {
    let card = |n: &str| parse_card(db.get(n).ok_or("missing priority choice card")?);
    {
        let mut player = Player::default();
        for _ in 0..2 {
            player.put_in_play(card("Prodigal Sorcerer")?);
        }
        let game = Game::new([player, Player::default()]);
        let hosts = &game.player(One).battlefield;
        println!(
            "TRACE mc-match-default|{}",
            forge_native::ai_profile::MatchPreferences::default().flat_monte_carlo
        );
        for (name, first, second) in [
            ("unset", Target::None, Target::None),
            ("same", Target::Player(Two), Target::Player(Two)),
            ("other", Target::Player(Two), Target::Player(One)),
        ] {
            let a = PriorityPlay::TapDamage {
                source: hosts[0].id,
                target: first,
            };
            let b = PriorityPlay::TapDamage {
                source: hosts[1].id,
                target: second,
            };
            let kept = forge_native::duel::dedupe_rollout_plays(&game, One, [b.clone(), a]);
            println!(
                "TRACE mc-copies-{name}|{}|{}",
                kept.len(),
                kept.first() == Some(&b)
            );
        }
    }
    for search in [false, true] {
        for reverse in [false, true] {
            for (islands, spell) in [(1, "Coral Merfolk"), (2, "Air Elemental")] {
                let (mut p, mut q) = (Player::default(), Player::default());
                for _ in 0..islands {
                    p.put_in_play(card("Island")?);
                }
                for name in if reverse {
                    ["Island", "Tranquil Cove"]
                } else {
                    ["Tranquil Cove", "Island"]
                } {
                    p.hand.push(card(name)?);
                }
                p.hand.push(card(spell)?);
                p.library = vec![card("Island")?; 10];
                q.library = vec![card("Mountain")?; 10];
                let mut g = Game::new([p, q]);
                g.phase = Phase::Main1;
                let policy = AiPolicy {
                    spell_search: search.then(Default::default),
                    ..Default::default()
                };
                let Some(PriorityPlay::Land(i)) = choose_priority_play(&mut g, One, policy) else {
                    return Err("expected a land".into());
                };
                println!(
                    "TRACE land-choice-{islands}-{reverse}-{search}|{}",
                    g.player(One).hand[i].name
                );
            }
        }
    }
    for mode in ["empty", "weighted", "unavailable", "choose", "removed"] {
        let mut p = Player::default();
        for _ in 0..8 {
            p.put_in_play(card("Island")?);
        }
        if mode != "empty" {
            p.library = vec![card("Air Elemental")?; if mode == "weighted" { 1 } else { 3 }];
            p.hand.push(card("Grizzly Bears")?);
        }
        let i = p.hand.len();
        p.hand.push(card("Belbe's Portal")?);
        let mut g = Game::new([p, Player::default()]);
        g.phase = Phase::Main2;
        g.cast_main(i, Target::None)?;
        g.resolve_stack()?;
        let host = g.player(One).battlefield.last().unwrap();
        let kind = host.chosen_creature_type().ok_or("missing creature type")?;
        let id = host.id;
        if matches!(mode, "choose" | "removed") {
            g.add_card_to_zone(One, PlayerZone::Hand, card("Air Elemental")?);
        }
        g.activate_hand_entry(One, id)?;
        if mode == "removed" {
            g.move_from_battlefield(One, id, Destination::Hand)?;
        }
        g.resolve_stack()?;
        let p = g.player(One);
        let c = p
            .battlefield
            .iter()
            .find(|b| b.card.has_type("Creature"))
            .map_or("none", |b| b.card.name);
        println!("TRACE portal-{mode}|{kind}|{c}|{}", p.hand.len());
    }
    for mode in [
        "empty",
        "held-spell",
        "too-few-lands",
        "spare-land",
        "two-lands",
        "flashback",
        "full-hand",
    ] {
        let (mut p, mut q) = (Player::default(), Player::default());
        p.put_in_play(card("Mind Over Matter")?);
        q.put_in_play(card("Grizzly Bears")?);
        for _ in 0..match mode {
            "spare-land" => 6,
            "two-lands" => 5,
            _ => 2,
        } {
            p.put_in_play(card("Island")?);
        }
        let hand: &[&str] = match mode {
            "held-spell" => &["Stroke of Genius"],
            "too-few-lands" | "spare-land" => &["Plains"],
            "two-lands" => &["Forest", "Plains"],
            "flashback" => &["Deep Analysis"],
            "full-hand" => &["Grizzly Bears"; 8],
            _ => &[],
        };
        for &name in hand {
            p.hand.push(card(name)?);
        }
        let mut g = Game::new([p, q]);
        g.phase = Phase::Main2;
        let willing = g.preferred_board_ability(One).is_some();
        println!("TRACE mind-discard-{mode}|{willing}");
    }
    for mode in [
        "blocker",
        "before",
        "defend",
        "after",
        "already-tapped",
        "own-only",
    ] {
        let (mut p, mut q) = (Player::default(), Player::default());
        for n in ["Puppet Strings", "Island", "Island"] {
            p.put_in_play(card(n)?);
        }
        if mode == "blocker" {
            p.put_in_play(card("Grizzly Bears")?);
            p.battlefield.last_mut().unwrap().summoning_sick = false;
        }
        if mode != "own-only" {
            for n in ["Grizzly Bears", "Air Elemental"] {
                q.put_in_play(card(n)?);
                q.battlefield.last_mut().unwrap().summoning_sick = false;
            }
            q.battlefield.last_mut().unwrap().tapped = mode == "already-tapped";
        }
        let mut g = Game::with_starting_player([p, q], if mode == "defend" { Two } else { One });
        g.phase = if matches!(mode, "blocker" | "before" | "defend") {
            Phase::Main1
        } else {
            Phase::Main2
        };
        let action = choose_priority_play(&mut g, One, AiPolicy::default());
        let target = match action {
            Some(PriorityPlay::BoardAbility(play)) => match play.targets {
                Targets::One(r) => g
                    .player(r.controller)
                    .battlefield
                    .iter()
                    .find(|b| b.id == r.id)
                    .map(|b| b.card.name),
                _ => None,
            },
            _ => None,
        };
        println!("TRACE mind-target-{mode}|{}", target.unwrap_or("none"));
    }
    for mode in ["giant", "flying", "black", "short-mana"] {
        let (mut attacker, mut defender) = (Player::default(), Player::default());
        defender.life = if mode == "black" { 2 } else { 3 };
        for _ in 0..if mode == "short-mana" { 1 } else { 2 } {
            defender.put_in_play(card("Swamp")?);
        }
        defender.hand.push(card("Doom Blade")?);
        if mode == "flying" {
            defender.put_in_play(card("Grizzly Bears")?);
        }
        let name = match mode {
            "flying" => "Air Elemental",
            "black" => "Black Knight",
            _ => "Hill Giant",
        };
        attacker.put_in_play(card(name)?);
        attacker.battlefield[0].summoning_sick = false;
        defender.library = vec![card("Swamp")?; 10];
        attacker.library = vec![card("Mountain")?; 10];
        let mut game = Game::new([attacker, defender]);
        game.phase = Phase::Combat;
        game.declare_attackers(&[0], |_| true)?;
        let policy = AiPolicy {
            spell_search: Some(Default::default()),
            ..Default::default()
        };
        let (spell, target) = match choose_priority_play(&mut game, Two, policy) {
            Some(PriorityPlay::Cast(source, Target::Creature { controller, id })) => {
                let target = game
                    .player(controller)
                    .battlefield
                    .iter()
                    .find(|b| b.id == id)
                    .ok_or("missing attacker")?;
                (
                    source.card(game.player(Two)).ok_or("missing removal")?.name,
                    target.card.name,
                )
            }
            None => ("pass", "none"),
            _ => return Err(format!("unexpected defensive action in {mode}")),
        };
        println!("TRACE lethal-attack-{mode}|{spell}|{target}");
    }
    for mode in [
        "wins",
        "trade",
        "first-strike",
        "unblocked",
        "no-blocker",
        "both-win",
        "mixed",
        "one-unblocked",
    ] {
        use forge_native::game::Attack;
        let on_attack = matches!(mode, "one-unblocked" | "unblocked");
        let mut ai = Player::default();
        ai.put_in_play(card("Forest")?);
        ai.hand.push(card("Giant Growth")?);
        let mut other = Player::default();
        let (active, defender) = if on_attack {
            (&mut ai, &mut other)
        } else {
            (&mut other, &mut ai)
        };
        let count = if matches!(mode, "one-unblocked" | "mixed" | "both-win") {
            2
        } else {
            1
        };
        let mut fights = vec![];
        for i in 0..count {
            let mine = if mode == "first-strike" {
                "Knight of Meadowgrain"
            } else if mode == "trade" || mode == "mixed" && i == 1 {
                "Grizzly Bears"
            } else {
                "Craw Wurm"
            };
            let attacker = active.battlefield.len();
            active.put_in_play(card(if on_attack { mine } else { "Grizzly Bears" })?);
            active.battlefield[attacker].summoning_sick = false;
            let blockers = if matches!(mode, "no-blocker" | "unblocked")
                || mode == "one-unblocked" && i == 1
            {
                vec![]
            } else {
                let blocker = defender.battlefield.len();
                defender.put_in_play(card(if on_attack { "Grizzly Bears" } else { mine })?);
                defender.battlefield[blocker].summoning_sick = false;
                vec![blocker]
            };
            fights.push(Attack { attacker, blockers });
        }
        let mut g = Game::with_starting_player([other, ai], if on_attack { Two } else { One });
        g.phase = Phase::Combat;
        let indices: Vec<_> = fights.iter().map(|f| f.attacker).collect();
        g.declare_attackers(&indices, |_| true)?;
        g.declare_blocks(&fights)?;
        println!(
            "TRACE defense-pump-{mode}|{}",
            g.needless_combat_pump(Two, &g.player(Two).hand[0])
        );
    }
    Ok(())
}
