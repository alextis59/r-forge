use forge_native::{
    catalog::Catalog,
    duel::{AiPolicy, PriorityPlay, choose_priority_play, parse_card},
    game::{
        Card, Destination, Game, Phase, Player, Seat,
        Seat::{One, Two},
        Target,
        card_identity::PlayerZone,
        cauldron::GraveyardCard,
        graveyard_recovery::Play,
    },
};
use std::sync::OnceLock;

fn card(name: &str) -> Card<'static> {
    static DATA: OnceLock<Catalog> = OnceLock::new();
    parse_card(
        DATA.get_or_init(|| Catalog::installed().unwrap())
            .get(name)
            .unwrap(),
    )
    .unwrap()
}
fn grave(g: &mut Game<'static>, owner: Seat, name: &str) -> GraveyardCard {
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
fn source(g: &Game, seat: Seat, name: &str) -> u64 {
    g.player(seat)
        .battlefield
        .iter()
        .find(|b| b.card.name == name)
        .unwrap()
        .id
}

#[test]
fn edgewall_inn_can_only_return_a_card_with_adventure_from_its_controllers_graveyard() {
    let mut g = game(&["Edgewall Inn", "Plains", "Island", "Forest"], &[]);
    let source = source(&g, One, "Edgewall Inn");
    let other_card = grave(&mut g, One, "Grizzly Bears");
    let their_adventure = grave(&mut g, Two, "Lindblum, Industrial Regency");
    let adventure = grave(&mut g, One, "Lindblum, Industrial Regency");
    let play = |card| Play {
        source,
        ability: 0,
        target: Some(card),
    };
    assert!(
        g.activate_graveyard_recovery(One, play(other_card))
            .is_err()
    );
    assert!(
        g.activate_graveyard_recovery(One, play(their_adventure))
            .is_err()
    );
    g.activate_graveyard_recovery(One, play(adventure)).unwrap();
    assert!(!g.player(One).battlefield.iter().any(|b| b.id == source));
    g.resolve_top().unwrap();
    let card = &g.player(One).hand[0];
    assert_eq!(card.name, "Lindblum, Industrial Regency");
    assert_eq!(card.adventure_spell().unwrap().name, "Mage Siege");
}

#[test]
fn golgari_thug_can_target_itself_or_a_creature_that_died_alongside_it() {
    let mut p = Player::default();
    p.put_in_play(card("Golgari Thug"));
    p.put_in_play(card("Grizzly Bears"));
    let mut g = Game::new([p, Player::default()]);
    g.phase = Phase::Main2;
    g.add_card_to_zone(One, PlayerZone::Hand, card("Wrath of God"));
    g.cast_without_paying(One, 0, Target::None).unwrap();
    g.resolve_top().unwrap();
    assert_eq!(g.stack_size(), 1);
    let creatures = g
        .player(One)
        .graveyard
        .iter()
        .filter(|c| c.has_type("Creature"));
    for (name, target) in creatures.map(|c| {
        (
            c.name,
            GraveyardCard {
                owner: One,
                id: c.graveyard_id.unwrap(),
            },
        )
    }) {
        let mut branch = g.clone();
        branch.choose_death_recovery_target(Some(target)).unwrap();
        assert!(branch.decline_death_recovery().is_err());
        branch.resolve_stack().unwrap();
        assert_eq!(branch.player(One).library.last().unwrap().name, name);
    }
    let wrong = grave(&mut g, Two, "Craw Wurm");
    assert!(g.choose_death_recovery_target(Some(wrong)).is_err());
    let target = grave(&mut g, One, "Hill Giant");
    g.choose_death_recovery_target(Some(target)).unwrap();
    let idx = g.player(One).graveyard.len() - 1;
    g.exile_from_graveyard(One, idx).unwrap();
    grave(&mut g, One, "Hill Giant");
    g.resolve_stack().unwrap();
    assert!(g.player(One).library.is_empty());
}

#[test]
fn death_recovery_checks_other_mana_value_and_optional_resolution() {
    for (host, victim, expected) in [
        ("Myr Retriever", "Memnite", PlayerZone::Hand),
        ("Living Lightning", "Shock", PlayerZone::Hand),
        (
            "Driver of the Dead",
            "Grizzly Bears",
            PlayerZone::Battlefield,
        ),
        ("Aphetto Vulture", "Scathe Zombies", PlayerZone::Library),
    ] {
        let mut p = Player::default();
        p.put_in_play(card(host));
        let mut g = Game::new([p, Player::default()]);
        let chosen = grave(&mut g, One, victim);
        let large = grave(&mut g, One, "Craw Wurm");
        let id = g.player(One).battlefield[0].id;
        g.move_from_battlefield(One, id, Destination::Graveyard)
            .unwrap();
        if host == "Myr Retriever" {
            let itself = GraveyardCard {
                owner: One,
                id: g
                    .player(One)
                    .graveyard
                    .last()
                    .unwrap()
                    .graveyard_id
                    .unwrap(),
            };
            assert!(g.choose_death_recovery_target(Some(itself)).is_err());
        }
        assert!(g.choose_death_recovery_target(Some(large)).is_err());
        g.choose_death_recovery_target(Some(chosen)).unwrap();
        if host == "Aphetto Vulture" {
            let mut declined = g.clone();
            declined.decline_death_recovery().unwrap();
            assert!(declined.player(One).library.is_empty());
        }
        g.resolve_stack().unwrap();
        let result = match expected {
            PlayerZone::Hand => g.player(One).hand.last().unwrap().name,
            PlayerZone::Library => g.player(One).library.last().unwrap().name,
            PlayerZone::Battlefield => g.player(One).battlefield.last().unwrap().card.name,
            _ => unreachable!(),
        };
        assert_eq!(result, victim);
    }
}
fn game(ours: &[&str], theirs: &[&str]) -> Game<'static> {
    let board = |ns: &[&str]| {
        let mut p = Player::default();
        p.library.push(card("Island"));
        for n in ns {
            p.put_in_play(card(n));
            p.battlefield.last_mut().unwrap().summoning_sick = false;
        }
        p
    };
    let mut g = Game::new([board(ours), board(theirs)]);
    g.phase = Phase::Main1;
    g
}

#[test]
fn salvagers_checks_owner_mana_value_and_card_type_before_paying() {
    let mut g = game(&["Auriok Salvagers", "Plains", "Forest"], &[]);
    let make = |id, target| Play {
        source: id,
        ability: 0,
        target: Some(target),
    };
    let id = source(&g, One, "Auriok Salvagers");
    for (owner, n) in [
        (Two, "Sol Ring"),
        (One, "Ornithopter of Paradise"),
        (One, "Forest"),
    ] {
        let t = grave(&mut g, owner, n);
        assert!(g.activate_graveyard_recovery(One, make(id, t)).is_err());
        assert_eq!(g.stack_size(), 0);
        assert!(g.player(One).battlefield.iter().all(|b| !b.tapped));
    }
    let legal = grave(&mut g, One, "Lion's Eye Diamond");
    assert_eq!(
        choose_priority_play(&mut g, One, AiPolicy::default()),
        Some(PriorityPlay::RecoverGraveyardCard(make(id, legal)))
    );
    g.activate_graveyard_recovery(One, make(id, legal)).unwrap();
    g.move_from_battlefield(One, id, Destination::Graveyard)
        .unwrap();
    g.resolve_top().unwrap();
    assert_eq!(g.player(One).hand[0].name, "Lion's Eye Diamond");
}

#[test]
fn a_new_graveyard_visit_of_the_same_object_is_a_new_target() {
    let mut g = game(
        &["Auriok Salvagers", "Forest", "Plains", "Forest", "Plains"],
        &[],
    );
    let t = grave(&mut g, One, "Ornithopter");
    let play = Play {
        source: source(&g, One, "Auriok Salvagers"),
        ability: 0,
        target: Some(t),
    };
    g.activate_graveyard_recovery(One, play).unwrap();
    g.activate_graveyard_recovery(One, play).unwrap();
    g.resolve_top().unwrap();
    g.put_from_hand_onto_battlefield(One, 0).unwrap();
    let id = source(&g, One, "Ornithopter");
    g.move_from_battlefield(One, id, Destination::Graveyard)
        .unwrap();
    assert_ne!(g.player(One).graveyard[0].graveyard_id, Some(t.id));
    g.resolve_top().unwrap();
    assert!(g.player(One).hand.is_empty());
    assert_eq!(g.player(One).graveyard.len(), 1);
}

#[test]
fn deathrite_responds_to_the_ability_before_salvagers_recovers_an_artifact_creature() {
    let mut g = game(
        &["Auriok Salvagers", "Plains", "Forest"],
        &["Deathrite Shaman", "Forest"],
    );
    let t = grave(&mut g, One, "Ornithopter");
    g.activate_graveyard_recovery(
        One,
        Play {
            source: source(&g, One, "Auriok Salvagers"),
            ability: 0,
            target: Some(t),
        },
    )
    .unwrap();
    assert!(matches!(
        choose_priority_play(&mut g, Two, AiPolicy::default()),
        Some(PriorityPlay::ExileGraveyardCard(_))
    ));
    g.resolve_with_responses().unwrap();
    assert_eq!(g.player(Two).life, 22);
    assert_eq!(g.player(One).exile[0].name, "Ornithopter");
    assert!(g.player(One).hand.is_empty());
}

#[test]
fn library_recursion_waits_for_the_end_step_before_the_controller_untaps() {
    let mut g = game(&[], &["Academy Ruins", "Island", "Forest"]);
    let t = grave(&mut g, Two, "Sol Ring");
    let play = Play {
        source: source(&g, Two, "Academy Ruins"),
        ability: 0,
        target: Some(t),
    };
    assert_eq!(choose_priority_play(&mut g, Two, AiPolicy::default()), None);
    g.phase = Phase::End;
    assert_eq!(
        choose_priority_play(&mut g, Two, AiPolicy::default()),
        Some(PriorityPlay::RecoverGraveyardCard(play))
    );
    g.activate_graveyard_recovery(Two, play).unwrap();
    g.resolve_top().unwrap();
    assert_eq!(g.player(Two).library.last().unwrap().name, "Sol Ring");
}

#[test]
fn sunrise_checks_the_current_graveyard_visit_and_returns_to_each_cards_owner() {
    for (spell, other_returns, walker_returns) in [
        ("Second Sunrise", true, false),
        ("Faith's Reward", false, true),
    ] {
        let mut g = game(
            &["Wastes", "Jace Beleren", "Conjurer's Bauble"],
            &["Grizzly Bears"],
        );
        let previous = source(&g, One, "Wastes");
        g.move_from_battlefield(One, previous, Destination::Graveyard)
            .unwrap();
        g.turn += 1;
        grave(&mut g, One, "Sol Ring");
        for (seat, name) in [(Two, "Grizzly Bears"), (One, "Jace Beleren")] {
            let id = source(&g, seat, name);
            g.move_from_battlefield(seat, id, Destination::Graveyard)
                .unwrap();
        }
        g.add_card_to_zone(One, PlayerZone::Hand, card(spell));
        g.cast_without_paying(One, 0, Target::None).unwrap();
        let bauble = source(&g, One, "Conjurer's Bauble");
        g.activate_graveyard_recovery(
            One,
            Play {
                source: bauble,
                ability: 0,
                target: None,
            },
        )
        .unwrap();
        g.resolve_stack().unwrap();
        let p = g.player(One);
        assert_eq!(p.hand[0].name, "Island");
        assert!(
            p.battlefield
                .iter()
                .any(|b| b.card.name == "Conjurer's Bauble" && b.id != bauble)
        );
        assert!(p.graveyard.iter().any(|c| c.name == "Wastes"));
        assert!(p.graveyard.iter().any(|c| c.name == "Sol Ring"));
        assert_eq!(
            p.battlefield.iter().any(|b| b.card.name == "Jace Beleren"),
            walker_returns
        );
        assert_eq!(
            g.player(Two)
                .battlefield
                .iter()
                .any(|b| b.card.name == "Grizzly Bears"),
            other_returns
        );
    }
}
