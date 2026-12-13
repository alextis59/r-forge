use forge_native::{
    catalog::Catalog,
    duel::parse_card,
    game::{
        CastFrom, Game, Phase, Player,
        Seat::{One, Two},
        Target,
        card_identity::PlayerZone,
    },
};

pub fn run(catalog: &Catalog) -> Result<(), String> {
    let card = |name| {
        parse_card(catalog.get(name).ok_or_else(|| format!("missing {name}"))?)
            .map_err(|why| format!("{name}: {why}"))
    };
    let names = [
        "Grizzly Bears",
        "Serra Angel",
        "River Boa",
        "Black Knight",
        "Juggernaut",
        "Forest",
        "Jace Beleren",
        "Underworld Dreams",
        "Sol Ring",
        "Isamaru, Hound of Konda",
    ];
    for line in include_str!("../../fixtures/destruction-spells.tsv").lines() {
        let fields: Vec<_> = line.split('\t').collect();
        let [mode, spell, victim] = fields[..] else {
            return Err("invalid destruction fixture".into());
        };
        let mut caster = Player::default();
        for name in ["Plains", "Forest", "Swamp"] {
            for _ in 0..4 {
                caster.put_in_play(card(name)?);
            }
        }
        let mut opponent = Player::default();
        for name in names {
            opponent.put_in_play(card(name)?);
        }
        opponent.battlefield[1].tapped = true;
        if matches!(mode, "tap" | "untap") {
            opponent.put_in_play(card("Puppet Strings")?);
            opponent.put_in_play(card("Island")?);
        }
        let mut game = Game::new([caster, opponent]);
        game.phase = Phase::Main2;
        game.add_card_to_zone(One, PlayerZone::Hand, card(spell)?);
        let mut legal = String::new();
        let mut target = None;
        for b in &game.player(Two).battlefield[..names.len()] {
            let at = Target::Creature {
                controller: Two,
                id: b.id,
            };
            let allowed = game.clone().cast_from(CastFrom::Hand(0), at).is_ok();
            legal.push(if allowed { '1' } else { '0' });
            if b.card.name == victim {
                target = Some((b.id, at));
            }
        }
        let (id, at) = target.ok_or("missing destruction target")?;
        game.cast_from(CastFrom::Hand(0), at)
            .map_err(|e| format!("{mode}: {e}"))?;
        match mode {
            "untap" | "tap" => {
                use forge_native::game::{
                    board_ability::{Play, Targets},
                    depths::PermanentRef,
                };
                let strings = game
                    .player(Two)
                    .battlefield
                    .iter()
                    .find(|b| b.card.name == "Puppet Strings")
                    .ok_or("missing Puppet Strings")?;
                game.activate_board_ability(Play {
                    source: PermanentRef {
                        controller: Two,
                        id: strings.id,
                    },
                    ability: 0,
                    targets: Targets::One(PermanentRef {
                        controller: Two,
                        id,
                    }),
                })?;
                game.resolve_top_tap_or_untap(mode == "tap")?;
            }
            "grow" => {
                game.add_card_to_zone(Two, PlayerZone::Hand, card("Giant Growth")?);
                game.cast_with_priority(Two, CastFrom::Hand(0), at, 0)?;
            }
            "regenerate" | "no-regen" => game.activate_regeneration(Two, id)?,
            _ => {}
        }
        game.resolve_stack()?;
        let p = game.player(Two);
        let zone = if let Some(b) = p.battlefield.iter().find(|b| b.id == id) {
            if b.tapped { "tapped" } else { "untapped" }
        } else if p.graveyard.iter().any(|c| c.name == victim) {
            "graveyard"
        } else {
            "missing"
        };
        println!(
            "TRACE destroy-spell-{mode}|{legal}|{zone}|{}",
            game.stack_size()
        );
    }
    Ok(())
}
