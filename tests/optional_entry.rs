use forge_native::{
    catalog::Catalog,
    duel::parse_card,
    game::{
        Card, Destination, Game, Phase, Player, Seat,
        Seat::{One, Two},
        Target,
        card_identity::PlayerZone,
        depths::PermanentRef,
    },
};
use std::sync::OnceLock;

fn card(name: &str) -> Card<'static> {
    static CATALOG: OnceLock<Catalog> = OnceLock::new();
    parse_card(
        CATALOG
            .get_or_init(|| Catalog::installed().unwrap())
            .get(name)
            .unwrap(),
    )
    .unwrap_or_else(|error| panic!("{name}: {error}"))
}

fn player(names: &[&str]) -> Player<'static> {
    let mut player = Player::default();
    player.library = vec![card("Forest"); 4];
    for &name in names {
        player.put_in_play(card(name));
    }
    player
}

fn permanent(g: &Game, seat: Seat, name: &str) -> PermanentRef {
    let body = g
        .player(seat)
        .battlefield
        .iter()
        .find(|b| b.card.name == name);
    PermanentRef {
        controller: seat,
        id: body.unwrap().id,
    }
}

fn enter(game: &mut Game<'static>, seat: Seat, name: &str) {
    let index = game.player(seat).hand.len();
    game.add_card_to_zone(seat, PlayerZone::Hand, card(name));
    game.put_from_hand_onto_battlefield(seat, index).unwrap();
}

fn trace(game: &Game, scenario: &str, step: &str) {
    let summary = |seat| {
        let player = game.player(seat);
        let mut board = player
            .battlefield
            .iter()
            .map(|b| {
                let power = b
                    .power_toughness()
                    .map_or_else(|| "-".into(), |(p, t)| format!("{p}/{t}"));
                format!(
                    "{}={}:{}",
                    b.card.name,
                    if b.tapped { "T" } else { "U" },
                    power
                )
            })
            .collect::<Vec<_>>();
        board.sort_unstable();
        format!(
            "{}|{}|{}|{}|{}",
            player.life,
            board.join(","),
            player.hand.len(),
            player.graveyard.len(),
            player.exile.len()
        )
    };
    println!(
        "TRACE optional-entry|{scenario}|{step}|{}|{}|{}",
        game.stack_size(),
        summary(One),
        summary(Two)
    );
}

#[test]
fn targeted_and_untargeted_entry_choices_match_forge() {
    for (scenario, resident, entrant, victim, accept) in [
        ("destroy", None, "Reclamation Sage", "Bonesplitter", true),
        (
            "decline-destroy",
            None,
            "Acid Web Spider",
            "Bonesplitter",
            false,
        ),
        ("no-target", None, "Acid Web Spider", "Grizzly Bears", true),
        (
            "destroy-on-other-entry",
            Some("Aura Shards"),
            "Llanowar Elves",
            "Bonesplitter",
            true,
        ),
        ("bounce", None, "Angler Drake", "Grizzly Bears", true),
        (
            "target-reenters",
            None,
            "Angler Drake",
            "Grizzly Bears",
            true,
        ),
        ("source-leaves", None, "Angler Drake", "Grizzly Bears", true),
        (
            "exile-two",
            None,
            "Angel of the Ruins",
            "Bonesplitter",
            true,
        ),
        (
            "exile-none",
            None,
            "Angel of the Ruins",
            "Bonesplitter",
            true,
        ),
        ("tap", None, "Leonin Snarecaster", "Grizzly Bears", true),
        (
            "decline-tap",
            None,
            "Leonin Snarecaster",
            "Grizzly Bears",
            false,
        ),
        (
            "untap",
            Some("Battered Golem"),
            "Bonesplitter",
            "Grizzly Bears",
            true,
        ),
        (
            "decline-counter",
            None,
            "Bojuka Brigand",
            "Grizzly Bears",
            false,
        ),
        ("counter", None, "Bojuka Brigand", "Grizzly Bears", true),
        (
            "target-counter",
            None,
            "Oath of the Ancient Wood",
            "Grizzly Bears",
            true,
        ),
        (
            "damage",
            Some("Cosi's Ravager"),
            "Forest",
            "Grizzly Bears",
            true,
        ),
        (
            "decline-pump",
            Some("Caustic Crawler"),
            "Forest",
            "Grizzly Bears",
            false,
        ),
        (
            "pump",
            Some("Caustic Crawler"),
            "Forest",
            "Grizzly Bears",
            true,
        ),
    ] {
        let own: Vec<_> = resident.into_iter().collect();
        let mut actor = player(&own);
        if scenario == "untap" {
            actor.battlefield[0].tapped = true;
        }
        let opponent = if scenario == "exile-two" {
            player(&[victim, "Vulshok Morningstar"])
        } else {
            player(&[victim])
        };
        let mut game = Game::new([actor, opponent]);
        game.phase = Phase::Main1;
        let target = permanent(&game, Two, victim);
        enter(&mut game, One, entrant);
        if scenario == "no-target" {
            assert_eq!(game.stack_size(), 0);
            assert!(game.resolve_optional_permanent_trigger(accept).is_err());
            trace(&game, scenario, "announced");
            continue;
        }
        assert_eq!(game.stack_size(), 1, "{scenario}");
        match scenario {
            "destroy" | "decline-destroy" | "destroy-on-other-entry" => {
                game.choose_triggered_destroy_target(target).unwrap();
            }
            "bounce" | "target-reenters" | "source-leaves" => {
                assert!(game.choose_triggered_return_targets(&[]).is_err());
                game.choose_triggered_return_targets(&[target]).unwrap();
            }
            "tap" | "decline-tap" => game.choose_triggered_tap_targets(&[target]).unwrap(),
            "exile-two" => {
                let second = permanent(&game, Two, "Vulshok Morningstar");
                assert!(
                    game.choose_triggered_exile_targets(&[target, target])
                        .is_err()
                );
                game.choose_triggered_exile_targets(&[target, second])
                    .unwrap();
            }
            "exile-none" => game.choose_triggered_exile_targets(&[]).unwrap(),
            "target-counter" => game.choose_triggered_counter_target(target).unwrap(),
            "damage" => game
                .choose_entry_damage_target(Target::Player(Two))
                .unwrap(),
            "decline-pump" | "pump" => game.choose_entry_pump_target(target).unwrap(),
            _ => {}
        }
        trace(&game, scenario, "announced");
        if scenario == "target-reenters" {
            game.move_from_battlefield(Two, target.id, Destination::Hand)
                .unwrap();
            game.put_from_hand_onto_battlefield(Two, 0).unwrap();
        } else if scenario == "source-leaves" {
            let source = permanent(&game, One, entrant);
            game.move_from_battlefield(One, source.id, Destination::Hand)
                .unwrap();
        }
        if scenario.starts_with("exile-") {
            assert!(game.resolve_optional_permanent_trigger(false).is_err());
            game.resolve_top().unwrap();
        } else {
            game.resolve_optional_permanent_trigger(accept).unwrap();
        }
        assert_eq!(game.stack_size(), 0);
        trace(&game, scenario, "resolved");
    }
}
