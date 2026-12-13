use forge_native::{
    catalog::Catalog,
    duel::parse_card,
    game::{
        Card, CastFrom, Destination, Game, Phase, Player, Seat,
        Seat::{One, Two},
        Target,
        board_ability::{Play, Targets},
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
fn player(board: &[&str], hand: &[&str]) -> Player<'static> {
    let mut p = Player::default();
    for &name in board {
        p.put_in_play(card(name));
    }
    p.hand.extend(hand.iter().map(|name| card(name)));
    p.library = vec![card("Island"); 12];
    p
}
fn body(g: &Game, controller: Seat, name: &str) -> PermanentRef {
    PermanentRef {
        controller,
        id: g
            .player(controller)
            .battlefield
            .iter()
            .find(|b| b.card.name == name)
            .unwrap()
            .id,
    }
}

#[test]
fn an_uncounterable_spell_can_be_airbent_and_only_its_owner_can_recast_it() {
    let mut g = Game::new([
        player(
            &["Plains", "Plains", "Island", "Island"],
            &["Supreme Verdict"],
        ),
        player(&["Plains", "Island", "Forest"], &["Aang, Swift Savior"]),
    ]);
    g.phase = Phase::Main1;
    g.cast_from(CastFrom::Hand(0), Target::None).unwrap();
    let verdict = g.top_spell_id().unwrap();
    g.cast_with_priority(Two, CastFrom::Hand(0), Target::None, 0)
        .unwrap();
    g.resolve_top().unwrap();
    g.choose_airbend_targets(&[Target::Spell(verdict)]).unwrap();
    g.resolve_stack().unwrap();
    assert_eq!(g.player(One).exile[0].name, "Supreme Verdict");
    let source = g.granted_exile_sources(One).next().unwrap();
    assert!(g.granted_exile_sources(Two).next().is_none());
    assert!(g.cast_with_priority(Two, source, Target::None, 0).is_err());
    g.advance().unwrap();
    assert!(g.cast_from(source, Target::None).is_err());
    for name in ["Island", "Island"] {
        g.add_card_to_zone(
            One,
            forge_native::game::card_identity::PlayerZone::Battlefield,
            card(name),
        );
    }
    g.phase = Phase::Main2;
    g.cast_from(source, Target::None).unwrap();
    assert!(g.granted_exile_sources(One).next().is_none());
    g.resolve_stack().unwrap();
    assert!(
        g.player(Two)
            .graveyard
            .iter()
            .any(|c| c.name == "Aang, Swift Savior")
    );
}

#[test]
fn appas_targets_leave_together_and_a_master_gets_one_experience_per_batch() {
    let mut g = Game::new([
        player(
            &[
                "Aang, Airbending Master",
                "Grizzly Bears",
                "Llanowar Elves",
                "Island",
            ],
            &["Appa, Steadfast Guardian"],
        ),
        player(&["Serra Angel"], &[]),
    ]);
    g.resolve_stack().unwrap();
    g.put_from_hand_onto_battlefield(One, 0).unwrap();
    let bears: Target = body(&g, One, "Grizzly Bears").into();
    let elves: Target = body(&g, One, "Llanowar Elves").into();
    for invalid in [
        vec![bears, bears],
        vec![body(&g, One, "Island").into()],
        vec![body(&g, One, "Appa, Steadfast Guardian").into()],
        vec![body(&g, Two, "Serra Angel").into()],
    ] {
        assert!(g.choose_airbend_targets(&invalid).is_err());
    }
    g.choose_airbend_targets(&[bears, elves]).unwrap();
    g.resolve_top().unwrap();
    assert_eq!((g.player(One).experience, g.stack_size()), (0, 1));
    g.resolve_stack().unwrap();
    assert_eq!(
        (
            g.player(One).experience,
            g.granted_exile_sources(One).count()
        ),
        (1, 2)
    );
    g.move_from_battlefield(
        One,
        body(&g, One, "Aang, Airbending Master").id,
        Destination::Graveyard,
    )
    .unwrap();
    assert_eq!(g.stack_size(), 0);
}

#[test]
fn doc_discounts_plotting_and_flashback_but_leaves_the_hand_cast_at_full_price() {
    let mut p = player(
        &["Doc Aurlock, Grizzled Genius", "Island", "Forest"],
        &["Outcaster Trailblazer"],
    );
    p.graveyard.push(card("Think Twice"));
    let mut g = Game::new([p, Player::default()]);
    g.phase = Phase::Main2;
    assert!(g.cast_from(CastFrom::Hand(0), Target::None).is_err());
    g.defer_card(One, 0).unwrap();
    assert!(
        g.player(One)
            .battlefield
            .iter()
            .find(|b| b.card.name == "Forest")
            .unwrap()
            .tapped
    );
    g.cast_from(CastFrom::ManaFlashback(0), Target::None)
        .unwrap();
    g.resolve_stack().unwrap();
    assert_eq!(g.player(One).hand.len(), 1);
}

#[test]
fn imprinted_artifact_creature_discounts_a_spell_just_once_and_the_link_expires_on_reentry() {
    let mut g = Game::new([
        player(
            &["Island", "Island"],
            &["Semblance Anvil", "Ornithopter", "Island", "Juggernaut"],
        ),
        Player::default(),
    ]);
    g.phase = Phase::Main2;
    g.put_from_hand_onto_battlefield(One, 0).unwrap();
    assert!(g.resolve_imprint_from_hand(Some(1)).is_err());
    g.resolve_imprint_from_hand(Some(0)).unwrap();
    assert_eq!(g.player(One).exile[0].name, "Ornithopter");
    g.cast_from(CastFrom::Hand(1), Target::None).unwrap();
    assert_eq!(
        g.player(One)
            .battlefield
            .iter()
            .filter(|b| b.card.is_land() && b.tapped)
            .count(),
        2
    );
    g.resolve_stack().unwrap();
    let id = body(&g, One, "Semblance Anvil").id;
    g.move_from_battlefield(One, id, Destination::Hand).unwrap();
    g.put_from_hand_onto_battlefield(One, 1).unwrap();
    g.resolve_imprint_from_hand(None).unwrap();
    assert_eq!(g.player(One).exile[0].name, "Ornithopter");
    use forge_native::game::card_identity::PlayerZone;
    for _ in 0..2 {
        g.add_card_to_zone(One, PlayerZone::Battlefield, card("Island"));
    }
    g.add_card_to_zone(One, PlayerZone::Hand, card("Juggernaut"));
    assert!(g.cast_from(CastFrom::Hand(1), Target::None).is_err());
    assert_eq!(
        g.player(One)
            .battlefield
            .iter()
            .filter(|b| b.card.name == "Juggernaut")
            .count(),
        1
    );
}

#[test]
fn waterbend_can_tap_summoning_sick_creatures_and_artifacts_and_stifle_stops_the_transform() {
    for stifle in [false, true] {
        let board = [
            "Aang, Swift Savior",
            "Grizzly Bears",
            "Grizzly Bears",
            "Grizzly Bears",
            "Grizzly Bears",
            "Bonesplitter",
            "Bonesplitter",
            "Bonesplitter",
        ];
        let mut p = player(&board, &[]);
        for b in &mut p.battlefield {
            b.summoning_sick = true;
        }
        let mut g = Game::new([p, player(&["Island"], &["Stifle"])]);
        g.phase = Phase::Main2;
        let source = body(&g, One, "Aang, Swift Savior");
        g.activate_board_ability(Play {
            source,
            ability: 0,
            targets: Targets::All,
        })
        .unwrap();
        assert_eq!(
            g.player(One)
                .battlefield
                .iter()
                .filter(|b| b.tapped)
                .count(),
            8
        );
        if stifle {
            let ability = g.abilities_on_stack().last().unwrap().id;
            g.cast_with_priority(Two, CastFrom::Hand(0), Target::Ability(ability), 0)
                .unwrap();
        }
        g.resolve_stack().unwrap();
        let b = &g.player(One).battlefield[0];
        assert_eq!(b.card.is_transformed(), !stifle);
        assert_eq!(b.id, source.id);
    }
}
