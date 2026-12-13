use forge_native::{
    catalog::Catalog,
    duel::parse_card,
    game::{
        Card, CastFrom, Destination, Game, Phase, Player, Seat,
        Seat::{One, Two},
        Target,
        card_identity::PlayerZone,
    },
};

fn state(mode: &str, step: &str, game: &Game) {
    fn describe(c: &Card, tapped: Option<bool>) -> String {
        let face = match tapped {
            None => "",
            Some(false) => "/U",
            Some(true) => "/T",
        };
        format!("{}/{}{face}", c.name, c.perpetual.grants().len())
    }
    let p = game.player(Two);
    let mut hand: Vec<_> = p
        .hand
        .iter()
        .filter(|c| c.name != "Island")
        .map(|c| describe(c, None))
        .collect();
    let mut board: Vec<_> = p
        .battlefield
        .iter()
        .filter(|b| b.card.name != "Island")
        .map(|b| describe(&b.card, Some(b.tapped)))
        .collect();
    hand.sort();
    board.sort();
    println!(
        "TRACE perpetual-{mode}-{step}|{}|{}|{}",
        game.stack_size(),
        hand.join(","),
        board.join(",")
    );
}

pub(super) fn run<'a>(db: &'a Catalog) -> Result<(), String> {
    let card = |n: &str| parse_card(db.get(n).ok_or_else(|| format!("missing {n}"))?);
    let cast = |g: &mut Game<'a>, seat: Seat, name: &str, target: Target| -> Result<(), String> {
        let i = g.player(seat).hand.len();
        g.add_card_to_zone(seat, PlayerZone::Hand, card(name)?);
        g.cast_with_priority(seat, CastFrom::Hand(i), target, 0)?;
        Ok(())
    };
    for mode in [
        "mixed",
        "creatures",
        "basic",
        "nonbasic",
        "empty",
        "stifle",
        "source-left",
        "departed",
        "twice",
        "clone",
        "marked-clone",
    ] {
        let (mut p, mut q) = (Player::default(), Player::default());
        for _ in 0..4 {
            p.put_in_play(card("Plains")?);
        }
        for _ in 0..5 {
            q.put_in_play(card("Island")?);
        }
        let options: &[&str] = match mode {
            "departed" => &["Forest", "Wind Strider"],
            "creatures" => &["Raging Goblin", "Hill Giant"],
            "basic" => &["Swamp", "Swamp", "Forest"],
            "nonbasic" => &["Forest", "Wasteland"],
            "empty" => &[],
            "marked-clone" => &["Clone"],
            _ => &["Forest", "Runeclaw Bear"],
        };
        for &name in options {
            q.hand.push(card(name)?);
        }
        q.hand.push(card("Shock")?);
        let mut g = Game::new([p, q]);
        g.phase = Phase::Main1;
        cast(&mut g, One, "Boareskyr Tollkeeper", Target::None)?;
        g.resolve_top()?;
        state(mode, "entry", &g);
        match mode {
            "stifle" => {
                let t = g
                    .stack_targets()
                    .next_back()
                    .ok_or("missing Tollkeeper trigger")?
                    .1;
                cast(&mut g, Two, "Stifle", t)?;
            }
            "source-left" | "clone" | "marked-clone" => {
                let id = g.player(One).battlefield.last().unwrap().id;
                g.move_from_battlefield(One, id, Destination::Hand)?;
                if mode == "marked-clone" {
                    g.add_card_to_zone(Two, PlayerZone::Battlefield, card("Runeclaw Bear")?);
                }
            }
            "departed" => {
                let i = g
                    .player(Two)
                    .hand
                    .iter()
                    .position(|c| c.name == "Wind Strider")
                    .unwrap();
                g.cast_with_priority(Two, CastFrom::Hand(i), Target::None, 0)?;
            }
            _ => {}
        }
        g.resolve_stack()?;
        state(mode, "choice", &g);
        if mode == "twice" {
            cast(&mut g, One, "Boareskyr Tollkeeper", Target::None)?;
            g.resolve_stack()?;
            state(mode, "second", &g);
        }
        let Some(i) = g
            .player(Two)
            .hand
            .iter()
            .position(|c| c.perpetual.enters_tapped())
        else {
            continue;
        };
        let identity = g.player(Two).hand[i].game_id;
        g.put_from_hand_onto_battlefield(Two, i)?;
        let entered = g
            .player(Two)
            .battlefield
            .iter()
            .find(|b| b.card.game_id == identity)
            .unwrap()
            .id;
        state(mode, "battlefield", &g);
        if mode == "clone" {
            g.active = Two;
            cast(&mut g, Two, "Clone", Target::None)?;
            g.resolve_stack()?;
            state(mode, "copied", &g);
        }
        g.move_from_battlefield(Two, entered, Destination::Hand)?;
        state(mode, "bounced", &g);
        let i = g
            .player(Two)
            .hand
            .iter()
            .position(|c| c.game_id == identity)
            .unwrap();
        g.put_from_hand_onto_battlefield(Two, i)?;
        state(mode, "returned", &g);
    }
    Ok(())
}
