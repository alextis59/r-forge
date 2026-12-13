use forge_native::{
    catalog::Catalog,
    duel::parse_card,
    game::{
        Card, Game, Phase, Player,
        Seat::{One, Two},
        Target,
        artifact_control::{Action, Play},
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
    .unwrap()
}

fn genesis_position() -> Game<'static> {
    let mut p = Player::default();
    for name in [
        "Island", "Island", "Island", "Forest", "Forest", "Mountain", "Mountain",
    ] {
        p.put_in_play(card(name));
    }
    p.hand.push(card("Genesis Ultimatum"));
    p.library = ["Forest", "Lightning Bolt", "Spellbook"].map(card).to_vec();
    let mut g = Game::new([p, Player::default()]);
    g.phase = Phase::Main2;
    g.cast_main(0, Target::None).unwrap();
    g
}

#[test]
fn genesis_validates_the_whole_selection_before_moving_cards() {
    let mut g = genesis_position();
    for choice in [&[0, 0][..], &[0, 1], &[3]] {
        assert!(g.resolve_library_permanents(choice).is_err());
        assert_eq!(g.stack_size(), 1);
        assert_eq!(g.player(One).library.len(), 3);
        assert!(g.player(One).hand.is_empty());
    }
    let mut none = g.clone();
    none.resolve_library_permanents(&[]).unwrap();
    assert_eq!(none.player(One).hand.len(), 3);
    assert_eq!(none.player(One).battlefield.len(), 7);
    g.resolve_library_permanents(&[0]).unwrap();
    assert_eq!(
        g.player(One).battlefield.last().unwrap().card.name,
        "Spellbook"
    );
    assert_eq!(g.player(One).hand.len(), 2);
    assert_eq!(g.player(One).exile[0].name, "Genesis Ultimatum");
}
#[test]
fn spellbook_changes_its_controllers_cleanup_discard() {
    for active_has_book in [false, true] {
        let mut p = Player::default();
        let mut q = Player::default();
        p.hand = vec![card("Island"); 9];
        q.hand = vec![card("Mountain"); 9];
        (if active_has_book { &mut p } else { &mut q }).put_in_play(card("Spellbook"));
        let mut g = Game::new([p, q]);
        g.phase = Phase::End;
        g.advance().unwrap();
        assert_eq!(
            g.player(One).hand.len(),
            if active_has_book { 9 } else { 7 }
        );
        assert_eq!(g.player(Two).hand.len(), 9);
    }
}
#[test]
fn memnarch_cannot_steal_a_nonartifact_and_its_type_effect_is_not_copiable() {
    let mut p = Player::default();
    let mut q = Player::default();
    p.put_in_play(card("Memnarch"));
    for _ in 0..7 {
        p.put_in_play(card("Island"));
    }
    q.put_in_play(card("Grizzly Bears"));
    p.hand.push(card("Clone"));
    let mut g = Game::new([p, q]);
    g.phase = Phase::Main2;
    let host = PermanentRef {
        controller: One,
        id: 0,
    };
    let target = PermanentRef {
        controller: Two,
        id: 0,
    };
    let gain = Play {
        source: host,
        target,
        action: Action::GainControl,
    };
    assert!(g.activate_artifact_control(gain).is_err());
    assert!(g.player(One).battlefield.iter().all(|b| !b.tapped));
    g.activate_artifact_control(Play {
        action: Action::MakeArtifact,
        ..gain
    })
    .unwrap();
    g.resolve_top().unwrap();
    g.cast_main(0, Target::None).unwrap();
    g.resolve_clone(Some(target)).unwrap();
    let clone = g.player(One).battlefield.last().unwrap();
    assert_eq!(clone.card.name, "Grizzly Bears");
    assert!(!clone.card.has_type("Artifact"));
    assert!(g.player(Two).battlefield[0].card.has_type("Artifact"));
    g.move_from_battlefield(Two, 0, forge_native::game::Destination::Hand)
        .unwrap();
    assert!(!g.player(Two).hand[0].has_type("Artifact"));
}

#[test]
fn gitrog_upkeep_choice_preserves_priority_and_extra_land_plays_follow_the_source() {
    let mut p = Player::default();
    p.put_in_play(card("The Gitrog Monster"));
    p.put_in_play(card("Mountain"));
    p.hand = vec![card("Island"); 3];
    p.library = vec![card("Forest"); 2];
    let mut g = Game::new([p, Player::default()]);
    assert_eq!(g.phase, Phase::Upkeep);
    assert_eq!(g.stack_size(), 1);
    let gitrog = g.player(One).battlefield[0].id;
    let mountain = g.player(One).battlefield[1].id;
    for id in [gitrog, 99] {
        assert!(g.resolve_upkeep_land(Some(id)).is_err());
        assert_eq!(g.stack_size(), 1);
        assert!(g.player(One).graveyard.is_empty());
    }
    let mut decline = g.clone();
    decline.resolve_upkeep_land(None).unwrap();
    assert_eq!(decline.player(One).graveyard[0].name, "The Gitrog Monster");
    assert_eq!(decline.stack_size(), 0);
    decline.advance().unwrap();
    decline.play_land(0).unwrap();
    assert!(!decline.can_play_land());
    g.resolve_upkeep_land(Some(mountain)).unwrap();
    assert_eq!(g.stack_size(), 1);
    g.resolve_top().unwrap();
    assert_eq!(g.player(One).hand.last().unwrap().name, "Forest");
    g.advance().unwrap();
    g.play_land(0).unwrap();
    g.play_land(0).unwrap();
    assert!(!g.can_play_land());
}

#[test]
fn gitrog_mill_counts_each_batch_and_obeys_graveyard_replacement() {
    for exiled in [true, false] {
        let mut p = Player::default();
        p.put_in_play(card("The Gitrog Monster"));
        p.library = vec![card("Plains"); 8];
        if exiled {
            p.hand.push(card("Yawgmoth's Will"));
            for _ in 0..3 {
                p.put_in_play(card("Swamp"));
            }
        }
        let mut g = Game::with_starting_player([p, Player::default()], Two);
        g.active = One;
        g.phase = Phase::Main2;
        if exiled {
            g.cast_main(0, Target::None).unwrap();
            g.resolve_top().unwrap();
        }
        g.mill(One, 2);
        g.mill(One, 3);
        g.check_state_effects();
        assert_eq!(g.stack_size(), if exiled { 0 } else { 2 });
        while g.stack_size() > 0 {
            g.resolve_top().unwrap();
        }
        assert_eq!(g.player(One).hand.len(), if exiled { 0 } else { 2 });
        assert_eq!(g.player(One).graveyard.len(), if exiled { 0 } else { 5 });
        assert_eq!(
            g.player(One)
                .exile
                .iter()
                .filter(|c| c.name == "Plains")
                .count(),
            if exiled { 5 } else { 0 }
        );
    }
}
