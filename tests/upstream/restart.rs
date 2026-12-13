use super::*;
use forge_native::game::{
    CastFrom, Target,
    card_identity::PlayerZone,
    depths::PermanentRef,
    loyalty::{Play, Targets},
};

fn commander_game() -> Game<'static> {
    let mut p = player();
    p.put_in_play(installed_card("Karn Liberated"));
    p.battlefield[0].loyalty_counters = 17;
    for _ in 0..2 {
        p.put_in_play(installed_card("Forest"));
    }
    let mut q = player();
    p.library = vec![installed_card("Forest"); 20];
    q.library = p.library.clone();
    let mut g = Game::commander_game(
        [p, q],
        [One, Two].map(|_| vec![installed_card("Grizzly Bears")]),
    )
    .unwrap();
    g.phase = Phase::Main1;
    g
}

fn activate(g: &mut Game, ability: usize, targets: Targets) {
    let source = g
        .player(One)
        .battlefield
        .iter()
        .find(|b| b.card.name == "Karn Liberated")
        .unwrap()
        .id;
    g.activate_loyalty(
        One,
        Play {
            source,
            ability,
            targets,
            x: 0,
        },
    )
    .unwrap();
    g.resolve_top().unwrap();
}

fn assert_unique_commander(g: &Game, on_battlefield: bool) {
    let cards: Vec<_> = [One, Two]
        .into_iter()
        .flat_map(|seat| {
            let p = g.player(seat);
            p.hand
                .iter()
                .chain(&p.library)
                .chain(&p.graveyard)
                .chain(&p.exile)
                .chain(&p.command_zone)
                .chain(p.battlefield_including_phased().map(|b| &b.card))
        })
        .filter(|c| c.commander.is_some_and(|id| id.owner == One))
        .collect();
    assert_eq!(cards.len(), 1);
    let id = cards[0].game_id;
    if on_battlefield {
        assert!(
            g.player(One)
                .battlefield
                .iter()
                .any(|b| b.card.game_id == id)
        );
    } else {
        assert!(g.player(One).command_zone.iter().any(|c| c.game_id == id));
    }
}

fn assert_cast_after_restart(g: &mut Game<'static>) {
    assert_eq!(g.phase, Phase::Restarted);
    assert_unique_commander(g, false);
    g.advance().unwrap();
    g.advance().unwrap();
    for _ in 0..2 {
        g.add_card_to_zone(One, PlayerZone::Battlefield, installed_card("Forest"));
    }
    assert_eq!(g.player(One).commanders[0].command_casts, 0);
    g.cast_from(CastFrom::Command(0), Target::None).unwrap();
    g.resolve_top().unwrap();
    assert_unique_commander(g, true);
}

#[test]
fn commanderCanBeCastFromTheCommandZoneAfterARestart() {
    let mut g = commander_game();
    activate(&mut g, 2, Targets::None);
    assert_cast_after_restart(&mut g);
}

#[test]
fn commanderOnTheBattlefieldReturnsToTheCommandZone() {
    let mut g = commander_game();
    g.cast_from(CastFrom::Command(0), Target::None).unwrap();
    g.resolve_top().unwrap();
    assert_unique_commander(&g, true);
    activate(&mut g, 2, Targets::None);
    assert_cast_after_restart(&mut g);
}

#[test]
fn commanderExiledWithKarnReturnsToTheBattlefield() {
    let mut g = commander_game();
    g.cast_from(CastFrom::Command(0), Target::None).unwrap();
    g.resolve_top().unwrap();
    let bear = g.player(One).battlefield.last().unwrap();
    let target = PermanentRef {
        controller: One,
        id: bear.id,
    };
    let leader = bear.card.commander.unwrap();
    g.set_commander_return(leader, false).unwrap();
    activate(&mut g, 1, Targets::Permanent(target));
    assert_eq!(g.player(One).exile[0].commander, Some(leader));
    while !(g.turn == 3 && g.phase == Phase::Main1) {
        g.advance().unwrap();
    }
    activate(&mut g, 2, Targets::None);
    assert_unique_commander(&g, true);
    assert!(g.player(One).exile.is_empty());
    assert_eq!(g.player(One).commanders[0].command_casts, 0);
}

#[test]
fn mutatedCommanderSplitsAndOnlyTheCommanderGoesToTheCommandZone() {
    let mut g = commander_game();
    g.cast_from(CastFrom::Command(0), Target::None).unwrap();
    g.resolve_top().unwrap();
    let target = PermanentRef {
        controller: One,
        id: g.player(One).battlefield.last().unwrap().id,
    };
    for _ in 0..3 {
        g.add_card_to_zone(One, PlayerZone::Battlefield, installed_card("Forest"));
    }
    let gem = g.add_card_to_zone(One, PlayerZone::Hand, installed_card("Gemrazer"));
    g.cast_from_with_mana(
        One,
        CastFrom::Hand(0),
        target.target(),
        0,
        forge_native::game::SpellMana::Mutate,
    )
    .unwrap();
    g.resolve_stack().unwrap();
    let host = g
        .player(One)
        .battlefield
        .iter()
        .find(|b| b.id == target.id)
        .unwrap();
    assert_eq!(host.merged_cards().len(), 2);
    assert_eq!(host.card.name, "Gemrazer");
    activate(&mut g, 2, Targets::None);
    assert_unique_commander(&g, false);
    let p = g.player(One);
    assert_eq!(p.library.iter().filter(|c| c.name == "Gemrazer").count(), 1);
    assert!(p.library.iter().any(|c| c.game_id == Some(gem)));
    assert!(p.command_zone.iter().all(|c| c.name != "Gemrazer"));
}
