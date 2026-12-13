use super::{Catalog, Game, One, Player, Target, Two, parse_card};
use forge_native::game::{CastFrom, Phase};

fn library(p: &Player) -> String {
    let names = p
        .library
        .iter()
        .rev()
        .map(|c| c.name)
        .collect::<Vec<_>>()
        .join(",");
    let hidden = p.exile.iter().filter(|c| c.face_down).count();
    format!("{names}/{hidden}/{}", p.exile.len() - hidden)
}

fn state(mode: &str, step: &str, g: &Game) {
    let p = g.player(One);
    let q = g.player(Two);
    let board = p
        .battlefield
        .iter()
        .filter_map(|b| {
            let (power, toughness) = b.power_toughness()?;
            Some(format!(
                "{}/{power}/{toughness}/{}/{}",
                b.card.name,
                b.card.has_type("Demon"),
                b.card.has_type("Hero")
            ))
        })
        .collect::<Vec<_>>()
        .join(",");
    let yard = q
        .graveyard
        .iter()
        .filter(|c| c.name == "Doomsday Excruciator")
        .count();
    println!(
        "TRACE library-cut-{mode}-{step}|{}|{}|{}|{yard}|{board}",
        g.stack_size(),
        library(p),
        library(q)
    );
}

pub(super) fn run(catalog: &Catalog) -> Result<(), String> {
    let card = |n: &str| parse_card(catalog.get(n).ok_or_else(|| format!("missing {n}"))?);
    for mode in ["cast", "stifled", "short", "copy", "reanimated"] {
        let mut p = Player::default();
        let mut q = Player::default();
        for _ in 0..6 {
            p.put_in_play(card("Swamp")?);
        }
        p.put_in_play(card("Island")?);
        q.put_in_play(card("Island")?);
        q.hand.push(card("Stifle")?);
        let top = [
            "Plains",
            "Island",
            "Swamp",
            "Mountain",
            "Forest",
            "Grizzly Bears",
            "Forest",
            "Island",
            "Mountain",
        ];
        for (seat, side) in [(One, &mut p), (Two, &mut q)] {
            let count = if seat == Two && mode == "short" {
                3
            } else {
                top.len()
            };
            for name in top[..count].iter().rev() {
                side.library.push(card(name)?);
            }
        }
        q.graveyard.push(card("Doomsday Excruciator")?);
        let spell = match mode {
            "copy" => "Superior Spider-Man",
            "reanimated" => "Reanimate",
            _ => "Doomsday Excruciator",
        };
        p.hand.push(card(spell)?);
        let mut g = Game::new([p, q]);
        g.phase = Phase::Main2;
        let target = if mode == "reanimated" {
            Target::Graveyard {
                owner: Two,
                first: g.player(Two).graveyard[0].graveyard_id.unwrap(),
                second: None,
            }
        } else {
            Target::None
        };
        g.cast_main(0, target)?;
        g.resolve_top()?;
        state(mode, "entered", &g);
        if mode == "stifled" {
            let trigger = g.abilities_on_stack().last().unwrap().id;
            g.cast_with_priority(Two, CastFrom::Hand(0), Target::Ability(trigger), 0)?;
        }
        if g.stack_size() > 0 {
            g.resolve_top()?;
        }
        state(mode, "first", &g);
        g.resolve_stack()?;
        state(mode, "settled", &g);
        g.phase = Phase::End;
        g.advance()?;
        if g.active == Two {
            g.phase = Phase::End;
            g.advance()?;
        }
        assert_eq!(g.active, One);
        assert_eq!(g.stack_size(), 1);
        state(mode, "upkeep", &g);
        g.resolve_stack()?;
        state(mode, "drawn", &g);
    }
    cut_plan(catalog)?;
    bringer(catalog)?;
    cryomancer(catalog)
}

fn cut_plan(catalog: &Catalog) -> Result<(), String> {
    use forge_native::{
        deck::Printed,
        deck_plan::{DeckPlan, Setting},
        game::Card,
    };
    let printed = |name: &str| -> Result<Card<'_>, String> {
        let script = catalog.get(name).ok_or_else(|| format!("missing {name}"))?;
        let p = Printed::read(script)?;
        Ok(Card {
            types: p.types,
            script,
            colors: p.front_colors()?,
            ..Card::plain(p.name)
        })
    };
    let mut p = Player::default();
    let mut q = Player::default();
    let (_, deck) = include_str!("../../fixtures/decks/dimir_excruciator.dck")
        .split_once("[main]\n")
        .unwrap();
    for line in deck.lines() {
        let (n, name) = line.split_once(' ').ok_or("missing fixture quantity")?;
        p.library.extend(std::iter::repeat_n(
            printed(name)?,
            n.parse::<usize>().map_err(|_| "invalid fixture quantity")?,
        ));
    }
    q.library.extend(std::iter::repeat_n(printed("Island")?, 9));
    p.deck_plan = DeckPlan::read(p.library.iter(), Setting::Auto);
    p.graveyard.extend([
        printed("Doomsday Excruciator")?,
        printed("Seasoned Cryomancer")?,
    ]);
    p.hand.push(printed("Superior Spider-Man")?);
    for step in ["unsafe", "ready", "six", "three", "one", "empty"] {
        match step {
            "ready" => p.put_in_play(parse_card(catalog.get("Restless Reef").unwrap())?),
            "six" => {
                p.library.truncate(6);
                q.library.truncate(6);
            }
            "three" => q.library.truncate(3),
            "one" => p.library.truncate(1),
            "empty" => q.library.clear(),
            _ => {}
        }
        let g = Game::new([p.clone(), q.clone()]);
        let choice = p
            .library_cut_clone_choice(p.graveyard.iter())
            .ok_or("missing graveyard choice")?
            .name;
        println!(
            "TRACE library-cut-plan-{step}|{}|{}|{choice}|{}",
            p.library_cut_safe(),
            g.combo_progress(One),
            g.library_cut_problem(One, &p.hand[0]).unwrap_or("ok")
        );
    }
    Ok(())
}

fn bringer(catalog: &Catalog) -> Result<(), String> {
    let c = |name: &str| parse_card(catalog.get(name).ok_or_else(|| format!("missing {name}"))?);
    let mut p = Player::default();
    let mut q = Player::default();
    for _ in 0..8 {
        p.put_in_play(c("Swamp")?);
    }
    p.put_in_play(c("Darksteel Myr")?);
    q.put_in_play(c("White Knight")?);
    p.graveyard.push(c("Grizzly Bears")?);
    q.graveyard.push(c("Doomsday Excruciator")?);
    q.library.extend(std::iter::repeat_n(c("Swamp")?, 9));
    p.hand.push(c("Bringer of the Last Gift")?);
    let mut g = Game::new([p, q]);
    g.phase = Phase::Main2;
    g.cast_main(0, Target::None)?;
    for step in ["entry", "return"] {
        g.resolve_top()?;
        let zones = [One, Two]
            .map(|s| {
                let p = g.player(s);
                let mut board = p
                    .battlefield
                    .iter()
                    .filter(|b| b.power_toughness().is_some())
                    .map(|b| b.card.name)
                    .collect::<Vec<_>>();
                board.sort();
                format!("{}/{}", board.join(","), super::names(&p.graveyard))
            })
            .join("|");
        println!(
            "TRACE library-cut-bringer-{step}|{}|{zones}|{}",
            g.stack_size(),
            g.player(Two).library.len()
        );
    }
    Ok(())
}
fn cryo_state(mode: &str, step: &str, g: &Game) {
    let p = g.player(One);
    let host = g
        .player(Two)
        .battlefield
        .iter()
        .find(|b| b.card.name == "Shivan Dragon")
        .unwrap();
    println!(
        "TRACE cryomancer-{mode}-{step}|{}|{}|{}|{}|{}",
        g.stack_size(),
        p.hand.len(),
        super::names(&p.graveyard),
        host.tapped,
        host.stun_counters
    );
}
fn cryomancer(catalog: &Catalog) -> Result<(), String> {
    let c = |name: &str| parse_card(catalog.get(name).ok_or_else(|| format!("missing {name}"))?);
    for mode in ["land", "nonland", "double", "prevent", "stifle"] {
        let mut p = Player::default();
        let mut q = Player::default();
        for _ in 0..5 {
            p.put_in_play(c("Island")?);
        }
        q.put_in_play(c("Island")?);
        if mode == "double" {
            q.put_in_play(c("Doubling Season")?);
        }
        if mode == "prevent" {
            q.put_in_play(c("Solemnity")?);
        }
        q.put_in_play(c("Shivan Dragon")?);
        q.hand.push(c("Stifle")?);
        p.library.push(c("Mountain")?);
        p.library.push(c(if mode == "land" {
            "Forest"
        } else {
            "Lightning Bolt"
        })?);
        p.hand.push(c("Seasoned Cryomancer")?);
        let mut g = Game::new([p, q]);
        g.phase = Phase::Main2;
        g.cast_main(0, Target::None)?;
        g.resolve_top()?;
        cryo_state(mode, "entry", &g);
        g.resolve_top()?;
        cryo_state(mode, "discarded", &g);
        if mode == "stifle" {
            let trigger = g.abilities_on_stack().last().unwrap().id;
            g.cast_with_priority(Two, CastFrom::Hand(0), Target::Ability(trigger), 0)?;
        }
        g.resolve_stack()?;
        cryo_state(mode, "settled", &g);
        g.phase = Phase::End;
        g.advance()?;
        assert_eq!(g.active, Two);
        cryo_state(mode, "untap", &g);
    }
    for counter in [false, true] {
        let mut p = Player::default();
        let mut q = Player::default();
        for _ in 0..5 {
            p.put_in_play(c("Island")?);
        }
        q.put_in_play(c("Island")?);
        q.hand.push(c("Stifle")?);
        p.graveyard.push(c("Seasoned Cryomancer")?);
        p.library.extend([c("Forest")?, c("Forest")?]);
        let mut g = Game::with_starting_player([p, q], Two);
        g.phase = Phase::Main2;
        g.activate_graveyard_ability(One, g.player(One).graveyard[0].graveyard_id.unwrap())?;
        if counter {
            let ability = g.abilities_on_stack().last().unwrap().id;
            g.cast_with_priority(Two, CastFrom::Hand(0), Target::Ability(ability), 0)?;
        }
        g.resolve_stack()?;
        println!(
            "TRACE cryomancer-grave-{counter}|{}|{}",
            g.player(One).hand.len(),
            g.player(One).exile.len()
        );
    }
    Ok(())
}
