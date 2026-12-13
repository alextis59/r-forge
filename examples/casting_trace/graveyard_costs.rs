use super::{CastFrom, Catalog, Game, One, Player, Two, parse_card};
use forge_native::game::{Phase, Target, depths::PermanentRef, rule_counters::Kind};

pub(super) fn run(catalog: &Catalog) -> Result<(), String> {
    let card = |n: &str| parse_card(catalog.get(n).ok_or_else(|| format!("missing {n}"))?);
    let contents = [
        "Shock",
        "Ponder",
        "Grizzly Bears",
        "Ornithopter",
        "Island",
        "Sol Ring",
    ];
    for name in [
        "Tolarian Terror",
        "Cryptic Serpent",
        "Ghoultree",
        "Chitin Gravestalker",
        "Nemesis of Mortals",
        "Writhing Necromass",
    ] {
        let land = match name {
            "Tolarian Terror" | "Cryptic Serpent" => "Island",
            "Chitin Gravestalker" | "Writhing Necromass" => "Swamp",
            _ => "Forest",
        };
        for cards in [0, 1, 3, 7, 12] {
            let mut p = Player::default();
            let mut q = Player::default();
            for _ in 0..9 {
                p.put_in_play(card(land)?);
            }
            for i in 0..cards {
                p.graveyard.push(card(contents[i % contents.len()])?);
            }
            for n in contents {
                q.graveyard.push(card(n)?);
            }
            p.hand.push(card(name)?);
            let mut g = Game::new([p, q]);
            g.phase = Phase::Main1;
            g.cast_with_priority(One, CastFrom::Hand(0), Target::None, 0)?;
            let tapped = g
                .player(One)
                .battlefield
                .iter()
                .filter(|b| b.card.is_land() && b.tapped)
                .count();
            g.resolve_stack()?;
            println!(
                "TRACE grave-cost-{name}-{cards}|{tapped}|{}",
                g.player(One)
                    .battlefield
                    .iter()
                    .any(|b| b.card.name == name)
            );
        }
    }
    for creatures in [0, 1, 4, 7, 9] {
        let mut p = Player::default();
        p.put_in_play(card("Nemesis of Mortals")?);
        for _ in 0..9 {
            p.put_in_play(card("Forest")?);
        }
        for _ in 0..creatures {
            p.graveyard.push(card("Grizzly Bears")?);
        }
        let mut g = Game::new([p, Player::default()]);
        g.phase = Phase::Main1;
        let id = g.player(One).battlefield[0].id;
        g.activate_monstrosity(One, id, 0)?;
        g.resolve_stack()?;
        let p = g.player(One);
        let tapped = p
            .battlefield
            .iter()
            .filter(|b| b.card.is_land() && b.tapped)
            .count();
        let body = &p.battlefield[0];
        println!(
            "TRACE grave-cost-monstrous-{creatures}|{tapped}|{}|{}",
            body.plus_one_counters, body.monstrous
        );
    }
    for mode in [
        "land", "artifact", "friendly", "opposing", "untap", "stun", "removed",
    ] {
        let mut p = Player::default();
        let mut q = Player::default();
        for player in [&mut p, &mut q] {
            for _ in 0..2 {
                player.put_in_play(card("Island")?);
            }
        }
        let owner = if mode == "friendly" { &mut p } else { &mut q };
        owner.put_in_play(card(match mode {
            "land" => "Forest",
            "artifact" => "Sol Ring",
            _ => "Grizzly Bears",
        })?);
        owner.battlefield[2].tapped = matches!(mode, "untap" | "stun");
        p.hand.push(card("Twiddle")?);
        if mode == "removed" {
            q.hand.push(card("Unsummon")?);
        }
        let mut g = Game::new([p, q]);
        g.phase = Phase::Main1;
        let seat = if mode == "friendly" { One } else { Two };
        let r = PermanentRef {
            controller: seat,
            id: g.player(seat).battlefield[2].id,
        };
        if mode == "stun" {
            g.put_rule_counters(r, Kind::Stun, 1)?;
        }
        g.cast_with_priority(One, CastFrom::Hand(0), r.target(), 0)?;
        if mode == "removed" {
            g.cast_with_priority(Two, CastFrom::Hand(0), r.target(), 0)?;
        }
        if matches!(mode, "untap" | "stun") {
            g.resolve_top_tap_or_untap(false)?;
        } else {
            g.resolve_stack()?;
        }
        let current = g.player(seat).battlefield.iter().find(|b| b.id == r.id);
        println!(
            "TRACE twiddle-{mode}|{}|{}|{}",
            current.is_some(),
            current.is_some_and(|b| b.tapped),
            current.map_or(0, |b| b.stun_counters)
        );
    }
    for mode in [
        "mixed",
        "other-order",
        "first-gone",
        "second-gone",
        "both-gone",
        "stun",
    ] {
        let mut p = Player::default();
        let mut q = Player::default();
        for player in [&mut p, &mut q] {
            for _ in 0..3 {
                player.put_in_play(card("Island")?);
            }
        }
        p.hand.push(card("Toils of Night and Day")?);
        q.put_in_play(card("Sporecap Spider")?);
        q.put_in_play(card("Grizzly Bears")?);
        q.battlefield[3].tapped = mode == "other-order";
        q.battlefield[4].tapped = mode != "other-order";
        q.hand = vec![card("Unsummon")?; 2];
        let mut g = Game::new([p, q]);
        g.phase = Phase::Main1;
        let [a, b] = [3, 4].map(|i| PermanentRef {
            controller: Two,
            id: g.player(Two).battlefield[i].id,
        });
        if mode == "stun" {
            g.put_rule_counters(b, Kind::Stun, 1)?;
        }
        g.cast_target_clauses(One, CastFrom::Hand(0), &[&[a.target()], &[b.target()]])?;
        for (target, gone) in [(a, "first-gone"), (b, "second-gone")] {
            if mode == "both-gone" || mode == gone {
                g.cast_with_priority(Two, CastFrom::Hand(0), target.target(), 0)?;
                g.resolve_top()?;
            }
        }
        g.resolve_tap_or_untap_clauses(&[mode != "other-order", mode == "other-order"])?;
        let [a, b] = [a, b].map(|r| g.player(Two).battlefield.iter().find(|p| p.id == r.id));
        println!(
            "TRACE toils-{mode}|{}|{}|{}|{}|{}",
            a.is_some(),
            a.is_some_and(|p| p.tapped),
            b.is_some(),
            b.is_some_and(|p| p.tapped),
            b.map_or(0, |p| p.stun_counters)
        );
    }
    Ok(())
}
