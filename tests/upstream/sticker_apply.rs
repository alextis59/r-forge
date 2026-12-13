use super::sticker_fixture::*;
#[test]
fn testTwoNameStickersCompose() {
    let mut g = game(&["Grizzly Bears"]);
    let first = nth(&g, Kind::Name, 0);
    let second = nth(&g, Kind::Name, 1);
    g.place_sticker(One, first, body(0), 0, false).unwrap();
    assert_eq!(
        g.player(One).battlefield[0].card.display_name(),
        "Eldrazi Grizzly Bears"
    );
    g.place_sticker(One, second, body(0), 3, false).unwrap();
    assert_eq!(
        g.player(One).battlefield[0].card.display_name(),
        "Eldrazi Grizzly Bears Guacamole"
    );
}
#[test]
fn testStickersSurvivePublicZonesAndNotHiddenOnes() {
    let mut g = game(&["Grizzly Bears", "Grizzly Bears"]);
    let first = nth(&g, Kind::Name, 0);
    let second = nth(&g, Kind::Name, 1);
    g.place_sticker(One, first, body(0), 0, false).unwrap();
    g.place_sticker(One, second, body(1), 0, false).unwrap();
    assert_eq!(
        g.player(One).battlefield[0].card.display_name(),
        "Eldrazi Grizzly Bears"
    );
    assert_eq!(
        g.player(One).battlefield[1].card.display_name(),
        "Guacamole Grizzly Bears"
    );
    g.move_from_battlefield(One, 0, Destination::Graveyard)
        .unwrap();
    g.move_from_battlefield(One, 1, Destination::Hand).unwrap();
    let p = g.player(One);
    assert_eq!(p.graveyard[0].stickers().len(), 1);
    assert_eq!(p.graveyard[0].display_name(), "Eldrazi Grizzly Bears");
    assert!(p.hand[0].stickers().is_empty());
    assert_eq!(p.hand[0].display_name(), "Grizzly Bears");
}
#[test]
fn testStickersShowInTheCardDetails() {
    let mut g = game(&["Grizzly Bears"]);
    assert!(
        !g.player(One).battlefield[0]
            .card
            .sticker_details()
            .contains("Stickers:")
    );
    let art = nth(&g, Kind::Art, 0);
    let desc = g.player(One).sticker_sheets[0].stickers[art.slot].description();
    g.place_sticker(One, art, body(0), 0, false).unwrap();
    assert!(
        g.player(One).battlefield[0]
            .card
            .sticker_details()
            .contains(&desc)
    );
    let details = g.sheet_details(One, 0).unwrap();
    assert!(details.contains("used") && details.contains("Eldrazi"));
}

#[test]
fn testNameStickerFillsABlank() {
    let mut g = game(&["_____ _____ Rocketship"]);
    let names: Vec<_> = available(&g)
        .into_iter()
        .filter(|(_, s)| s.kind == Kind::Name)
        .map(|(id, _)| id)
        .collect();
    for (id, pos, expected) in [
        (names[0], 0, "Eldrazi _____ Rocketship"),
        (names[1], 0, "Eldrazi Guacamole Rocketship"),
        (names[2], 3, "Eldrazi Guacamole Rocketship Tightrope"),
    ] {
        g.place_sticker(One, id, body(0), pos, false).unwrap();
        assert_eq!(g.player(One).battlefield[0].card.display_name(), expected);
    }
}

#[test]
fn testNameStickerFollowsTransformAndFaceDown() {
    let mut g = game(&["Delver of Secrets", "Grizzly Bears"]);
    let delver_word = nth(&g, Kind::Name, 0);
    let bear_word = nth(&g, Kind::Name, 1);
    g.place_sticker(One, delver_word, body(0), 0, false)
        .unwrap();
    assert!(g.transform_permanent(body(0)));
    assert_eq!(
        g.player(One).battlefield[0].card.display_name(),
        "Eldrazi Insectile Aberration"
    );
    g.place_sticker(One, bear_word, body(1), 0, false).unwrap();
    assert!(g.turn_permanent_face_down(body(1)));
    assert_eq!(
        g.player(One).battlefield[1].card.display_name(),
        "Guacamole"
    );
    assert!(g.turn_permanent_face_up(body(1)));
    assert_eq!(
        g.player(One).battlefield[1].card.display_name(),
        "Guacamole Grizzly Bears"
    );
}

use super::installed_card;
use forge_native::game::{
    CastFrom, SpellMana, Target, card_identity::PlayerZone, cauldron::GraveyardCard,
};

fn cast_mutation(g: &mut Game<'static>, source: CastFrom) {
    for _ in 0..3 {
        g.add_card_to_zone(One, PlayerZone::Battlefield, installed_card("Forest"));
    }
    g.cast_from_with_mana(One, source, body(0).target(), 0, SpellMana::Mutate)
        .unwrap();
    g.resolve_stack().unwrap();
}

#[test]
fn testMutatingCardBringsItsStickers() {
    let mut g = game(&["Grizzly Bears", "Swamp", "Swamp", "Swamp"]);
    let gem = g.add_card_to_zone(One, PlayerZone::Graveyard, installed_card("Gemrazer"));
    let yard = GraveyardCard {
        owner: One,
        id: g.card_by_id(gem).unwrap().graveyard_id.unwrap(),
    };
    let pt = nth(&g, Kind::Pt, 0);
    let (power, toughness) = g.player(One).sticker_sheets[0].stickers[pt.slot].stats;
    g.place_sticker(One, pt, yard, 0, true).unwrap();
    g.add_card_to_zone(One, PlayerZone::Hand, installed_card("Yawgmoth's Will"));
    g.cast_from(CastFrom::Hand(0), Target::None).unwrap();
    g.resolve_stack().unwrap();
    cast_mutation(&mut g, CastFrom::Graveyard(yard.id));
    let bear = &g.player(One).battlefield[0];
    assert_eq!(bear.card.stickers().len(), 1);
    assert_eq!(bear.power_toughness(), Some((power, toughness)));
    let component = bear
        .merged_cards()
        .iter()
        .find(|c| c.game_id == Some(gem))
        .unwrap();
    assert!(component.stickers().is_empty());
}

#[test]
fn testNameStickerFollowsAMutate() {
    let mut g = game(&["Grizzly Bears"]);
    let word = nth(&g, Kind::Name, 0);
    g.place_sticker(One, word, body(0), 0, false).unwrap();
    g.add_card_to_zone(One, PlayerZone::Hand, installed_card("Gemrazer"));
    cast_mutation(&mut g, CastFrom::Hand(0));
    let bear = &g.player(One).battlefield[0];
    assert_eq!(bear.merged_cards()[0].name, "Gemrazer");
    assert_eq!(bear.card.display_name(), "Eldrazi Gemrazer");
}

#[test]
fn testLeavingMergedPermanentOwnerChoosesTheKeeper() {
    let mut g = game(&["Grizzly Bears"]);
    g.add_card_to_zone(One, PlayerZone::Hand, installed_card("Gemrazer"));
    cast_mutation(&mut g, CastFrom::Hand(0));
    let pt = nth(&g, Kind::Pt, 0);
    let stats = g.player(One).sticker_sheets[0].stickers[pt.slot].stats;
    g.place_sticker(One, pt, body(0), 0, true).unwrap();
    g.move_from_battlefield(One, 0, Destination::Graveyard)
        .unwrap();
    let yard = &g.player(One).graveyard;
    let gem = yard.iter().find(|c| c.name == "Gemrazer").unwrap();
    assert_eq!(gem.sticker_stats(), Some(stats));
    assert!(
        yard.iter()
            .find(|c| c.name == "Grizzly Bears")
            .unwrap()
            .stickers()
            .is_empty()
    );
}

#[test]
fn testMeldedPermanentGetsBothCardsStickers() {
    let mut g = game(&["Graf Rats", "Midnight Scavengers"]);
    let pt = nth(&g, Kind::Pt, 0);
    let art = nth(&g, Kind::Art, 0);
    let (_, toughness) = g.player(One).sticker_sheets[0].stickers[pt.slot].stats;
    g.place_sticker(One, pt, body(0), 0, true).unwrap();
    g.place_sticker(One, art, body(1), 0, false).unwrap();
    g.advance().unwrap();
    g.resolve_stack().unwrap();
    let host = g
        .player(One)
        .battlefield
        .iter()
        .find(|b| b.meld_partner().is_some())
        .unwrap();
    assert_eq!(host.card.stickers().len(), 2);
    assert_eq!(host.power_toughness().unwrap().1, toughness);
    g.move_from_battlefield(One, host.id, Destination::Graveyard)
        .unwrap();
    let graveyard = &g.player(One).graveyard;
    assert_eq!(
        graveyard
            .iter()
            .filter(|c| !c.stickers().is_empty())
            .count(),
        1
    );
    assert!(graveyard.iter().any(|c| c.stickers().len() == 2));
}
