use super::*;
use forge_native::game::{
    Phase, Seat, card_identity::PlayerZone, cauldron::GraveyardCard, depths::PermanentRef,
};
fn trace(mode: &str, step: &str, g: &Game, donors: &[GraveyardCard]) {
    let mut rows = Vec::new();
    for seat in [One, Two] {
        for b in g
            .player(seat)
            .battlefield
            .iter()
            .filter(|b| b.card.name == "Necrotic Ooze")
        {
            let (p, t) = b.power_toughness().unwrap();
            let abilities: Vec<_> = donors
                .iter()
                .map(|&d| {
                    let mut probe = g.clone();
                    if probe
                        .choose_graveyard_definition(
                            PermanentRef {
                                controller: seat,
                                id: b.id,
                            },
                            Some(d),
                        )
                        .is_err()
                    {
                        return "-".to_owned();
                    }
                    let host = probe
                        .player(seat)
                        .battlefield
                        .iter()
                        .find(|h| h.id == b.id)
                        .unwrap();
                    let a = host.card.self_pump.unwrap();
                    format!(
                        "{}/{}/{}/{}",
                        a.power,
                        a.toughness,
                        host.self_pump_activations(),
                        probe.can_pay_self_pump(seat, b.id)
                    )
                })
                .collect();
            rows.push(format!("{}/{p}/{t}/{}", seat == One, abilities.join(",")));
        }
    }
    rows.sort();
    println!(
        "TRACE ooze-{mode}-{step}|{}|{}",
        g.stack_size(),
        rows.join(";")
    );
}
pub(super) fn run(cat: &Catalog) -> Result<(), String> {
    let card = |name: &str| parse_card(cat.get(name).ok_or("missing ooze card")?);
    for mode in [
        "one",
        "opposing",
        "two",
        "different",
        "exiled",
        "reanimated",
        "stifled",
        "stolen",
        "clone",
        "next-turn",
    ] {
        let mut players = [Player::default(), Player::default()];
        for p in &mut players {
            for land in ["Bayou"; 8]
                .into_iter()
                .chain(["Volcanic Island"; 4])
                .chain(["Swamp"; 4])
            {
                p.put_in_play(card(land)?);
            }
            p.library = vec![card("Island")?; 4];
        }
        let mut g = Game::new(players);
        g.phase = Phase::Main1;
        let mut donors = Vec::new();
        let owner = if mode == "opposing" { Two } else { One };
        let visit = |g: &Game<'_>, seat: Seat, physical| GraveyardCard {
            owner: seat,
            id: g
                .player(seat)
                .graveyard
                .iter()
                .find(|card| card.game_id == Some(physical))
                .unwrap()
                .graveyard_id
                .unwrap(),
        };
        let original = g.add_card_to_zone(owner, PlayerZone::Graveyard, card("Basking Rootwalla")?);
        donors.push(visit(&g, owner, original));
        if matches!(mode, "two" | "different") {
            let second = g.add_card_to_zone(
                Two,
                PlayerZone::Graveyard,
                card(if mode == "different" {
                    "Blazing Rootwalla"
                } else {
                    "Basking Rootwalla"
                })?,
            );
            donors.push(visit(&g, Two, second));
        }
        g.add_card_to_zone(One, PlayerZone::Hand, card("Necrotic Ooze")?);
        g.cast_main(0, Target::None)?;
        g.resolve_top()?;
        let source = PermanentRef {
            controller: One,
            id: g.player(One).battlefield.last().unwrap().id,
        };
        trace(mode, "entered", &g, &donors);
        g.choose_graveyard_definition(source, Some(donors[0]))?;
        g.activate_self_pump(One, source.id)?;
        trace(mode, "activated", &g, &donors);
        if matches!(mode, "exiled" | "stifled") {
            let (name, target) = if mode == "stifled" {
                (
                    "Stifle",
                    Target::Ability(g.abilities_on_stack().next_back().unwrap().id),
                )
            } else {
                (
                    "Cremate",
                    Target::Graveyard {
                        owner,
                        first: donors[0].id,
                        second: None,
                    },
                )
            };
            g.add_card_to_zone(Two, PlayerZone::Hand, card(name)?);
            g.cast_with_priority(Two, CastFrom::Hand(0), target, 0)?;
            g.resolve_top()?;
            trace(mode, "response", &g, &donors);
        }
        g.resolve_stack()?;
        trace(mode, "resolved", &g, &donors);
        if donors.len() == 2 {
            g.choose_graveyard_definition(source, Some(donors[1]))?;
            g.activate_self_pump(One, source.id)?;
            g.resolve_top()?;
            trace(mode, "second", &g, &donors);
        }
        if mode == "stolen" {
            g.add_card_to_zone(Two, PlayerZone::Battlefield, card("Vedalken Orrery")?);
            g.add_card_to_zone(Two, PlayerZone::Hand, card("Act of Treason")?);
            g.cast_with_priority(
                Two,
                CastFrom::Hand(0),
                Target::Creature {
                    controller: One,
                    id: source.id,
                },
                0,
            )?;
            g.resolve_top()?;
            trace(mode, "changed", &g, &donors);
        }
        if mode == "clone" {
            g.add_card_to_zone(One, PlayerZone::Hand, card("Clone")?);
            g.cast_main(0, Target::None)?;
            g.resolve_clone(Some(source))?;
            trace(mode, "copied", &g, &donors);
        }
        if mode == "next-turn" {
            g.phase = Phase::End;
            g.advance()?;
            while g.phase != Phase::Main1 {
                g.advance()?;
            }
            trace(mode, "next", &g, &donors);
        }
        if mode == "reanimated" {
            g.add_card_to_zone(One, PlayerZone::Hand, card("Reanimate")?);
            g.cast_main(
                0,
                Target::Graveyard {
                    owner,
                    first: donors[0].id,
                    second: None,
                },
            )?;
            g.resolve_top()?;
            trace(mode, "left", &g, &donors);
            let root = g.player(One).battlefield.last().unwrap().id;
            g.add_card_to_zone(One, PlayerZone::Hand, card("Murder")?);
            g.cast_main(
                0,
                Target::Creature {
                    controller: One,
                    id: root,
                },
            )?;
            g.resolve_top()?;
            donors[0] = visit(&g, owner, original);
            trace(mode, "returned", &g, &donors);
        }
    }
    Ok(())
}
