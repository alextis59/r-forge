use forge_native::{
    catalog::Catalog,
    duel::parse_card,
    game::{
        Card, Destination, Game, Phase, Player,
        Seat::{One, Two},
        Target,
        card_identity::PlayerZone,
        perpetual::Replacement,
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

fn trigger(opposing: &[&str]) -> Game<'static> {
    let (mut p, mut q) = (Player::default(), Player::default());
    p.hand.push(card("Boareskyr Tollkeeper"));
    q.hand = opposing.iter().map(|name| card(name)).collect();
    let mut g = Game::new([p, q]);
    g.phase = Phase::Main1;
    g.put_from_hand_onto_battlefield(One, 0).unwrap();
    g
}

#[test]
fn choice_is_mandatory_reveals_only_matching_cards_and_modifies_one_physical_copy() {
    let mut g = trigger(&["Forest", "Runeclaw Bear", "Runeclaw Bear", "Shock"]);
    let ids: Vec<_> = g.player(Two).hand.iter().map(|c| c.game_id).collect();
    assert!(g.choose_entry_card_target(Target::Player(One)).is_err());
    g.choose_entry_card_target(Target::Player(Two)).unwrap();
    for invalid in [None, ids[3]] {
        assert!(g.resolve_entry_hand_choice(invalid).is_err());
        assert_eq!(g.stack_size(), 1);
        assert!(
            g.player(Two)
                .hand
                .iter()
                .all(|c| c.seen_in_hand_by.is_none())
        );
    }
    let mut alternative = g.clone();
    alternative.resolve_entry_hand_choice(ids[0]).unwrap();
    alternative.active = Two;
    alternative.play_land(0).unwrap();
    assert!(alternative.player(Two).battlefield[0].tapped);
    g.resolve_entry_hand_choice(ids[2]).unwrap();
    assert!(
        g.player(Two).hand[..3]
            .iter()
            .all(|c| c.seen_in_hand_by == Some((One, g.turn)))
    );
    assert!(g.player(Two).hand[3].seen_in_hand_by.is_none());
    assert!(g.player(Two).hand[0].perpetual.grants().is_empty());
    g.put_from_hand_onto_battlefield(Two, 1).unwrap();
    g.put_from_hand_onto_battlefield(Two, 1).unwrap();
    assert!(!g.player(Two).battlefield[0].tapped);
    assert!(g.player(Two).battlefield[1].tapped);
    let mut empty = trigger(&["Shock"]);
    empty.resolve_entry_hand_choice(None).unwrap();
    assert!(empty.player(Two).hand[0].seen_in_hand_by.is_none());
}

#[test]
fn separate_grants_survive_zone_changes_and_are_isolated_between_simulations() {
    let mut g = Game::new([Player::default(), Player::default()]);
    let id = g.add_card_to_zone(One, PlayerZone::Hand, card("Runeclaw Bear"));
    let first = g
        .grant_hand_replacement(One, id, Replacement::EnterTapped)
        .unwrap();
    let second = g
        .grant_hand_replacement(One, id, Replacement::EnterTapped)
        .unwrap();
    assert_ne!(first, second);
    let mut changes = g.player(One).hand[0].perpetual.clone();
    changes.remove(first);
    changes.remove(first);
    assert_eq!(changes.grants(), &[(second, Replacement::EnterTapped)]);
    changes.remove(second);
    assert!(!changes.enters_tapped());
    assert!(
        g.grant_hand_replacement(Two, id, Replacement::EnterTapped)
            .is_err()
    );
    let mut branch = g.clone();
    branch.put_from_hand_onto_battlefield(One, 0).unwrap();
    let bear = &branch.player(One).battlefield[0];
    assert!(bear.tapped);
    branch
        .move_from_battlefield(One, bear.id, Destination::Graveyard)
        .unwrap();
    branch
        .move_from_graveyard(One, 0, Destination::Hand)
        .unwrap();
    assert_eq!(
        branch.player(One).hand[0].perpetual.grants(),
        g.player(One).hand[0].perpetual.grants()
    );
    assert_eq!(g.player(One).hand[0].perpetual.grants().len(), 2);
    branch.put_from_hand_onto_battlefield(One, 0).unwrap();
    assert!(branch.player(One).battlefield[0].tapped);
}

#[test]
fn a_morph_keeps_its_physical_grant_on_the_face_down_spell_and_after_it_returns_to_hand() {
    let mut p = Player::default();
    for _ in 0..3 {
        p.put_in_play(card("Island"));
    }
    let mut g = Game::new([p, Player::default()]);
    g.phase = Phase::Main1;
    let id = g.add_card_to_zone(One, PlayerZone::Hand, card("Exalted Angel"));
    g.grant_hand_replacement(One, id, Replacement::EnterTapped)
        .unwrap();
    g.cast_morph(One, forge_native::game::CastFrom::Hand(0))
        .unwrap();
    g.resolve_stack().unwrap();
    let b = g.player(One).battlefield.last().unwrap();
    assert!(b.card.face_down && b.tapped);
    g.move_from_battlefield(One, b.id, Destination::Hand)
        .unwrap();
    let returned = &g.player(One).hand[0];
    assert_eq!(returned.name, "Exalted Angel");
    assert_eq!(returned.game_id, Some(id));
    assert_eq!(returned.perpetual.grants().len(), 1);
}
