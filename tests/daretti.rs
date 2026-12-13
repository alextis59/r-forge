use Seat::{One, Two};
use forge_native::{
    catalog::Catalog,
    deck::Printed,
    duel::parse_card,
    game::{
        Card, Destination, Game, Phase, Player, Seat,
        artifact_recursion::{Action, Method},
        card_identity::PlayerZone,
        cauldron::GraveyardCard,
        depths::PermanentRef,
        loyalty::{OptionalChoice, Play, Targets},
    },
};
use std::sync::OnceLock;

const DARETTI: &str = "Daretti, Scrap Savant";
fn script(name: &str) -> &'static str {
    static CATALOG: OnceLock<Catalog> = OnceLock::new();
    CATALOG
        .get_or_init(|| Catalog::installed().unwrap())
        .get(name)
        .unwrap()
}
fn card(name: &str) -> Card<'static> {
    parse_card(script(name)).unwrap()
}
fn game(loyalty: u16, mine: &[&str], hand: &[&str]) -> Game<'static> {
    let (mut p, mut q) = (Player::default(), Player::default());
    p.put_in_play(card(DARETTI));
    p.battlefield[0].loyalty_counters = loyalty;
    for name in mine {
        p.put_in_play(card(name));
    }
    for name in hand {
        p.hand.push(card(name));
    }
    p.library = vec![card("Island"); 8];
    q.library = vec![card("Forest"); 8];
    let mut g = Game::new([p, q]);
    g.phase = Phase::Main2;
    g
}
fn play(g: &Game, ability: usize, targets: Targets) -> Play {
    Play {
        source: g
            .player(One)
            .battlefield
            .iter()
            .find(|b| b.card.name == DARETTI)
            .unwrap()
            .id,
        ability,
        targets,
        x: 0,
    }
}
fn yard(g: &mut Game, owner: Seat, name: &str) -> GraveyardCard {
    g.add_card_to_zone(owner, PlayerZone::Graveyard, card(name));
    GraveyardCard {
        owner,
        id: g
            .player(owner)
            .graveyard
            .last()
            .unwrap()
            .graveyard_id
            .unwrap(),
    }
}
fn body(g: &Game, name: &str) -> PermanentRef {
    let b = g
        .player(One)
        .battlefield
        .iter()
        .find(|b| b.card.name == name)
        .unwrap();
    PermanentRef {
        controller: One,
        id: b.id,
    }
}

#[test]
fn optional_discard_validates_the_whole_selection_before_drawing() {
    assert!(Printed::read(script(DARETTI)).unwrap().can_lead());
    for picks in [vec![], vec![2], vec![2, 0]] {
        let mut g = game(3, &[], &["Sol Ring", "Forest", "Mountain"]);
        g.activate_loyalty(One, play(&g, 0, Targets::None)).unwrap();
        for bad in [vec![2, 2], vec![0, 3], vec![0, 1, 2]] {
            assert!(g.resolve_top_choosing_discards(|_, _| bad.clone()).is_err());
            assert_eq!(g.stack_size(), 1);
            assert!(g.player(One).graveyard.is_empty());
            assert_eq!(g.player(One).library.len(), 8);
        }
        g.resolve_top_choosing_discards(|_, max| {
            assert_eq!(max, 2);
            picks.clone()
        })
        .unwrap();
        assert_eq!(g.player(One).hand.len(), 3);
        assert_eq!(g.player(One).library.len(), 8 - picks.len());
        assert_eq!(g.player(One).graveyard.len(), picks.len());
        assert_eq!(g.player(One).battlefield[0].loyalty_counters, 5);
    }
}
#[test]
fn graveyard_target_is_announced_and_the_artifact_sacrifice_is_chosen_on_resolution() {
    let mut g = game(3, &["Sol Ring", "Lotus Petal", "Mountain"], &[]);
    let target = yard(&mut g, One, "Thran Dynamo");
    let wrong_owner = yard(&mut g, Two, "Thran Dynamo");
    let not_artifact = yard(&mut g, One, "Mountain");
    for illegal in [
        Targets::Graveyard(wrong_owner),
        Targets::Graveyard(not_artifact),
        Targets::None,
    ] {
        assert!(g.activate_loyalty(One, play(&g, 1, illegal)).is_err());
    }
    assert_eq!(g.player(One).battlefield[0].loyalty_counters, 3);
    g.activate_loyalty(One, play(&g, 1, Targets::Graveyard(target)))
        .unwrap();
    assert!(g.resolve_optional_loyalty(OptionalChoice::Decline).is_err());
    assert!(
        g.resolve_optional_loyalty(OptionalChoice::SacrificeArtifact(body(&g, "Mountain").id))
            .is_err()
    );
    assert_eq!(g.stack_size(), 1);
    let id = body(&g, "Sol Ring").id;
    g.resolve_optional_loyalty(OptionalChoice::SacrificeArtifact(id))
        .unwrap();
    assert!(
        g.player(One)
            .battlefield
            .iter()
            .any(|b| b.card.name == "Lotus Petal")
    );
    assert!(
        g.player(One)
            .battlefield
            .iter()
            .any(|b| b.card.name == "Thran Dynamo")
    );
    assert_eq!(g.player(One).graveyard.last().unwrap().name, "Sol Ring");
}

#[test]
fn target_leaving_and_reentering_the_graveyard_fizzles_the_whole_exchange() {
    let mut g = game(3, &["Goblin Welder", "Lotus Petal", "Sol Ring"], &[]);
    let target = yard(&mut g, One, "Thran Dynamo");
    g.activate_loyalty(One, play(&g, 1, Targets::Graveyard(target)))
        .unwrap();
    g.activate_artifact_recursion(Action {
        source: body(&g, "Goblin Welder"),
        method: Method::Welder,
        artifact: body(&g, "Lotus Petal"),
        graveyard_id: target.id,
    })
    .unwrap();
    g.resolve_top().unwrap();
    g.move_from_battlefield(One, body(&g, "Thran Dynamo").id, Destination::Graveyard)
        .unwrap();
    g.resolve_stack().unwrap();
    assert!(
        g.player(One)
            .battlefield
            .iter()
            .any(|b| b.card.name == "Sol Ring")
    );
    assert!(
        g.player(One)
            .graveyard
            .iter()
            .any(|c| c.name == "Thran Dynamo" && c.graveyard_id != Some(target.id))
    );
}

#[test]
fn an_artifact_dying_during_end_step_waits_for_the_next_players_end_step() {
    let mut g = game(10, &["Sol Ring"], &[]);
    g.activate_loyalty(One, play(&g, 2, Targets::None)).unwrap();
    g.resolve_stack().unwrap();
    g.advance().unwrap();
    assert_eq!(g.phase, Phase::End);
    g.move_from_battlefield(One, body(&g, "Sol Ring").id, Destination::Graveyard)
        .unwrap();
    g.resolve_stack().unwrap();
    let mut copy = g.clone();
    for sim in [&mut g, &mut copy] {
        while !(sim.phase == Phase::End && sim.active == Two) {
            assert!(sim.player(One).battlefield.is_empty());
            sim.advance().unwrap();
        }
        assert_eq!(sim.stack_size(), 1);
        sim.resolve_top().unwrap();
        assert_eq!(sim.player(One).battlefield[0].card.name, "Sol Ring");
    }
}
#[test]
fn the_emblem_follows_ownership_and_tokens_do_not_return() {
    let mut g = game(10, &[], &[]);
    g.activate_loyalty(One, play(&g, 2, Targets::None)).unwrap();
    g.resolve_stack().unwrap();
    let mut token = card("Sol Ring");
    token.is_token = true;
    g.add_card_to_zone(One, PlayerZone::Battlefield, token);
    g.add_card_to_zone(One, PlayerZone::Battlefield, card("Sol Ring"));
    g.add_card_to_zone(Two, PlayerZone::Battlefield, card("Memnarch"));
    for _ in 0..4 {
        g.add_card_to_zone(Two, PlayerZone::Battlefield, card("Island"));
    }
    let source = PermanentRef {
        controller: Two,
        id: g.player(Two).battlefield[0].id,
    };
    let target = PermanentRef {
        controller: One,
        id: g.player(One).battlefield[1].id,
    };
    g.activate_artifact_control(forge_native::game::artifact_control::Play {
        source,
        target,
        action: forge_native::game::artifact_control::Action::GainControl,
    })
    .unwrap();
    g.resolve_top().unwrap();
    g.move_from_battlefield(One, body(&g, "Sol Ring").id, Destination::Graveyard)
        .unwrap();
    let stolen = g
        .player(Two)
        .battlefield
        .iter()
        .find(|b| b.card.name == "Sol Ring")
        .unwrap()
        .id;
    g.move_from_battlefield(Two, stolen, Destination::Graveyard)
        .unwrap();
    assert_eq!(g.stack_size(), 2);
    g.resolve_stack().unwrap();
    g.advance().unwrap();
    assert_eq!(g.stack_size(), 2);
    g.resolve_stack().unwrap();
    assert_eq!(g.player(One).battlefield.len(), 1);
    assert!(!g.player(One).battlefield[0].card.is_token);
    assert!(
        g.player(Two)
            .battlefield
            .iter()
            .all(|b| b.card.name != "Sol Ring")
    );
}
