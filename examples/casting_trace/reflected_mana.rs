use super::*;
use forge_native::{
    game::{Destination, Seat},
    mana::Color,
};

fn state(mode: &str, step: &str, game: &Game, source: u64) {
    let symbols: String = [
        Color::White,
        Color::Blue,
        Color::Black,
        Color::Red,
        Color::Green,
        Color::Colorless,
    ]
    .into_iter()
    .zip("WUBRGC".chars())
    .filter_map(|(color, symbol)| {
        let mut probe = game.clone();
        probe.activate_mana(Two, source, color, None).ok()?;
        assert_eq!(probe.player(Two).mana_pool.as_slice(), &[1 << color as u8]);
        Some(symbol)
    })
    .collect();
    println!("TRACE reflected-{mode}-{step}|{symbols}");
}

pub(super) fn run(db: &Catalog) -> Result<(), String> {
    let card = |n: &str| parse_card(db.get(n).ok_or("missing reflected mana fixture")?);
    for line in include_str!("../../fixtures/reflected-mana.tsv").lines() {
        let fields: [&str; 5] = line
            .split('\t')
            .collect::<Vec<_>>()
            .try_into()
            .map_err(|_| "invalid mana fixture")?;
        let [mode, host, leader, mine, theirs] = fields;
        let (mut me, mut foe) = (Player::default(), Player::default());
        me.put_in_play(card(host)?);
        let id = me.battlefield[0].id;
        let mut others: Vec<(Seat, u64)> = Vec::new();
        for (seat, p, names) in [(Two, &mut me, mine), (One, &mut foe, theirs)] {
            if names != "-" {
                for n in names.split(';') {
                    p.put_in_play(card(n)?);
                    others.push((seat, p.battlefield.last().unwrap().id));
                }
            }
        }
        let mut g = if leader == "-" {
            Game::new([foe, me])
        } else {
            Game::commander_game(
                [foe, me],
                [vec![card("Isamaru, Hound of Konda")?], vec![card(leader)?]],
            )?
        };
        state(mode, "board", &g, id);
        for (i, (seat, other)) in others.into_iter().enumerate() {
            g.move_from_battlefield(seat, other, Destination::Hand)?;
            state(mode, &format!("remove-{i}"), &g, id);
        }
    }
    Ok(())
}
