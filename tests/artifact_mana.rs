use forge_native::{
    catalog::Catalog,
    duel::parse_card,
    game::{
        Card, Destination, Game, Phase, Player, Seat,
        Seat::{One, Two},
        Target,
        board_ability::{Play, Targets},
        card_identity::PlayerZone,
        depths::PermanentRef,
    },
    mana::Color,
};
use std::sync::OnceLock;

fn card(name: &str) -> Card<'static> {
    static CATALOG: OnceLock<Catalog> = OnceLock::new();
    let catalog = CATALOG.get_or_init(|| Catalog::installed().unwrap());
    parse_card(catalog.get(name).unwrap()).unwrap_or_else(|error| panic!("{name}: {error}"))
}

fn game(board: &[&str], hand: &[&str]) -> Game<'static> {
    let mut player = Player::default();
    for name in board {
        player.put_in_play(card(name));
    }
    player.hand = hand.iter().map(|name| card(name)).collect();
    let mut game = Game::before_first_upkeep([player, Player::default()], One);
    game.phase = Phase::Main1;
    game.check_state_effects();
    game
}

fn permanent(game: &Game, seat: Seat, name: &str) -> PermanentRef {
    let id = game
        .player(seat)
        .battlefield
        .iter()
        .find(|body| body.card.name == name)
        .unwrap()
        .id;
    PermanentRef {
        controller: seat,
        id,
    }
}

#[test]
fn artifact_mana_trace() {
    let mut mox = game(
        &[],
        &["Chrome Mox", "Lightning Helix", "Ornithopter", "Plains"],
    );
    mox.cast_main(0, Target::None).unwrap();
    mox.resolve_top().unwrap();
    assert!(mox.resolve_imprint_from_hand(Some(1)).is_err());
    assert!(mox.resolve_imprint_from_hand(Some(2)).is_err());
    mox.resolve_imprint_from_hand(Some(0)).unwrap();
    let source = permanent(&mox, One, "Chrome Mox");
    let mut red = mox.clone();
    assert!(mox.activate_imprinted_mana(source, None).is_err());
    let white = mox
        .activate_mana(One, source.id, Color::White, None)
        .is_ok();
    let red = red.activate_mana(One, source.id, Color::Red, None).is_ok();
    assert!(white && red);
    assert_eq!(mox.player(One).mana_pool.len(), 1);
    println!("TRACE artifact-mana|chrome|white|{white}|red|{red}");

    mox.move_from_battlefield(One, source.id, Destination::Hand)
        .unwrap();
    mox.cast_main(2, Target::None).unwrap();
    mox.resolve_top().unwrap();
    mox.resolve_imprint_from_hand(None).unwrap();
    let fresh = permanent(&mox, One, "Chrome Mox");
    let reused = mox.activate_mana(One, fresh.id, Color::Red, None).is_ok();
    assert!(!reused);
    mox.activate_imprinted_mana(fresh, None).unwrap();
    assert_eq!(mox.player(One).exile[0].name, "Lightning Helix");
    println!("TRACE artifact-mana|chrome-new-visit|red|{reused}");

    let mut opal = game(&["Mox Opal", "Ornithopter"], &[]);
    let source = permanent(&opal, One, "Mox Opal");
    let two = opal
        .activate_mana(One, source.id, Color::Black, None)
        .is_ok();
    opal.add_card_to_zone(One, PlayerZone::Battlefield, card("Memnite"));
    let three = opal
        .activate_mana(One, source.id, Color::Black, None)
        .is_ok();
    assert!(!two && three);
    println!("TRACE artifact-mana|opal|two|{two}|three|{three}");

    let mut spire = game(&["Spire of Industry"], &[]);
    let source = permanent(&spire, One, "Spire of Industry");
    let mut colorless = spire.clone();
    assert!(
        colorless
            .activate_mana(One, source.id, Color::Colorless, None)
            .is_ok()
    );
    assert_eq!(colorless.player(One).life, 20);
    let no_artifact = spire
        .activate_mana(One, source.id, Color::Blue, None)
        .is_ok();
    spire.add_card_to_zone(One, PlayerZone::Battlefield, card("Ornithopter"));
    let with_artifact = spire
        .activate_mana(One, source.id, Color::Blue, None)
        .is_ok();
    assert!(!no_artifact && with_artifact);
    assert_eq!(spire.player(One).life, 19);
    println!(
        "TRACE artifact-mana|spire|zero|{no_artifact}|one|{with_artifact}|life|{}",
        spire.player(One).life
    );
}

#[test]
fn mana_payment_can_use_artifact_mana_before_sacrificing_an_enabler() {
    let mut game = game(
        &["Mox Opal", "Spire of Industry", "Lotus Petal", "Memnite"],
        &["Ball Lightning"],
    );
    let mut spent_first = game.clone();
    let petal = permanent(&spent_first, One, "Lotus Petal");
    spent_first
        .activate_mana(One, petal.id, Color::Red, Some(petal.id))
        .unwrap();
    assert!(spent_first.cast_main(0, Target::None).is_err());
    game.cast_main(0, Target::None).unwrap();
    game.resolve_top().unwrap();
    assert_eq!(game.player(One).life, 19);
    assert!(
        game.player(One)
            .graveyard
            .iter()
            .any(|card| card.name == "Lotus Petal")
    );
    for name in ["Mox Opal", "Spire of Industry"] {
        assert!(
            game.player(One)
                .battlefield
                .iter()
                .any(|body| body.card.name == name && body.tapped)
        );
    }
}

#[test]
fn the_current_controller_gets_the_imprint_mana_from_the_original_owners_exile() {
    let mut game = game(&[], &["Chrome Mox", "Lightning Helix"]);
    game.cast_main(0, Target::None).unwrap();
    game.resolve_top().unwrap();
    game.resolve_imprint_from_hand(Some(0)).unwrap();
    let source = permanent(&game, One, "Chrome Mox");
    game.add_card_to_zone(Two, PlayerZone::Hand, card("Steal Artifact"));
    game.cast_without_paying(Two, 0, source.target()).unwrap();
    game.resolve_stack().unwrap();
    let stolen = permanent(&game, Two, "Chrome Mox");
    game.activate_mana(Two, stolen.id, Color::Red, None)
        .unwrap();
    assert_eq!(game.player(Two).mana_pool.len(), 1);
    assert_eq!(game.player(One).exile[0].name, "Lightning Helix");
}

#[test]
fn chrome_mox_can_imprint_a_colorless_spell_without_producing_mana() {
    let mut game = game(&[], &["Chrome Mox", "Spatial Contortion"]);
    game.cast_main(0, Target::None).unwrap();
    game.resolve_top().unwrap();
    game.resolve_imprint_from_hand(Some(0)).unwrap();
    let source = permanent(&game, One, "Chrome Mox");
    assert!(
        game.activate_mana(One, source.id, Color::Colorless, None)
            .is_err()
    );
    game.activate_imprinted_mana(source, None).unwrap();
    assert!(game.player(One).mana_pool.is_empty());
    assert_eq!(game.player(One).exile[0].name, "Spatial Contortion");
}

#[test]
fn storm_tutor_trace() {
    let mut matched = game(&["Swamp", "Swamp"], &["Infernal Tutor", "Dark Ritual"]);
    matched.add_card_to_zone(One, PlayerZone::Library, card("Dark Ritual"));
    matched.add_card_to_zone(One, PlayerZone::Library, card("Tendrils of Agony"));
    matched.cast_main(0, Target::None).unwrap();
    assert!(matched.resolve_reveal_match_tutor(None, Some(0)).is_err());
    assert!(
        matched
            .resolve_reveal_match_tutor(Some(0), Some(1))
            .is_err()
    );
    matched
        .resolve_reveal_match_tutor(Some(0), Some(0))
        .unwrap();
    assert_eq!(
        matched
            .player(One)
            .hand
            .iter()
            .map(|card| card.name)
            .collect::<Vec<_>>(),
        ["Dark Ritual", "Dark Ritual"]
    );
    println!(
        "TRACE artifact-mana|infernal-match|{}|{}",
        matched.player(One).hand.len(),
        matched.player(One).hand[1].name
    );

    let mut empty = game(&["Swamp", "Swamp"], &["Infernal Tutor"]);
    empty.add_card_to_zone(One, PlayerZone::Library, card("Tendrils of Agony"));
    empty.cast_main(0, Target::None).unwrap();
    assert!(empty.resolve_reveal_match_tutor(None, None).is_err());
    empty.resolve_reveal_match_tutor(None, Some(0)).unwrap();
    assert_eq!(empty.player(One).hand[0].name, "Tendrils of Agony");
    assert!(!empty.player(One).hand[0].revealed_in_hand);
    println!(
        "TRACE artifact-mana|infernal-empty|{}",
        empty.player(One).hand[0].name
    );

    let mut player = Player::default();
    player.put_in_play(card("Mountain"));
    player.put_in_play(card("Mountain"));
    player.hand.push(card("Burning Wish"));
    player.sideboard = ["Grizzly Bears", "Tendrils of Agony"].map(card).to_vec();
    let mut wish = Game::before_first_upkeep([player, Player::default()], One);
    wish.phase = Phase::Main1;
    wish.cast_main(0, Target::None).unwrap();
    let mut decline = wish.clone();
    decline.resolve_wish(None).unwrap();
    assert!(decline.player(One).hand.is_empty());
    assert_eq!(decline.player(One).sideboard.len(), 2);
    assert_eq!(decline.player(One).exile[0].name, "Burning Wish");

    assert!(wish.resolve_wish(Some(0)).is_err());
    wish.resolve_wish(Some(1)).unwrap();
    assert_eq!(wish.player(One).sideboard.len(), 1);
    assert_eq!(wish.player(One).hand[0].name, "Tendrils of Agony");
    assert!(wish.player(One).hand[0].revealed_in_hand);
    assert_eq!(wish.player(One).exile[0].name, "Burning Wish");
    println!(
        "TRACE artifact-mana|wish|{}|{}",
        wish.player(One).hand[0].name,
        wish.player(One).exile[0].name
    );
}

#[test]
fn boulder_and_squelcher_trace() {
    let mut boulder = game(
        &[
            "Giant's Boulder",
            "Mountain",
            "Mountain",
            "Mountain",
            "Mountain",
            "Mountain",
            "Mountain",
            "Mountain",
        ],
        &[],
    );
    boulder.add_card_to_zone(Two, PlayerZone::Battlefield, card("Forest"));
    let forest = permanent(&boulder, Two, "Forest");
    let source = permanent(&boulder, One, "Giant's Boulder");
    boulder
        .activate_board_ability(Play {
            source,
            ability: 0,
            targets: Targets::One(forest),
        })
        .unwrap();
    assert_eq!(boulder.player(One).graveyard[0].name, "Giant's Boulder");
    boulder.resolve_stack().unwrap();
    assert_eq!(boulder.player(Two).graveyard[0].name, "Forest");
    println!(
        "TRACE artifact-mana|boulder|{}|{}",
        boulder.player(One).graveyard[0].name,
        boulder.player(Two).graveyard[0].name
    );

    let mut protected = game(
        &["Hexing Squelcher", "Mountain", "Grizzly Bears"],
        &["Lightning Bolt"],
    );
    let bear = protected
        .player(One)
        .battlefield
        .iter()
        .find(|body| body.card.name == "Grizzly Bears")
        .unwrap();
    assert_eq!(
        bear.ward_costs().map(|cost| cost.life).collect::<Vec<_>>(),
        [2]
    );
    protected.add_card_to_zone(Two, PlayerZone::Hand, card("Counterspell"));
    protected.cast_main(0, Target::Player(Two)).unwrap();
    let bolt = protected.top_spell_id().unwrap();
    protected
        .cast_without_paying(Two, 0, Target::Spell(bolt))
        .unwrap();
    protected.resolve_stack().unwrap();
    assert_eq!(protected.player(Two).life, 17);
    println!(
        "TRACE artifact-mana|squelcher|opponent-life|{}",
        protected.player(Two).life
    );
}

#[test]
fn squelcher_ward_is_paid_in_life_and_ends_when_the_source_leaves() {
    let mut game = game(&["Hexing Squelcher", "Grizzly Bears"], &[]);
    let bear = permanent(&game, One, "Grizzly Bears");
    game.add_card_to_zone(Two, PlayerZone::Hand, card("Lightning Bolt"));
    game.cast_without_paying(Two, 0, bear.target()).unwrap();
    let mut decline = game.clone();
    decline.resolve_ward(None).unwrap();
    assert_eq!(decline.stack_size(), 0);
    assert_eq!(decline.player(Two).life, 20);
    game.resolve_ward(Some(&[])).unwrap();
    assert_eq!(game.player(Two).life, 18);
    game.resolve_stack().unwrap();
    assert_eq!(game.player(One).graveyard[0].name, "Grizzly Bears");

    let source = permanent(&decline, One, "Hexing Squelcher");
    decline
        .move_from_battlefield(One, source.id, Destination::Graveyard)
        .unwrap();
    assert_eq!(decline.player(One).battlefield[0].ward_costs().count(), 0);
}

#[test]
#[ignore = "timed comparison against Java Forge"]
fn artifact_mana_benchmark() {
    let template = game(
        &["Mox Opal", "Spire of Industry", "Ornithopter", "Memnite"],
        &["Lightning Bolt", "Shock"],
    );
    for batch in 0..9 {
        let fixtures = vec![template.clone(); 100];
        let start = std::time::Instant::now();
        for mut game in fixtures {
            for _ in 0..2 {
                game.cast_main(0, Target::Player(Two)).unwrap();
                game.resolve_top().unwrap();
            }
            assert_eq!(game.player(One).life, 19);
            assert_eq!(game.player(Two).life, 15);
        }
        let elapsed = start.elapsed().as_nanos();
        if batch >= 2 {
            println!("BENCH {elapsed}");
        }
    }
}
