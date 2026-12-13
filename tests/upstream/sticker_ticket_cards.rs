use super::{card_database, installed_card, sticker_fixture::*};
use forge_native::game::cauldron::GraveyardCard;
use std::sync::Arc;

#[test]
fn testEveryCardBuilds() {
    let game = Game::new([Player::default(), Player::default()]);
    for name in [
        "Finishing Move",
        "Robo-Piñata",
        "Command Performance",
        "Costume Shop",
        "Done for the Day",
        "Park Bleater",
        "Lineprancers",
        "Tusk and Whiskers",
        "Wolf in _____ Clothing",
        "Fight the _____ Fight",
        "Ambassador Blorpityblorpboop",
        "Roxi, Publicist to the Stars",
        "Pin Collection",
        "Clandestine Chameleon",
        "_____ _____ Rocketship",
        "Last Voyage of the _____",
    ] {
        let card = installed_card(name);
        let mut game = game.clone();
        game.add_card_to_zone(
            One,
            forge_native::game::card_identity::PlayerZone::Hand,
            card,
        );
        let card = &game.player(One).hand[0];
        assert!(
            !card.spell.is_empty()
                || card.modal.is_some()
                || card.death_modes.is_some()
                || card.target_clauses.is_some()
                || card.attraction.is_some()
                || !card.phase_triggers.is_empty()
                || card.sticker_entry.is_some()
                || card.counters_on_ability_sticker.is_some()
                || card.sticker_grant.is_some()
                || card.name_sticker_attack
                || card.sets_stats_from_stickers_at_combat
                || !card.board_abilities.is_empty()
                || card.keywords != Default::default(),
            "{name} built with nothing on it"
        );
    }
}

#[test]
fn testStickerAbilitiesCarryToAnotherObject() {
    let mut p = Player::default();
    p.reveal_sticker_sheets(
        vec![Arc::new(
            Sheet::parse(card_database().get("Ancestral Hot Dog Minotaur").unwrap()).unwrap(),
        )],
        42,
    );
    p.put_in_play(installed_card("Pin Collection"));
    p.put_in_play(installed_card("Grizzly Bears"));
    p.battlefield[0].attached_to = Some(p.battlefield[1].id);
    p.hand.push(installed_card("Clandestine Chameleon"));
    p.graveyard.push(installed_card("Grizzly Bears"));
    let mut g = Game::new([p, Player::default()]);
    g.phase = Phase::Main1;
    let pins = body(0);
    let bear = &g.player(One).battlefield[1];
    assert_eq!(bear.power_toughness(), Some((3, 3)));
    assert!(!bear.keywords().flying);
    let flying = nth(&g, Kind::Ability, 1);
    let afflict = nth(&g, Kind::Ability, 0);
    g.place_sticker(One, flying, pins, 0, true).unwrap();
    assert!(g.player(One).battlefield[1].keywords().flying);
    g.cast_without_paying(One, 0, forge_native::game::Target::None)
        .unwrap();
    g.resolve_top().unwrap();
    g.resolve_sticker_entry(&[None], None).unwrap();
    assert!(g.player(One).battlefield[2].keywords().flying);
    let id = g.player(One).graveyard[0].graveyard_id.unwrap();
    g.place_sticker(One, afflict, GraveyardCard { owner: One, id }, 0, true)
        .unwrap();
    let chameleon = &g.player(One).battlefield[2].card;
    assert_eq!(chameleon.afflict_abilities().collect::<Vec<_>>(), [2]);
    assert!(chameleon.stickers().is_empty());
    g.exile_from_graveyard(One, 0).unwrap();
    assert!(
        g.player(One).battlefield[2]
            .card
            .afflict_abilities()
            .next()
            .is_none()
    );
    assert!(g.player(One).battlefield[2].keywords().flying);
}
