use forge_native::{
    catalog::Catalog,
    duel::parse_card,
    game::{
        Game, Player,
        Seat::One,
        card_identity::PlayerZone::{Battlefield, Hand},
    },
};

pub fn run(catalog: &Catalog, mut row: impl FnMut(usize, &str, &str, &str)) -> Result<(), String> {
    let mut game = Game::new([Player::default(), Player::default()]);
    let mut subjects = Vec::new();
    for (name, zone) in [
        ("Grizzly Bears", Battlefield),
        ("Serra Angel", Battlefield),
        ("Forest", Battlefield),
        ("Jace Beleren", Battlefield),
        ("Grizzly Bears", Hand),
    ] {
        let card = parse_card(catalog.get(name).ok_or_else(|| format!("missing {name}"))?)?;
        subjects.push(game.add_card_to_zone(One, zone, card));
    }
    for round in 0..3 {
        if round == 2 {
            let bears = subjects[0];
            for index in 0..9000 {
                let restriction = format!("NotAType{index}.Green");
                if game.card_is_valid(bears, &restriction, One, bears) {
                    return Err(format!("unexpected matching restriction {restriction}"));
                }
            }
        }
        for line in include_str!("../../fixtures/card-validity.tsv").lines() {
            let (restriction, expected) =
                line.split_once('\t').ok_or("missing Java validity row")?;
            let actual: String = subjects
                .iter()
                .map(|&id| {
                    if game.card_is_valid(id, restriction, One, id) {
                        '1'
                    } else {
                        '0'
                    }
                })
                .collect();
            row(round, restriction, &actual, expected);
        }
    }
    Ok(())
}
