use forge_native::{
    catalog::Catalog,
    duel::parse_card,
    game::{
        CastFrom, Destination, Game, Phase, Player,
        Seat::{One, Two},
        Target,
        card_identity::PlayerZone,
    },
};

pub fn run(catalog: &Catalog) -> Result<(), String> {
    let card = |name| parse_card(catalog.get(name).ok_or_else(|| format!("missing {name}"))?);
    for line in include_str!("../../fixtures/entry-library-tutors.tsv").lines() {
        let fields: Vec<_> = line.split('\t').collect();
        let [mode, host, mana, count, names] = fields[..] else {
            return Err("invalid tutor fixture".into());
        };
        let mut g = Game::new([Player::default(), Player::default()]);
        g.phase = Phase::Main2;
        for _ in 0..count.parse().map_err(|_| "invalid mana count")? {
            g.add_card_to_zone(One, PlayerZone::Battlefield, card(mana)?);
        }
        g.add_card_to_zone(Two, PlayerZone::Battlefield, card("Island")?);
        for name in names.split(';') {
            g.add_card_to_zone(One, PlayerZone::Library, card(name)?);
        }
        g.add_card_to_zone(One, PlayerZone::Hand, card(host)?);
        g.cast_from(CastFrom::Hand(0), Target::None)?;
        g.resolve_top()?;
        let pending = g.stack_size();
        if mode == "stifle" {
            let ability = g
                .abilities_on_stack()
                .last()
                .ok_or("missing tutor trigger")?
                .id;
            g.add_card_to_zone(Two, PlayerZone::Hand, card("Stifle")?);
            g.cast_with_priority(Two, CastFrom::Hand(0), Target::Ability(ability), 0)?;
        } else if mode == "source-left" {
            let b = g
                .player(One)
                .battlefield
                .iter()
                .find(|b| b.card.name == host)
                .ok_or("missing tutor")?;
            g.move_from_battlefield(One, b.id, Destination::Hand)?;
        }
        g.resolve_stack()?;
        let p = g.player(One);
        println!(
            "TRACE tutor-entry-{mode}|{pending}|{}|{}|{}|{}",
            g.stack_size(),
            p.library.last().ok_or("missing top card")?.name,
            p.library.len(),
            p.hand.len()
        );
    }
    Ok(())
}
