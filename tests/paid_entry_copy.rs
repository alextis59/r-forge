use forge_native::{
    catalog::Catalog,
    duel::parse_card,
    game::{
        Card, CastFrom, Game, InPlay, Phase, Player, Seat,
        Seat::{One, Two},
        Target,
        card_identity::{CardId, PlayerZone},
        depths::PermanentRef,
    },
    mana::Color,
};
use std::sync::OnceLock;

const ULTRON: &str = "Ultron, Artificial Malevolence";

fn card(name: &str) -> Card<'static> {
    static DB: OnceLock<Catalog> = OnceLock::new();
    parse_card(
        DB.get_or_init(|| Catalog::installed().unwrap())
            .get(name)
            .unwrap(),
    )
    .unwrap_or_else(|error| panic!("{name}: {error}"))
}

fn cast(g: &mut Game<'static>, seat: Seat, name: &str, target: Target) -> CardId {
    let index = g.player(seat).hand.len();
    let id = g.add_card_to_zone(seat, PlayerZone::Hand, card(name));
    g.cast_with_priority(seat, CastFrom::Hand(index), target, 0)
        .unwrap_or_else(|e| panic!("{name}: {e}"));
    id
}

fn lands(g: &mut Game<'static>, seat: Seat, name: &str, count: usize) {
    for _ in 0..count {
        g.add_card_to_zone(seat, PlayerZone::Battlefield, card(name));
    }
}

fn object(seat: Seat, body: &InPlay) -> PermanentRef {
    PermanentRef {
        controller: seat,
        id: body.id,
    }
}

fn find<'g, 'a>(g: &'g Game<'a>, seat: Seat, id: CardId) -> &'g InPlay<'a> {
    g.player(seat)
        .battlefield
        .iter()
        .find(|body| body.card.game_id == Some(id))
        .unwrap()
}

fn values(body: &InPlay) -> String {
    let stats = body
        .power_toughness()
        .map_or_else(|| "-".to_owned(), |(p, t)| format!("{p}/{t}"));
    format!(
        "{}:{stats}:{}{}{}",
        body.card.name,
        u8::from(body.card.has_type("Artifact")),
        u8::from(body.card.has_type("Robot")),
        u8::from(body.card.has_type("Villain"))
    )
}

fn trace(g: &Game, scenario: &str, step: &str, id: CardId) {
    let zone = if [One, Two].iter().any(|&seat| {
        g.player(seat)
            .battlefield
            .iter()
            .any(|body| body.card.game_id == Some(id))
    }) {
        "Battlefield"
    } else {
        assert!([One, Two].iter().any(|&seat| {
            g.player(seat)
                .graveyard
                .iter()
                .any(|card| card.game_id == Some(id))
        }));
        "Graveyard"
    };
    let mut tokens: Vec<_> = g
        .player(One)
        .battlefield
        .iter()
        .filter(|b| b.card.is_token)
        .map(values)
        .collect();
    tokens.sort();
    println!(
        "TRACE paid-entry-copy|{scenario}|{step}|{}|{zone}|{}|{}",
        g.stack_size(),
        tokens.join(","),
        g.player(One).life
    );
}

#[test]
fn ultron_pays_for_token_copies_and_animates_only_noncreatures() {
    for (scenario, expected) in [
        ("ring", 1),
        ("doubled", 2),
        ("creature", 1),
        ("unaffordable", 0),
        ("declined", 0),
        ("entrant-removed", 1),
        ("source-removed", 1),
        ("changed-copy", 1),
        ("sacrifice-for-mana", 1),
        ("opponent-entry", 0),
        ("self-entry", 0),
    ] {
        let mut player = Player::default();
        let has_source = scenario != "self-entry";
        if has_source {
            player.put_in_play(card(ULTRON));
        }
        if scenario == "doubled" {
            player.put_in_play(card("Doubling Season"));
        }
        if scenario == "ring" {
            player.put_in_play(card("Soul Warden"));
        }
        let mut g = Game::new([player, Player::default()]);
        g.phase = Phase::Main1;
        let mana = match scenario {
            "self-entry" | "entrant-removed" => 3,
            "creature" | "changed-copy" => 2,
            "sacrifice-for-mana" => 0,
            _ => 1,
        };
        lands(&mut g, One, "Island", mana);
        let caster = if scenario == "opponent-entry" {
            Two
        } else {
            One
        };
        g.active = caster;
        let name = match scenario {
            "self-entry" => ULTRON,
            "creature" | "unaffordable" | "changed-copy" | "opponent-entry" => "Ornithopter",
            "sacrifice-for-mana" => "Black Lotus",
            _ => "Sol Ring",
        };
        let id = cast(&mut g, caster, name, Target::None);
        g.resolve_top().unwrap();
        assert_eq!(
            g.stack_size(),
            usize::from(has_source && caster == One),
            "{scenario}"
        );
        trace(&g, scenario, "entered", id);
        match scenario {
            "unaffordable" => {
                assert_eq!(
                    g.resolve_top_paying_for_entry_copy(true),
                    Err("cannot pay for the entry copy")
                );
                assert_eq!(g.stack_size(), 1);
                assert!(
                    !g.player(One)
                        .battlefield
                        .iter()
                        .find(|b| b.card.name == "Island")
                        .unwrap()
                        .tapped
                );
            }
            "declined" => g.resolve_top_paying_for_entry_copy(false).unwrap(),
            "entrant-removed" => {
                lands(&mut g, Two, "Plains", 2);
                let target = object(One, find(&g, One, id));
                cast(&mut g, Two, "Disenchant", target.target());
                g.resolve_top().unwrap();
                trace(&g, scenario, "responded", id);
            }
            "source-removed" => {
                lands(&mut g, Two, "Swamp", 3);
                let target = object(
                    One,
                    g.player(One)
                        .battlefield
                        .iter()
                        .find(|b| b.card.name == ULTRON)
                        .unwrap(),
                );
                cast(&mut g, Two, "Murder", target.target());
                g.resolve_top().unwrap();
                trace(&g, scenario, "responded", id);
            }
            "changed-copy" => {
                let bear = g.add_card_to_zone(Two, PlayerZone::Battlefield, card("Grizzly Bears"));
                lands(&mut g, Two, "Island", 2);
                lands(&mut g, Two, "Forest", 1);
                let target = object(One, find(&g, One, id));
                let template = object(Two, find(&g, Two, bear));
                cast(&mut g, Two, "Cytoshape", target.target());
                g.resolve_clone(Some(template)).unwrap();
                trace(&g, scenario, "responded", id);
            }
            "sacrifice-for-mana" => {
                let lotus = find(&g, One, id).id;
                g.activate_mana(One, lotus, Color::Blue, None).unwrap();
                trace(&g, scenario, "responded", id);
            }
            _ => {}
        }
        if g.stack_size() != 0 {
            g.resolve_top().unwrap();
        }
        assert_eq!(g.stack_size(), 0, "{scenario}");
        assert_eq!(g.player(One).life, 20);
        let tokens: Vec<_> = g
            .player(One)
            .battlefield
            .iter()
            .filter(|b| b.card.is_token)
            .collect();
        assert_eq!(tokens.len(), expected, "{scenario}");
        for token in &tokens {
            let expected = match scenario {
                "creature" => "Ornithopter:0/2:100",
                "changed-copy" => "Grizzly Bears:2/2:000",
                "sacrifice-for-mana" => "Black Lotus:2/2:111",
                _ => "Sol Ring:2/2:111",
            };
            assert_eq!(values(token), expected);
        }
        trace(&g, scenario, "resolved", id);
        if scenario == "ring" {
            let target = object(One, tokens[0]);
            assert!(tokens[0].summoning_sick);
            lands(&mut g, One, "Island", 4);
            let steel = cast(&mut g, One, "Sculpting Steel", Target::None);
            g.resolve_clone(Some(target)).unwrap();
            assert_eq!(g.stack_size(), 1);
            trace(&g, scenario, "copied-token", steel);
            assert_eq!(values(find(&g, One, steel)), "Sol Ring:-:100");
            println!(
                "TRACE paid-entry-copy|ring|steel-values|{}",
                values(find(&g, One, steel))
            );
        }
    }
}
