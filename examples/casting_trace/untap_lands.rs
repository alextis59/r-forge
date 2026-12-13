use super::*;
use forge_native::game::{
    Destination, Phase,
    board_ability::{Play, Targets},
    card_identity::PlayerZone,
    depths::PermanentRef,
};
fn trace(mode: &str, step: &str, g: &Game) {
    let p = g.player(One);
    println!(
        "TRACE untap-lands-{mode}-{step}|{}|{}|{}|{}",
        g.stack_size(),
        p.battlefield
            .iter()
            .filter(|b| b.card.is_land() && b.tapped)
            .count(),
        p.battlefield
            .iter()
            .filter(|b| b.card.has_type("Creature"))
            .count(),
        p.hand.len()
    );
}
pub(super) fn run(db: &Catalog) -> Result<(), String> {
    let card = |n: &str| parse_card(db.get(n).ok_or("missing untap trace card")?);
    for mode in ["drake", "whale", "return", "remove", "stifle"] {
        let name = match mode {
            "drake" => "Peregrine Drake",
            "whale" => "Great Whale",
            _ => "Palinchron",
        };
        let (mut p, mut q) = (Player::default(), Player::default());
        for _ in 0..8 {
            p.put_in_play(card("Island")?);
        }
        q.put_in_play(card("Island")?);
        p.hand.push(card(name)?);
        let mut g = Game::new([p, q]);
        g.phase = Phase::Main1;
        g.cast_main(0, Target::None)?;
        trace(mode, "paid", &g);
        g.resolve_top()?;
        trace(mode, "entered", &g);
        let source = PermanentRef {
            controller: One,
            id: g.player(One).battlefield.last().unwrap().id,
        };
        if mode == "remove" {
            g.move_from_battlefield(One, source.id, Destination::Hand)?;
        }
        if mode == "stifle" {
            let top = g.abilities_on_stack().last().unwrap().id;
            g.add_card_to_zone(Two, PlayerZone::Hand, card("Stifle")?);
            g.cast_with_priority(Two, CastFrom::Hand(0), Target::Ability(top), 0)?;
        }
        g.resolve_stack()?;
        trace(mode, "resolved", &g);
        if mode == "return" {
            let play = Play {
                source,
                ability: 0,
                targets: Targets::All,
            };
            g.activate_board_ability(play)?;
            g.activate_board_ability(play)?;
            trace(mode, "twice", &g);
            g.resolve_stack()?;
            trace(mode, "in-hand", &g);
        }
    }
    Ok(())
}
