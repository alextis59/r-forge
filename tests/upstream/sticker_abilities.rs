use super::{card_database, installed_card, sticker_fixture::*};
use forge_native::game::{CastFrom, InPlay, card_identity::PlayerZone};
use std::sync::Arc;

#[test]
fn testEveryAbilityStickerGrantsSomething() {
    let mut placed = 0;
    for sheet in card_database().sticker_sheets() {
        let sheet = sheet.unwrap();
        let name = sheet.name;
        let mut player = Player::default();
        player.reveal_sticker_sheets(vec![Arc::new(sheet)], 42);
        let mut game = Game::new([player, Player::default()]);
        for (sticker_id, sticker) in game.available_stickers(One, u16::MAX) {
            if sticker.kind != Kind::Ability {
                continue;
            }
            assert!(
                sticker.supported(),
                "{name} {} has no ability to grant",
                sticker.slot
            );
            game.add_card_to_zone(
                One,
                PlayerZone::Battlefield,
                installed_card("Grizzly Bears"),
            );
            let bear = game.player(One).battlefield.last().unwrap();
            let recipient = body(bear.id);
            let native_traits = |bear: &InPlay| {
                bear.card.board_abilities.len()
                    + bear.card.graveyard_exilers.len()
                    + bear.card.additional_mana.len()
                    + bear.active_sticker_rule_count()
                    + bear.card.afflict_abilities().count()
            };
            let before = native_traits(bear);
            let keywords_before = bear.keywords();
            game.place_sticker(One, sticker_id, recipient, 0, true)
                .unwrap();
            let stickered = game
                .player(One)
                .battlefield
                .iter()
                .find(|bear| bear.id == recipient.id)
                .unwrap();
            assert!(
                native_traits(stickered) > before || stickered.keywords() != keywords_before,
                "{name} {} granted nothing",
                sticker.slot
            );
            placed += 1;
        }
    }
    assert_eq!(placed, 96);
}

#[test]
fn testGraveyardStickerWorksWhereItLands() {
    let mut g = game(&["Grizzly Bears"]);
    let id = nth(&g, Kind::Ability, 1);
    g.place_sticker(One, id, body(0), 0, true).unwrap();
    assert!(CastFrom::Graveyard(0).card_in(&g, One).is_none());
    g.move_from_battlefield(One, 0, Destination::Graveyard)
        .unwrap();
    let bear = &g.player(One).graveyard[0];
    assert!(!bear.stickers().is_empty());
    assert!(
        CastFrom::Graveyard(bear.graveyard_id.unwrap())
            .card_in(&g, One)
            .is_some()
    );
}

#[test]
fn testStickerFilterReadsTheSheetsNumbers() {
    use forge_native::game::Seat::Two;
    let mut p = Player::default();
    p.reveal_sticker_sheets(
        vec![Arc::new(
            Sheet::parse(card_database().get("Unhinged Beast Hunt").unwrap()).unwrap(),
        )],
        42,
    );
    p.put_in_play(installed_card("Grizzly Bears"));
    let mut g = Game::new([p, Player::default()]);
    let id = nth(&g, Kind::Ability, 1);
    g.place_sticker(One, id, body(0), 0, true).unwrap();
    let rule = g.player(One).battlefield[0].card.stickers()[0]
        .sticker
        .attack_tap
        .unwrap();
    let a = g.add_card_to_zone(
        Two,
        PlayerZone::Battlefield,
        installed_card("Grizzly Bears"),
    );
    let b = g.add_card_to_zone(Two, PlayerZone::Battlefield, installed_card("Hill Giant"));
    let stats = |seat: forge_native::game::Seat, index: usize| {
        let (p, t) = g.player(seat).battlefield[index].power_toughness().unwrap();
        (i64::from(p), i64::from(t))
    };
    let power = forge_native::sticker::AttackTap {
        toughness: false,
        ..rule
    };
    let toughness = forge_native::sticker::AttackTap {
        power: false,
        ..rule
    };
    assert!(power.matches(stats(One, 0), stats(Two, 0)));
    assert!(!power.matches(stats(One, 0), stats(Two, 1)));
    assert!(toughness.matches(stats(One, 0), stats(Two, 0)));
    g.phase = Phase::Combat;
    g.declare_attackers(&[0], |_| true).unwrap();
    assert_eq!(g.stack_size(), 1);
    g.resolve_stack().unwrap();
    assert!(
        g.player(Two)
            .battlefield
            .iter()
            .find(|p| p.card.game_id == Some(a))
            .unwrap()
            .tapped
    );
    assert!(
        !g.player(Two)
            .battlefield
            .iter()
            .find(|p| p.card.game_id == Some(b))
            .unwrap()
            .tapped
    );
}
