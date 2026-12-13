use forge_native::{
    catalog::Catalog,
    duel::parse_card,
    game::{
        Card, Game, Phase, Player,
        Seat::{One, Two},
        Target,
        card_identity::PlayerZone,
    },
};
use std::{collections::BTreeSet, sync::OnceLock};

fn card(name: &str) -> Card<'static> {
    static DB: OnceLock<Catalog> = OnceLock::new();
    parse_card(
        DB.get_or_init(|| Catalog::installed().unwrap())
            .get(name)
            .unwrap(),
    )
    .unwrap()
}

fn setup(victim: Card<'static>, library: &[&str]) -> (Game<'static>, Target) {
    let mut caster = Player::default();
    caster.hand.push(card("Chaos Warp"));
    for _ in 0..3 {
        caster.put_in_play(card("Mountain"));
    }
    let mut owner = Player::default();
    owner.put_in_play(victim);
    owner
        .library
        .extend(library.iter().rev().map(|name| card(name)));
    let mut g = Game::new([caster, owner]);
    g.phase = Phase::Main2;
    let target = Target::Creature {
        controller: Two,
        id: g.player(Two).battlefield[0].id,
    };
    (g, target)
}

#[test]
fn all_five_reveals_resolve_and_pilgrims_eye_allows_a_second_choice() {
    let (original, target) = setup(
        card("Raving Oni-Slave"),
        &["Chaos Warp", "Island", "Swamp", "Pilgrim's Eye"],
    );
    let mut revealed = BTreeSet::new();
    for seed in 1..=100 {
        let mut game = original.clone();
        game.set_random_seed(seed);
        game.cast_main(0, target).unwrap();
        game.resolve_top().unwrap();
        let p = game.player(Two);
        let top = if let Some(b) = p.battlefield.first() {
            assert!(p.public_library_top().is_none());
            b.card.name
        } else {
            let top = p.public_library_top().unwrap();
            assert_eq!(top.name, "Chaos Warp");
            top.name
        };
        revealed.insert(top);
        if top == "Pilgrim's Eye" {
            // Both triggered abilities belong to the same player; they can be on the stack in either order.
            let i = game
                .player(Two)
                .library
                .iter()
                .rev()
                .position(|c| c.name == "Swamp")
                .unwrap();
            if game.resolve_basic_land_search(Some(i)).is_err() {
                assert_eq!(game.stack_size(), 2);
                game.resolve_top().unwrap();
                game.resolve_basic_land_search(Some(i)).unwrap();
            }
        }
        while game.stack_size() > 0 {
            game.resolve_top().unwrap();
        }
        let p = game.player(Two);
        assert_eq!(p.life, if top == "Raving Oni-Slave" { 14 } else { 17 });
        if top == "Pilgrim's Eye" {
            assert_eq!(p.hand.len(), 1);
            assert_eq!(p.hand[0].name, "Swamp");
        }
    }
    assert_eq!(
        revealed,
        BTreeSet::from([
            "Chaos Warp",
            "Island",
            "Swamp",
            "Pilgrim's Eye",
            "Raving Oni-Slave"
        ])
    );
}

#[test]
fn vanished_token_still_reveals_and_an_unattachable_aura_stays_on_top() {
    let mut empty = Game::new([Player::default(), Player::default()]);
    let token = empty.token_prototype("r_1_1_goblin", "M15", Two).unwrap();
    for name in ["Island", "Chaos Warp", "Furor of the Bitten"] {
        let (mut game, target) = setup(token.clone(), &[name]);
        game.cast_main(0, target).unwrap();
        game.resolve_top().unwrap();
        let p = game.player(Two);
        if name == "Island" {
            assert_eq!(p.battlefield.len(), 1);
            assert_eq!(p.battlefield[0].card.name, name);
            assert!(p.library.is_empty());
        } else {
            assert!(p.battlefield.is_empty());
            assert_eq!(p.public_library_top().unwrap().name, name);
        }
        assert!(p.graveyard.is_empty());
    }
    let (mut game, target) = setup(token, &[]);
    game.cast_main(0, target).unwrap();
    game.resolve_top().unwrap();
    assert!(game.player(Two).battlefield.is_empty());
    assert!(game.player(Two).public_library_top().is_none());
}

#[test]
fn owner_reveals_even_when_an_opponent_controlled_the_victim() {
    use forge_native::game::depths::PermanentRef;
    let mut game = Game::new([Player::default(), Player::default()]);
    game.phase = Phase::Main2;
    for name in [
        "Mountain",
        "Mountain",
        "Mountain",
        "Island",
        "Island",
        "Island",
        "Raving Oni-Slave",
    ] {
        game.add_card_to_zone(One, PlayerZone::Battlefield, card(name));
    }
    game.add_card_to_zone(Two, PlayerZone::Library, card("Shock"));
    game.add_card_to_zone(One, PlayerZone::Hand, card("Donate"));
    game.add_card_to_zone(One, PlayerZone::Hand, card("Chaos Warp"));
    let id = game.player(One).battlefield.last().unwrap().id;
    game.cast_main(
        0,
        Target::Gift {
            recipient: Two,
            permanent: PermanentRef {
                controller: One,
                id,
            },
        },
    )
    .unwrap();
    game.resolve_top().unwrap();
    let id = game.player(Two).battlefield[0].id;
    game.cast_main(
        0,
        Target::Creature {
            controller: Two,
            id,
        },
    )
    .unwrap();
    game.resolve_stack().unwrap();
    assert_eq!(
        game.player(One).battlefield.last().unwrap().card.name,
        "Raving Oni-Slave"
    );
    assert!(game.player(Two).battlefield.is_empty());
    assert!(game.player(Two).public_library_top().is_none());
    assert_eq!(game.player(Two).library[0].name, "Shock");
    assert_eq!((game.player(One).life, game.player(Two).life), (17, 17));
}

#[test]
fn search_can_be_declined_or_fail_to_find_and_rejects_illegal_choices_before_resolving() {
    let (mut base, target) = setup(card("Pilgrim's Eye"), &[]);
    base.cast_main(0, target).unwrap();
    base.resolve_top().unwrap();
    base.add_card_to_zone(Two, PlayerZone::Library, card("Chaos Warp"));
    base.add_card_to_zone(Two, PlayerZone::Library, card("Island"));
    base.add_card_to_zone(Two, PlayerZone::Library, card("Swamp"));
    let mut decline = base.clone();
    decline.decline_basic_land_search().unwrap();
    assert!(decline.player(Two).hand.is_empty());
    assert_eq!(
        decline.player(Two).library.last().unwrap().name,
        "Chaos Warp"
    );
    let mut fail = base.clone();
    fail.resolve_basic_land_search(None).unwrap();
    assert!(fail.player(Two).hand.is_empty());
    assert_eq!(fail.player(Two).library.len(), 3);
    assert!(base.resolve_basic_land_search(Some(0)).is_err());
    assert_eq!(base.stack_size(), 1);
    base.resolve_basic_land_search(Some(2)).unwrap();
    assert_eq!(base.player(Two).hand[0].name, "Swamp");
    assert_eq!(
        base.player(Two).hand[0].seen_in_hand_by.map(|x| x.0),
        Some(One)
    );
}
