use super::*;
use forge_native::game::{
    CastFrom, Phase, card_identity::PlayerZone, depths::PermanentRef, rule_counters::Kind,
};

fn shield_spells(db: &Catalog) -> Result<(), String> {
    let parse = |name| parse_card(db.get(name).ok_or_else(|| format!("missing {name}"))?);
    for mode in [
        "regular",
        "double",
        "prohibit",
        "blank-first",
        "blank-later",
    ] {
        let mut p = Player::default();
        for (land, count) in [("Forest", 2), ("Island", 2), ("Plains", 3)] {
            for _ in 0..count {
                p.put_in_play(parse(land)?);
            }
        }
        p.library = vec![parse("Plains")?; 5];
        match mode {
            "double" => p.put_in_play(parse("Doubling Season")?),
            "prohibit" => p.put_in_play(parse("Solemnity")?),
            "blank-first" => p.put_in_play(parse("Humility")?),
            _ => {}
        }
        p.hand
            .extend([parse("Disciplined Duelist")?, parse("Boon of Safety")?]);
        let mut g = Game::new([p, Player::default()]);
        g.phase = Phase::Main2;
        g.cast_with_priority(One, CastFrom::Hand(0), Target::None, 0)?;
        g.resolve_stack()?;
        let body = g
            .player(One)
            .battlefield
            .iter()
            .find(|b| b.card.name == "Disciplined Duelist")
            .ok_or("missing duelist")?;
        let entry = body.shield_counters;
        let id = body.id;
        if mode == "blank-later" {
            g.add_card_to_zone(One, PlayerZone::Battlefield, parse("Humility")?);
        }
        g.cast_with_priority(
            One,
            CastFrom::Hand(0),
            Target::Creature {
                controller: One,
                id,
            },
            0,
        )?;
        g.resolve_stack()?;
        let body = g
            .player(One)
            .battlefield
            .iter()
            .find(|b| b.id == id)
            .ok_or("missing duelist")?;
        println!(
            "TRACE shield-spells-{mode}|{entry}|{}|{}",
            body.shield_counters,
            body.keywords().double_strike
        );
    }
    Ok(())
}

pub(super) fn run(db: &Catalog) -> Result<(), String> {
    let parse = |name| parse_card(db.get(name).ok_or_else(|| format!("missing {name}"))?);
    for mode in [
        "damage",
        "unpreventable",
        "lethal-unpreventable",
        "destroy",
        "destroy-no-regen",
        "bounce",
        "untap",
        "finality",
        "sacrifice",
        "blanked",
    ] {
        let mut p = Player::default();
        p.put_in_play(parse(if mode == "lethal-unpreventable" {
            "Grizzly Bears"
        } else {
            "Serra Angel"
        })?);
        if mode == "untap" {
            p.battlefield[0].tapped = true;
        }
        if mode == "blanked" {
            p.put_in_play(parse("Humility")?);
        }
        let mut q = Player::default();
        for (land, count) in [("Swamp", 6), ("Mountain", 6), ("Island", 4), ("Forest", 4)] {
            for _ in 0..count {
                q.put_in_play(parse(land)?);
            }
        }
        if mode.ends_with("unpreventable") {
            q.put_in_play(parse("Leyline of Punishment")?);
        }
        let mut g = Game::with_starting_player([p, q], Two);
        g.phase = Phase::Main2;
        let body = &g.player(One).battlefield[0];
        let reference = PermanentRef {
            controller: One,
            id: body.id,
        };
        let id = body.card.game_id.ok_or("missing angel ID")?;
        let (kind, spell) = match mode {
            "damage" | "unpreventable" | "lethal-unpreventable" | "blanked" => {
                (Kind::Shield, "Shock")
            }
            "destroy" => (Kind::Shield, "Murder"),
            "destroy-no-regen" => (Kind::Shield, "Terror"),
            "bounce" => (Kind::Shield, "Unsummon"),
            "untap" => (Kind::Stun, "Burst of Strength"),
            "finality" => (Kind::Finality, "Murder"),
            "sacrifice" => (Kind::Finality, "Diabolic Edict"),
            _ => unreachable!(),
        };
        let baseline = body.rule_counter_replacements().count();
        g.put_rule_counters(reference, kind, 2)?;
        for i in 0..3 {
            let p = g.player(One);
            let current = p.battlefield.iter().find(|b| b.card.game_id == Some(id));
            let (zone, amount, replacements, damage, tapped) = if let Some(b) = current {
                let amount = match kind {
                    Kind::Shield => b.shield_counters,
                    Kind::Stun => b.stun_counters,
                    Kind::Finality => b.finality_counters,
                };
                (
                    "Battlefield",
                    amount,
                    b.rule_counter_replacements().count() - baseline,
                    b.marked_damage(),
                    b.tapped,
                )
            } else {
                let zone = [
                    ("Graveyard", &p.graveyard),
                    ("Hand", &p.hand),
                    ("Exile", &p.exile),
                ]
                .into_iter()
                .find(|(_, cards)| cards.iter().any(|c| c.game_id == Some(id)))
                .ok_or("missing angel")?
                .0;
                (zone, 0, 0, 0, false)
            };
            println!(
                "TRACE status-counters-{mode}|{i}|{zone}|{amount}|{replacements}|{damage}|{tapped}"
            );
            if current.is_none() || i == 2 {
                break;
            }
            let target = if mode == "sacrifice" {
                Target::Player(One)
            } else {
                Target::Creature {
                    controller: One,
                    id: reference.id,
                }
            };
            g.add_card_to_zone(Two, PlayerZone::Hand, parse(spell)?);
            g.cast_with_priority(Two, CastFrom::Hand(0), target, 0)?;
            g.resolve_stack()?;
        }
    }
    shield_spells(db)
}
