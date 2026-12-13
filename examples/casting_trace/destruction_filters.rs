use forge_native::{
    catalog::Catalog,
    duel::parse_card,
    game::{
        Game, Phase, Player,
        Seat::{One, Two},
    },
};

pub(super) fn run(catalog: &Catalog) -> Result<(), String> {
    let parse = |name| {
        parse_card(catalog.get(name).ok_or_else(|| format!("missing {name}"))?)
            .map_err(|why| format!("{name}: {why}"))
    };
    let mut attacker = Player::default();
    let mut attackers = Vec::new();
    for line in include_str!("../../fixtures/destruction-subjects.tsv").lines() {
        let (name, state) = line.split_once('\t').ok_or("invalid card state")?;
        if state == "attack" {
            attackers.push(attacker.battlefield.len());
        }
        attacker.put_in_play(parse(name)?);
        let b = attacker.battlefield.last_mut().unwrap();
        b.summoning_sick = false;
        b.tapped = state == "tapped";
    }
    let mut defender = Player::default();
    defender.hand.push(parse("Murder")?);
    let mut game = Game::new([attacker, defender]);
    let source = game.player(Two).hand[0]
        .game_id
        .ok_or("missing source ID")?;
    for phase in ["main", "combat"] {
        if phase == "combat" {
            game.phase = Phase::Combat;
            game.declare_attackers(&attackers, |_| true)?;
        } else {
            game.phase = Phase::Main1;
        }
        for restriction in include_str!("../../fixtures/destruction-restrictions.txt").lines() {
            let mut legal = String::new();
            for body in &game.player(One).battlefield {
                let subject = body.card.game_id.ok_or("missing subject ID")?;
                let matches = restriction
                    .split(',')
                    .any(|r| game.card_is_valid(subject, r, Two, source));
                legal.push(if matches { '1' } else { '0' });
            }
            println!("TRACE destroy-filter-{phase}|{restriction}|{legal}");
        }
    }
    Ok(())
}
