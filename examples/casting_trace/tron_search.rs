use super::*;
use forge_native::game::Phase;

pub(super) fn run(db: &Catalog) -> Result<(), String> {
    let parse = |name| parse_card(db.get(name).ok_or("missing Tron trace card")?);
    let lands = ["Urza's Mine", "Urza's Power Plant", "Urza's Tower"];
    for mode in [
        "colorless",
        "colored-only",
        "land",
        "no-land",
        "missing-mine",
        "missing-plant",
        "missing-tower",
    ] {
        let mut p = Player::default();
        for _ in 0..2 {
            p.put_in_play(parse("Forest")?);
        }
        let missing = match mode {
            "missing-mine" => Some(0),
            "missing-plant" => Some(1),
            "missing-tower" => Some(2),
            _ => None,
        };
        if let Some(i) = missing {
            for (j, name) in lands.iter().enumerate() {
                if i != j {
                    p.put_in_play(parse(name)?);
                }
            }
        }
        let library: &[&str] = match mode {
            "colorless" => &[
                "Shock",
                "Grizzly Bears",
                "Wurmcoil Engine",
                "Lightning Bolt",
                "Cancel",
                "Forest",
            ],
            "colored-only" => &[
                "Shock",
                "Grizzly Bears",
                "Llanowar Elves",
                "Lightning Bolt",
                "Cancel",
                "Mountain",
            ],
            "land" => &["Shock", "Forest", "Grizzly Bears"],
            "no-land" => &["Shock", "Grizzly Bears"],
            _ => &lands,
        };
        p.library = library
            .iter()
            .rev()
            .map(|name| parse(name))
            .collect::<Result<_, _>>()?;
        p.hand.push(parse(if mode.starts_with("color") {
            "Ancient Stirrings"
        } else {
            "Sylvan Scrying"
        })?);
        let mut g = Game::new([p, Player::default()]);
        g.phase = Phase::Main1;
        g.cast_from(CastFrom::Hand(0), Target::None)?;
        g.resolve_stack()?;
        let p = g.player(One);
        let names = |cards: &[Card]| {
            let mut list = cards.iter().map(|c| c.name).collect::<Vec<_>>();
            list.sort_unstable();
            list.join(",")
        };
        println!(
            "TRACE tron-search-{mode}|{}|{}|{}",
            names(&p.hand),
            names(&p.library),
            names(&p.graveyard)
        );
    }
    Ok(())
}
