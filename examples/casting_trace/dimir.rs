use super::*;
use forge_native::{
    game::{Phase, SpellMana, modal::ModeChoice},
    mana::Color,
};

fn names(cards: &[Card]) -> String {
    let mut names: Vec<_> = cards.iter().map(|c| c.name).collect();
    names.sort_unstable();
    names.join(",")
}

fn state(mode: &str, step: &str, g: &Game) {
    let (p, q) = (g.player(One), g.player(Two));
    let mut creatures: Vec<_> = q
        .battlefield
        .iter()
        .filter_map(|b| {
            let (p, t) = b.power_toughness()?;
            Some(format!("{}={p}/{t}", b.card.name))
        })
        .collect();
    creatures.sort_unstable();
    println!(
        "TRACE dimir-{mode}-{step}|{}|{}|{}|{}|{}|{}|{}|{}",
        g.stack_size(),
        q.life,
        p.library.len(),
        names(&p.hand),
        names(&p.graveyard),
        names(&q.graveyard),
        names(&q.exile),
        creatures.join(",")
    );
}

fn discard_unless_type(db: &Catalog) -> Result<(), String> {
    let card = |name| parse_card(db.get(name).ok_or("missing discard trace card")?);
    for (mode, spell, cards) in [
        (
            "cheapest",
            "Winternight Stories",
            &["Grizzly Bears", "Forest", "Hill Giant"][..],
        ),
        (
            "two",
            "Winternight Stories",
            &["Island", "Island", "Island"],
        ),
        (
            "identity",
            "Thirst for Identity",
            &["Island", "Llanowar Elves", "Forest"],
        ),
        (
            "artifact",
            "Thirst for Knowledge",
            &["Forest", "Sol Ring", "Island"],
        ),
        (
            "enchantment",
            "Thirst for Meaning",
            &["Forest", "Blood Moon", "Island"],
        ),
        (
            "basic",
            "Thirst for Discovery",
            &["Watery Grave", "Forest", "Sol Ring"],
        ),
        (
            "either-spell",
            "Practical Research",
            &["Hill Giant", "Shock", "Divination", "Island"],
        ),
        (
            "target",
            "Compulsive Research",
            &["Forest", "Air Elemental", "Hill Giant"],
        ),
        ("target-short", "Wrench Mind", &["Shock"]),
        ("target-artifact", "Wrench Mind", &["Shock", "Sol Ring"]),
    ] {
        let (mut p, mut q) = (Player::default(), Player::default());
        for land in [
            "Island", "Island", "Island", "Island", "Swamp", "Swamp", "Mountain",
        ] {
            p.put_in_play(card(land)?);
        }
        let targeted = mode.starts_with("target");
        let recipient = if targeted { &mut q } else { &mut p };
        if spell == "Wrench Mind" {
            recipient.hand = cards.iter().map(|n| card(n)).collect::<Result<_, _>>()?;
        } else {
            recipient.library = cards
                .iter()
                .rev()
                .map(|n| card(n))
                .collect::<Result<_, _>>()?;
        }
        p.hand.push(card(spell)?);
        let mut g = Game::new([p, q]);
        g.phase = Phase::Main1;
        g.cast_from(
            CastFrom::Hand(0),
            if targeted {
                Target::Player(Two)
            } else {
                Target::None
            },
        )?;
        g.resolve_stack()?;
        let (p, q) = (g.player(One), g.player(Two));
        println!(
            "TRACE dimir-discard-{mode}|{}|{}|{}|{}",
            names(&p.hand),
            names(&p.graveyard),
            names(&q.hand),
            names(&q.graveyard)
        );
    }
    Ok(())
}

fn additional_costs(db: &Catalog) -> Result<(), String> {
    use forge_native::game::{Destination, SpellMana, card_identity::PlayerZone};
    let card = |n| parse_card(db.get(n).ok_or("missing additional cost trace card")?);
    for mode in [
        "life",
        "discard",
        "walker",
        "countered",
        "lost",
        "indestructible",
        "axe-discard",
        "axe-mana",
    ] {
        let axe = mode.starts_with("axe");
        let discard = mode.ends_with("discard") || mode == "countered";
        let (mut p, mut q) = (Player::default(), Player::default());
        for _ in 0..if axe { 6 } else { 2 } {
            p.put_in_play(card(if axe { "Mountain" } else { "Swamp" })?);
        }
        for _ in 0..2 {
            q.put_in_play(card("Island")?);
        }
        q.put_in_play(card(match mode {
            "walker" => "Ajani, Mentor of Heroes",
            "indestructible" => "Darksteel Myr",
            _ => "Grizzly Bears",
        })?);
        p.hand = vec![
            card("Forest")?,
            card(if axe {
                "Lightning Axe"
            } else {
                "Bitter Triumph"
            })?,
        ];
        let mut g = Game::new([p, q]);
        g.phase = Phase::Main1;
        let id = g.player(Two).battlefield[2].id;
        let option = if axe {
            usize::from(!discard)
        } else {
            usize::from(discard)
        };
        g.cast_with_additional_cost(
            One,
            CastFrom::Hand(1),
            Target::Creature {
                controller: Two,
                id,
            },
            SpellMana::Printed,
            option,
            None,
        )?;
        for step in 0..2 {
            if step == 1 {
                if mode == "lost" {
                    g.move_from_battlefield(Two, id, Destination::Hand)?;
                }
                if mode == "countered" {
                    g.add_card_to_zone(Two, PlayerZone::Hand, card("Counterspell")?);
                    g.cast_with_priority(
                        Two,
                        CastFrom::Hand(0),
                        Target::Spell(g.top_spell_id().unwrap()),
                        0,
                    )?;
                }
                g.resolve_stack()?;
            }
            let (p, q) = (g.player(One), g.player(Two));
            println!(
                "TRACE dimir-cost-{mode}-{step}|{}|{}|{}|{}|{}|{}|{}",
                g.stack_size(),
                p.life,
                p.battlefield.iter().filter(|b| b.tapped).count(),
                names(&p.hand),
                names(&p.graveyard),
                names(&q.graveyard),
                names(&q.hand)
            );
        }
    }
    Ok(())
}

fn deceit_payments(db: &Catalog) -> Result<(), String> {
    let card = |name| parse_card(db.get(name).ok_or("missing Deceit trace card")?);
    for (mode, blue, black, other, evoke) in [
        ("blue", 2, 0, 4, false),
        ("black", 0, 2, 4, false),
        ("both", 2, 2, 2, false),
        ("neither", 1, 1, 4, false),
        ("evoke-blue", 2, 0, 0, true),
        ("evoke-black", 0, 2, 0, true),
        ("evoke-mixed", 1, 1, 0, true),
    ] {
        let (mut p, mut q) = (Player::default(), Player::default());
        for (land, count) in [("Island", blue), ("Swamp", black), ("Wastes", other)] {
            for _ in 0..count {
                p.put_in_play(card(land)?);
            }
        }
        p.hand.push(card("Deceit")?);
        q.put_in_play(card("Grizzly Bears")?);
        q.hand.extend([card("Forest")?, card("Air Elemental")?]);
        let mut g = Game::new([p, q]);
        g.phase = Phase::Main1;
        let payment = if evoke {
            SpellMana::Evoke(None)
        } else {
            SpellMana::Printed
        };
        g.cast_hand_with_mana(One, 0, Target::None, 0, payment)?;
        g.resolve_top()?;
        println!("TRACE dimir-deceit-{mode}-entered|{}", g.stack_size());
        g.resolve_stack()?;
        let (p, q) = (g.player(One), g.player(Two));
        println!(
            "TRACE dimir-deceit-{mode}-resolved|{}|{}|{}|{}",
            names(&p.graveyard),
            names(&q.hand),
            names(&q.graveyard),
            q.battlefield.len()
        );
    }
    Ok(())
}

fn cavern_payments(db: &Catalog) -> Result<(), String> {
    use forge_native::game::{Destination, cast_restriction::EntryChoice};
    let card = |name| parse_card(db.get(name).ok_or("missing Cavern trace card")?);
    for (mode, land, ty, basic, spell) in [
        (
            "colored",
            "Cavern of Souls",
            Some("Bear"),
            Some("Mountain"),
            "Grizzly Bears",
        ),
        (
            "generic",
            "Cavern of Souls",
            Some("Bear"),
            Some("Forest"),
            "Grizzly Bears",
        ),
        (
            "wrong",
            "Cavern of Souls",
            Some("Elf"),
            Some("Mountain"),
            "Grizzly Bears",
        ),
        (
            "fallback",
            "Cavern of Souls",
            Some("Elf"),
            Some("Forest"),
            "Grizzly Bears",
        ),
        (
            "colorless",
            "Cavern of Souls",
            Some("Bear"),
            Some("Forest"),
            "Grizzly Bears",
        ),
        (
            "float",
            "Cavern of Souls",
            Some("Sliver"),
            None,
            "Universal Automaton",
        ),
        (
            "territory",
            "Unclaimed Territory",
            Some("Bear"),
            Some("Mountain"),
            "Grizzly Bears",
        ),
        (
            "changeling",
            "Cavern of Souls",
            Some("Elf"),
            None,
            "Changeling Outcast",
        ),
        (
            "default",
            "Cavern of Souls",
            None,
            Some("Mountain"),
            "Grizzly Bears",
        ),
    ] {
        let (mut p, mut q) = (Player::default(), Player::default());
        for _ in 0..2 {
            q.put_in_play(card("Island")?);
        }
        if let Some(basic) = basic {
            p.put_in_play(card(basic)?);
        }
        p.hand.extend([card(land)?, card(spell)?]);
        q.hand.push(card("Counterspell")?);
        let mut g = Game::new([p, q]);
        g.phase = Phase::Main1;
        if let Some(ty) = ty {
            g.with_entry_choices(&[(One, EntryChoice::CreatureType(ty))], |g| g.play_land(0))?;
        } else {
            g.play_land(0)?;
        }
        let source = g.player(One).battlefield.last().ok_or("missing land")?;
        println!(
            "TRACE cavern-{mode}-choice|{}",
            source
                .chosen_creature_type()
                .ok_or("missing creature type")?
        );
        let id = source.id;
        match mode {
            "colorless" => g.activate_mana(One, id, Color::Colorless, None)?,
            "float" => {
                g.activate_mana(One, id, Color::White, None)?;
                g.move_from_battlefield(One, id, Destination::Hand)?;
            }
            _ => {}
        }
        let cast = g.cast_main(0, Target::None).is_ok();
        println!(
            "TRACE cavern-{mode}-cast|{cast}|{}|{}",
            g.stack_size(),
            g.player(One).mana_pool.len() + g.player(One).restricted_mana_pool.len()
        );
        if !cast {
            continue;
        }
        let id = g.top_spell_id().ok_or("missing creature spell")?;
        let counterable = g.spell_on_stack(id).unwrap().0.can_be_countered();
        g.cast_with_priority(Two, CastFrom::Hand(0), Target::Spell(id), 0)?;
        g.resolve_stack()?;
        println!(
            "TRACE cavern-{mode}-counter|{counterable}|{}|{}",
            names(&g.player(One).graveyard),
            g.player(One)
                .battlefield
                .iter()
                .any(|b| b.card.name == spell)
        );
    }
    Ok(())
}

fn collect_evidence(db: &Catalog) -> Result<(), String> {
    let card = |n| parse_card(db.get(n).ok_or("missing evidence card")?);
    for mode in [
        "decline",
        "collect",
        "counter",
        "copy",
        "empty",
        "insufficient",
        "land",
        "mixed",
    ] {
        let (mut p, mut q) = (Player::default(), Player::default());
        for _ in 0..5 {
            p.put_in_play(card("Swamp")?);
        }
        for _ in 0..2 {
            q.put_in_play(card("Island")?);
        }
        p.graveyard.extend([card("Island")?, card("Hill Giant")?]);
        if mode != "insufficient" {
            p.graveyard.push(card("Grizzly Bears")?);
        }
        p.hand.push(card("Deadly Cover-Up")?);
        p.put_in_play(card("Grizzly Bears")?);
        let matching = if mode == "mixed" {
            "Divination"
        } else {
            "Hill Giant"
        };
        if mode == "mixed" {
            q.graveyard.push(card(matching)?);
            q.put_in_play(card("Grizzly Bears")?);
        } else if mode == "land" {
            q.graveyard.push(card("Forest")?);
        } else if mode != "empty" {
            q.put_in_play(card("Hill Giant")?);
        }
        q.put_in_play(card("Darksteel Myr")?);
        for n in [matching, matching, "Forest"] {
            q.hand.push(card(n)?);
        }
        for n in [
            "Plains",
            "Plains",
            if mode == "land" { "Plains" } else { matching },
            "Plains",
            "Plains",
        ] {
            q.library.push(card(n)?);
        }
        let mut g = Game::with_starting_player([p, q], One);
        g.phase = Phase::Main1;
        let src = CastFrom::Hand(0);
        let can_pay = g.preferred_evidence(One, src).is_some();
        if mode == "decline" {
            g.cast_from(src, Target::None)?;
        } else {
            g.try_ai_cast(src, |_| Target::None)?;
        }
        for step in ["cast", "done"] {
            if step == "done" {
                if matches!(mode, "counter" | "copy") {
                    let target = Target::Spell(g.top_spell_id().unwrap());
                    g.add_card_to_zone(
                        Two,
                        forge_native::game::card_identity::PlayerZone::Hand,
                        card(if mode == "copy" {
                            "Twincast"
                        } else {
                            "Counterspell"
                        })?,
                    );
                    g.cast_hand_with_mana(Two, 3, target, 0, SpellMana::Printed)?;
                }
                g.resolve_stack()?;
            }
            let (p, q) = (g.player(One), g.player(Two));
            let mut creatures: Vec<_> = q
                .battlefield
                .iter()
                .filter(|b| b.power_toughness().is_some())
                .map(|b| b.card.name)
                .collect();
            creatures.sort_unstable();
            println!(
                "TRACE evidence-{mode}-{step}|{can_pay}|{}|{}|{}|{}|{}|{}|{}|{}",
                g.stack_size(),
                names(&p.exile),
                names(&p.graveyard),
                names(&q.graveyard),
                names(&q.exile),
                names(&q.hand),
                names(&q.library),
                creatures.join(",")
            );
        }
    }
    Ok(())
}

pub(super) fn restricted_mana(db: &Catalog) -> Result<(), String> {
    use forge_native::game::cast_restriction::EntryChoice;
    cavern_payments(db)?;
    let card = |name| parse_card(db.get(name).ok_or("missing restricted mana trace card")?);
    for spell in ["Eldrazi Skyspawner", "Darksteel Myr"] {
        let mut p = Player::default();
        p.put_in_play(card("Island")?);
        p.put_in_play(card("Eldrazi Temple")?);
        p.hand.push(card(spell)?);
        let mut game = Game::new([p, Player::default()]);
        game.phase = Phase::Main1;
        let cast = game.cast_main(0, Target::None).is_ok();
        let board = &game.player(One).battlefield;
        println!(
            "TRACE restricted-temple-{spell}|{cast}|{}|{}|{}",
            board[0].tapped,
            board[1].tapped,
            game.stack_size()
        );
    }
    for ty in ["Dragon", "Elf"] {
        let mut p = Player::default();
        p.put_in_play(card("Shivan Dragon")?);
        p.hand.push(card("Secluded Courtyard")?);
        let mut game = Game::new([p, Player::default()]);
        game.phase = Phase::Main1;
        game.with_entry_choices(&[(One, EntryChoice::CreatureType(ty))], |g| g.play_land(0))?;
        let id = game.player(One).battlefield[0].id;
        let paid = game.activate_self_pump(One, id).is_ok();
        game.resolve_stack()?;
        let board = &game.player(One).battlefield;
        println!(
            "TRACE restricted-pump-{ty}|{paid}|{}|{}",
            board[1].tapped,
            board[0].power_toughness().ok_or("missing Dragon stats")?.0
        );
    }
    for ty in ["Serpent", "Elf"] {
        let mut p = Player::default();
        p.hand
            .extend([card("Secluded Courtyard")?, card("Striped Riverwinder")?]);
        p.library.push(card("Island")?);
        let mut game = Game::new([p, Player::default()]);
        game.phase = Phase::Main1;
        game.with_entry_choices(&[(One, EntryChoice::CreatureType(ty))], |g| g.play_land(0))?;
        let paid = game.cycle(One, 0).is_ok();
        game.resolve_stack()?;
        let p = game.player(One);
        println!(
            "TRACE restricted-cycle-{ty}|{paid}|{}|{}|{}",
            p.battlefield[0].tapped,
            names(&p.hand),
            names(&p.graveyard)
        );
    }
    Ok(())
}

pub(super) fn run(db: &Catalog) -> Result<(), String> {
    collect_evidence(db)?;
    restricted_mana(db)?;
    deceit_payments(db)?;
    additional_costs(db)?;
    discard_unless_type(db)?;
    let card = |name| parse_card(db.get(name).ok_or("missing Dimir trace card")?);
    for land in [
        "Shipwreck Marsh",
        "Blackcleave Cliffs",
        "Prairie Stream",
        "Drowned Catacomb",
    ] {
        for n in 0..4 {
            let (mut p, mut q) = (Player::default(), Player::default());
            for _ in 0..4 {
                q.put_in_play(card("Island")?);
            }
            p.put_in_play(card("Grizzly Bears")?);
            for name in ["Forest", "Island", "Watery Grave"].into_iter().take(n) {
                p.put_in_play(card(name)?);
            }
            p.hand.push(card(land)?);
            let mut g = Game::new([p, q]);
            g.phase = Phase::Main1;
            g.play_land(0)?;
            println!(
                "TRACE dimir-land-{land}-{n}|{}",
                g.player(One).battlefield.last().unwrap().tapped
            );
        }
    }
    for other in [
        "none",
        "Island",
        "Swamp",
        "Watery Grave",
        "Shipwreck Marsh",
        "Urborg, Tomb of Yawgmoth",
        "Blood Moon",
    ] {
        let (mut p, mut q) = (Player::default(), Player::default());
        p.put_in_play(card("Gloomlake Verge")?);
        q.put_in_play(card("Exotic Orchard")?);
        if other != "none" {
            p.put_in_play(card(other)?);
        }
        let mut g = Game::new([p, q]);
        g.phase = Phase::Main1;
        g.check_state_effects();
        for step in 0..2 {
            if step == 1 && other != "none" {
                let id = g.player(One).battlefield[1].id;
                g.move_from_battlefield(One, id, forge_native::game::Destination::Hand)?;
            }
            let legal = |seat, color| {
                let id = g.player(seat).battlefield[0].id;
                g.clone().activate_mana(seat, id, color, None).is_ok()
            };
            println!(
                "TRACE dimir-verge-{other}-{step}|{}|{}|{}|{}|{}",
                legal(One, Color::Blue),
                legal(One, Color::Black),
                legal(One, Color::Red),
                legal(Two, Color::Blue),
                legal(Two, Color::Black)
            );
        }
    }
    for mode in [
        "mill",
        "mill-short",
        "shrink",
        "lost",
        "counter",
        "paid",
        "exile",
        "exile-empty-board",
        "exile-empty-yard",
    ] {
        let (mut p, mut q) = (Player::default(), Player::default());
        let counter = matches!(mode, "counter" | "paid");
        for name in ["Island", "Island", "Swamp", "Swamp"] {
            p.put_in_play(card(name)?);
        }
        if mode != "exile-empty-board" {
            q.put_in_play(card("Grizzly Bears")?);
        }
        if mode == "exile" {
            q.put_in_play(card("Air Elemental")?);
        }
        if mode != "exile-empty-yard" {
            q.graveyard.push(card("Plains")?);
        }
        let deck = ["Forest", "Island", "Swamp", "Mountain", "Plains"];
        p.library = deck
            .iter()
            .take(if mode == "mill-short" { 2 } else { 5 })
            .rev()
            .map(|name| card(name))
            .collect::<Result<_, _>>()?;
        p.hand.push(card(if mode.starts_with("exile") {
            "Strategic Betrayal"
        } else {
            "Theorix Charm"
        })?);
        if counter {
            for _ in 0..if mode == "paid" { 3 } else { 1 } {
                q.put_in_play(card("Mountain")?);
            }
            q.hand.push(card("Shock")?);
        }
        let mut g = Game::with_starting_player([p, q], if counter { Two } else { One });
        g.phase = Phase::Main1;
        if mode.starts_with("exile") {
            g.cast_from(CastFrom::Hand(0), Target::Player(Two))?;
        } else {
            let choice = if counter {
                g.cast_from(CastFrom::Hand(0), Target::Player(Two))?;
                ModeChoice::targeted(0, Target::Spell(g.top_spell_id().unwrap()))
            } else if mode.starts_with("mill") {
                ModeChoice {
                    index: 2,
                    targets: Vec::new(),
                }
            } else {
                ModeChoice::targeted(
                    1,
                    Target::Creature {
                        controller: Two,
                        id: g.player(Two).battlefield[0].id,
                    },
                )
            };
            g.cast_modal(One, CastFrom::Hand(0), &[choice])?;
            if mode == "lost" {
                let id = g.player(Two).battlefield[0].id;
                g.move_from_battlefield(Two, id, forge_native::game::Destination::Hand)?;
            }
        }
        state(mode, "cast", &g);
        g.resolve_stack()?;
        state(mode, "done", &g);
    }
    for mode in [
        "pay",
        "decline",
        "cost-dies",
        "lost-target",
        "countered",
        "melira",
        "solemnity",
        "doubling-season",
        "constrictor",
        "large",
    ] {
        let (mut p, mut q) = (Player::default(), Player::default());
        p.put_in_play(card("Swamp")?);
        let cost = match mode {
            "cost-dies" => "Llanowar Elves",
            "constrictor" => "Winding Constrictor",
            _ => "Grizzly Bears",
        };
        p.put_in_play(card(cost)?);
        if mode == "melira" {
            p.put_in_play(card("Melira, Sylvok Outcast")?);
        }
        if mode == "doubling-season" {
            p.put_in_play(card("Doubling Season")?);
        }
        if mode == "solemnity" {
            q.put_in_play(card("Solemnity")?);
        }
        q.put_in_play(card("Island")?);
        q.put_in_play(card("Island")?);
        q.put_in_play(card(if mode == "large" {
            "Hill Giant"
        } else {
            "Grizzly Bears"
        })?);
        p.hand.push(card("Requiting Hex")?);
        let mut g = Game::new([p, q]);
        g.phase = Phase::Main1;
        let id = g.player(One).battlefield[1].id;
        let victim = g.player(Two).battlefield.last().unwrap().id;
        let target = Target::Creature {
            controller: Two,
            id: victim,
        };
        let legal = g.clone().cast_from(CastFrom::Hand(0), target).is_ok();
        let can_pay = g
            .clone()
            .cast_blighting(
                One,
                CastFrom::Hand(0),
                Target::Creature {
                    controller: One,
                    id,
                },
                id,
            )
            .is_ok();
        println!("TRACE dimir-blight-{mode}-legal|{legal}|{can_pay}");
        if !legal {
            continue;
        }
        if can_pay && mode != "decline" {
            g.cast_blighting(One, CastFrom::Hand(0), target, id)?;
        } else {
            g.cast_from(CastFrom::Hand(0), target)?;
        }
        for step in 0..2 {
            if step == 1 {
                if mode == "lost-target" {
                    g.move_from_battlefield(Two, victim, forge_native::game::Destination::Hand)?;
                }
                if mode == "countered" {
                    let target = Target::Spell(g.top_spell_id().unwrap());
                    g.add_card_to_zone(
                        Two,
                        forge_native::game::card_identity::PlayerZone::Hand,
                        card("Counterspell")?,
                    );
                    g.cast_with_priority(Two, CastFrom::Hand(0), target, 0)?;
                }
                g.resolve_stack()?;
            }
            let p = g.player(One);
            let counters = p
                .battlefield
                .iter()
                .find(|b| b.id == id)
                .map_or(-1, |b| i32::from(b.minus_one_counters));
            let yard = |p: &Player| {
                let mut n: Vec<_> = p.graveyard.iter().map(|c| c.name).collect();
                n.sort_unstable();
                n.join(",")
            };
            println!(
                "TRACE dimir-blight-{mode}-{step}|{}|{}|{counters}|{}|{}",
                g.stack_size(),
                p.life,
                yard(p),
                yard(g.player(Two))
            );
        }
    }
    Ok(())
}
