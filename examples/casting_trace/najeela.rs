use super::*;
use forge_native::game::{
    Destination, Phase,
    board_ability::{Play, Targets},
    depths::PermanentRef,
};

fn state(mode: &str, step: &str, game: &Game) {
    let cards = &game.player(Two).battlefield;
    println!(
        "TRACE najeela-{mode}-{step}|{}|{}|{}|{}|{}|{}",
        game.stack_size(),
        cards.iter().filter(|b| b.card.is_token).count(),
        cards.iter().filter(|b| b.is_attacking()).count(),
        cards
            .iter()
            .filter(|b| b.power_toughness().is_some() && b.tapped)
            .count(),
        cards
            .iter()
            .filter(|b| b.keywords().trample && b.has_haste() && b.lifelink_instances() > 0)
            .count(),
        cards
            .iter()
            .filter(|b| b.card.is_land() && b.tapped)
            .count()
    );
}

fn counter(g: &mut Game) -> Result<(), &'static str> {
    let target = g
        .abilities_on_stack()
        .next_back()
        .ok_or("missing Najeela ability")?;
    g.cast_with_priority(One, CastFrom::Hand(0), Target::Ability(target.id), 0)?;
    Ok(())
}

fn creatures(p: &Player) -> String {
    let mut list: Vec<_> = p
        .battlefield
        .iter()
        .filter_map(|b| {
            let (power, toughness) = b.signed_power_toughness()?;
            let name = if b.card.is_token {
                "token"
            } else {
                b.card.name
            };
            Some(format!(
                "{name}={power}/{toughness}/{}/{}",
                b.has_vigilance(),
                b.has_haste()
            ))
        })
        .collect();
    list.sort();
    list.join(",")
}

fn anthems(db: &Catalog) -> Result<(), String> {
    let card = |n: &str| parse_card(db.get(n).ok_or("missing anthem fixture")?);
    for name in [
        "Chief of the Edge",
        "Chief of the Scale",
        "Goblin Chieftain",
        "Intangible Virtue",
        "Captain of the Watch",
        "Elesh Norn, Grand Cenobite",
        "Kaervek, the Spiteful",
    ] {
        let (mut me, mut foe) = (Player::default(), Player::default());
        for player in [&mut me, &mut foe] {
            for body in ["Changeling Outcast", "Elvish Warrior", "Darksteel Myr"] {
                player.put_in_play(card(body)?);
            }
        }
        for land in ["Plains", "Swamp", "Mountain", "Forest"] {
            for _ in 0..5 {
                me.put_in_play(card(land)?);
            }
        }
        me.hand = vec![card("Raise the Alarm")?, card(name)?];
        let mut g = Game::before_first_upkeep([foe, me], Two);
        g.phase = Phase::Main1;
        g.check_state_effects();
        for _ in 0..2 {
            g.cast_from(CastFrom::Hand(0), Target::None)?;
            g.resolve_stack()?;
        }
        println!(
            "TRACE warrior-anthem-{name}-active|{}|{}",
            creatures(g.player(Two)),
            creatures(g.player(One))
        );
        let host = g
            .player(Two)
            .battlefield
            .iter()
            .find(|b| b.card.name == name)
            .ok_or("missing resolved anthem")?
            .id;
        g.move_from_battlefield(Two, host, Destination::Hand)?;
        println!(
            "TRACE warrior-anthem-{name}-removed|{}|{}",
            creatures(g.player(Two)),
            creatures(g.player(One))
        );
    }
    Ok(())
}

pub(super) fn run(db: &Catalog) -> Result<(), String> {
    let card = |n: &str| parse_card(db.get(n).ok_or("missing combat fixture")?);
    for mode in [
        "allied",
        "enemy",
        "nonwarrior",
        "double",
        "lost",
        "stifle-token",
        "extra",
        "stifle-extra",
        "lost-extra",
        "no-attack",
    ] {
        let (mut me, mut foe) = (Player::default(), Player::default());
        me.library = vec![card("Runeclaw Bear")?; 4];
        foe.library = me.library.clone();
        let host = card("Najeela, the Blade-Blossom")?;
        if mode == "enemy" {
            foe.put_in_play(host);
            me.put_in_play(card("Elvish Warrior")?);
        } else {
            me.put_in_play(host);
        }
        if mode == "nonwarrior" {
            me.put_in_play(card("Grizzly Bears")?);
        }
        if mode == "double" {
            me.put_in_play(card("Doubling Season")?);
        }
        for n in ["Plains", "Island", "Swamp", "Mountain", "Forest"] {
            me.put_in_play(card(n)?);
        }
        foe.put_in_play(card("Island")?);
        if mode.starts_with("stifle") {
            foe.hand.push(card("Stifle")?);
        }
        let source = PermanentRef {
            controller: Two,
            id: me.battlefield[0].id,
        };
        let mut g = Game::before_first_upkeep([foe, me], Two);
        g.phase = Phase::Combat;
        if mode != "no-attack" {
            g.declare_attackers(&[usize::from(mode == "nonwarrior")], |_| true)?;
        }
        state(mode, "declare", &g);
        if mode == "lost" {
            g.move_from_battlefield(Two, source.id, Destination::Hand)?;
        }
        if mode == "stifle-token" {
            counter(&mut g)?;
        }
        g.resolve_stack()?;
        state(mode, "tokens", &g);
        if !mode.contains("extra") && mode != "no-attack" {
            continue;
        }
        let early = g.preferred_board_ability(Two).is_some();
        g.phase = Phase::CombatEnd;
        let late = g.preferred_board_ability(Two).is_some();
        println!("TRACE najeela-{mode}-ai|{early}|{late}");
        g.activate_board_ability(Play {
            source,
            ability: 0,
            targets: Targets::All,
        })?;
        state(mode, "paid", &g);
        if mode == "lost-extra" {
            g.move_from_battlefield(Two, source.id, Destination::Hand)?;
        }
        if mode == "stifle-extra" {
            counter(&mut g)?;
        }
        g.resolve_stack()?;
        state(mode, "resolved", &g);
        g.advance()?;
        println!(
            "TRACE najeela-{mode}-another-combat|{}",
            g.phase == Phase::Combat
        );
    }
    anthems(db)
}
