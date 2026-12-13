use forge_native::{
    catalog::Catalog,
    duel::parse_card,
    game::{
        Card, CastFrom, Destination, Game, Phase, Player,
        Seat::{One, Two},
        Target,
        depths::PermanentRef,
    },
    mana::Color,
};
use std::sync::OnceLock;

fn card(name: &str) -> Card<'static> {
    static DB: OnceLock<Catalog> = OnceLock::new();
    parse_card(
        DB.get_or_init(|| Catalog::installed().unwrap())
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

#[test]
fn metamorph_checks_animated_types_but_copies_only_copiable_characteristics() {
    let mut g = Game::new([
        player(&["Wastes"; 3], &["Phyrexian Metamorph", "Forest"]),
        player(&["Mishra's Factory", "Plains"], &[]),
    ]);
    g.phase = Phase::Main1;
    let factory = PermanentRef {
        controller: Two,
        id: g.player(Two).battlefield[0].id,
    };
    g.cast_main(0, Target::None).unwrap();
    assert!(g.resolve_clone(Some(factory)).is_err());
    g.activate_animation(factory).unwrap();
    g.resolve_top().unwrap();
    assert!(g.player(Two).battlefield[0].card.has_type("Artifact"));
    let mut phased = g.clone();
    phased.phase_out(factory).unwrap();
    assert!(phased.resolve_clone(Some(factory)).is_err());
    g.resolve_clone(Some(factory)).unwrap();
    let copy = g.player(One).battlefield.last().unwrap();
    assert_eq!(copy.card.name, "Mishra's Factory");
    assert!(copy.card.is_land() && copy.card.has_type("Artifact"));
    assert!(!copy.card.has_type("Creature"));
    assert!(copy.power_toughness().is_none());
    g.play_land(0).unwrap();
}

#[test]
fn permanent_copy_selectors_apply_controller_filters_and_allow_declining() {
    let mut g = Game::new([
        player(
            &["Island", "Island", "Island", "Island", "Sol Ring"],
            &["Waxen Shapethief"],
        ),
        player(&["Slippery Bogle"], &[]),
    ]);
    g.phase = Phase::Main1;
    g.cast_main(0, Target::None).unwrap();
    let enemy = PermanentRef {
        controller: Two,
        id: g.player(Two).battlefield[0].id,
    };
    let artifact = PermanentRef {
        controller: One,
        id: g.player(One).battlefield[4].id,
    };
    assert!(g.resolve_clone(Some(enemy)).is_err());
    g.resolve_clone(Some(artifact)).unwrap();
    let copy = g.player(One).battlefield.last().unwrap();
    assert_eq!(copy.card.name, "Sol Ring");
    assert!(!copy.card.has_type("Creature"));

    let mut g = Game::new([
        player(&["Island"; 3], &["Copy Land"]),
        player(&["Forest"], &[]),
    ]);
    g.phase = Phase::Main1;
    g.cast_main(0, Target::None).unwrap();
    let mut declined = g.clone();
    declined.resolve_clone(None).unwrap();
    let original = declined.player(One).battlefield.last().unwrap();
    assert_eq!(original.card.name, "Copy Land");
    assert!(!original.card.is_land());
    let land = PermanentRef {
        controller: Two,
        id: g.player(Two).battlefield[0].id,
    };
    g.resolve_clone(Some(land)).unwrap();
    let copy = g.player(One).battlefield.last().unwrap();
    assert!(copy.card.has_type("Enchantment") && copy.card.is_land());
    assert!(copy.card.has_type("Forest"));
}

#[test]
fn mirrormade_enters_attached_without_targeting_and_can_choose_another_host() {
    let mut g = Game::new([
        player(&["Island", "Island", "Island"], &["Pacifism", "Mirrormade"]),
        player(&["Grizzly Bears", "Slippery Bogle"], &[]),
    ]);
    g.phase = Phase::Main1;
    let bear = PermanentRef {
        controller: Two,
        id: g.player(Two).battlefield[0].id,
    };
    let bogle = PermanentRef {
        controller: Two,
        id: g.player(Two).battlefield[1].id,
    };
    let island = PermanentRef {
        controller: One,
        id: g.player(One).battlefield[0].id,
    };
    g.cast_without_paying(One, 0, bear.target()).unwrap();
    g.resolve_top().unwrap();
    let aura = PermanentRef {
        controller: One,
        id: g.player(One).battlefield.last().unwrap().id,
    };
    g.cast_main(0, Target::None).unwrap();
    assert!(g.resolve_clone_attached(aura, island.target()).is_err());
    let mut auto = g.clone();
    auto.resolve_top().unwrap();
    assert!(
        auto.player(One)
            .battlefield
            .last()
            .unwrap()
            .enchanted
            .is_some()
    );
    g.resolve_clone_attached(aura, bogle.target()).unwrap();
    let copy = g.player(One).battlefield.last().unwrap();
    assert_eq!(copy.card.name, "Pacifism");
    assert_eq!(copy.enchanted, Some(bogle));
    let id = copy.id;
    g.move_from_battlefield(One, id, Destination::Hand).unwrap();
    assert_eq!(g.player(One).hand[0].name, "Mirrormade");
    assert!(g.player(One).hand[0].aura.is_none());
}

#[test]
fn the_battlecrier_discount_counts_current_power_and_can_buy_more_x_than_available_lands() {
    let mut g = Game::new([
        player(
            &[
                "Mountain",
                "Temur Battlecrier",
                "Colossal Dreadmaw",
                "Serra Angel",
                "Shivan Dragon",
            ],
            &["Devastating Onslaught"],
        ),
        Player::default(),
    ]);
    g.phase = Phase::Main1;
    let target = Target::Creature {
        controller: One,
        id: g.player(One).battlefield[2].id,
    };
    let from = CastFrom::Hand(0);
    assert_eq!(g.ai_x(from, target), 2);
    let id = g.player(One).battlefield.last().unwrap().id;
    g.move_from_battlefield(One, id, Destination::Hand).unwrap();
    assert_eq!(g.ai_x(from, target), 1);
    assert!(g.cast_from_x(from, target, 2).is_err());
    g.cast_from_x(from, target, 1).unwrap();
    g.resolve_top().unwrap();
    assert_eq!(
        g.player(One)
            .battlefield
            .iter()
            .filter(|b| b.card.is_token && b.has_haste())
            .count(),
        1
    );
}

#[test]
fn a_battlecrier_discounts_only_its_controllers_turn_and_preserves_colored_costs() {
    let mut g = Game::new([
        player(
            &["Island", "Temur Battlecrier", "Colossal Dreadmaw"],
            &["Cancel", "Mana Leak"],
        ),
        player(&["Mountain"], &["Lightning Bolt"]),
    ]);
    g.phase = Phase::Main2;
    g.active = Two;
    g.cast_from(CastFrom::Hand(0), Target::Player(One)).unwrap();
    let target = Target::Spell(g.top_spell_id().unwrap());
    assert!(
        g.cast_with_priority(One, CastFrom::Hand(1), target, 0)
            .is_err()
    );
    g.active = One;
    assert!(
        g.cast_with_priority(One, CastFrom::Hand(0), target, 0)
            .is_err()
    );
    g.cast_with_priority(One, CastFrom::Hand(1), target, 0)
        .unwrap();
}

#[test]
fn trailblazer_chooses_a_real_color_when_the_entry_trigger_resolves() {
    let mut g = Game::new([
        player(
            &["Forest", "Forest", "Forest"],
            &["Outcaster Trailblazer", "Lightning Bolt"],
        ),
        Player::default(),
    ]);
    g.phase = Phase::Main1;
    g.cast_from(CastFrom::Hand(0), Target::None).unwrap();
    g.resolve_top().unwrap();
    assert_eq!(g.stack_size(), 1);
    assert!(g.player(One).mana_pool.is_empty());
    assert!(g.resolve_choosing_color(Color::Colorless).is_err());
    g.resolve_choosing_color(Color::Red).unwrap();
    assert_eq!(g.player(One).mana_pool, vec![8]);
    g.cast_from(CastFrom::Hand(0), Target::Player(Two)).unwrap();
    g.resolve_stack().unwrap();
    assert_eq!(g.player(Two).life, 17);
    assert!(g.player(One).mana_pool.is_empty());
}

#[test]
fn spark_double_offers_only_controlled_creatures_and_walkers_without_targeting() {
    use forge_native::game::depths::PermanentRef;
    let mut g = Game::new([
        player(
            &[
                "Island",
                "Island",
                "Island",
                "Island",
                "Jace Beleren",
                "Runeclaw Bear",
            ],
            &["Spark Double"],
        ),
        player(&["Hill Giant"], &[]),
    ]);
    g.phase = Phase::Main1;
    g.cast_main(0, Target::None).unwrap();
    let choose = |seat, id| {
        Some(PermanentRef {
            controller: seat,
            id,
        })
    };
    assert!(
        g.resolve_clone(choose(Two, g.player(Two).battlefield[0].id))
            .is_err()
    );
    assert!(
        g.resolve_clone(choose(One, g.player(One).battlefield[0].id))
            .is_err()
    );
    assert_eq!(g.stack_size(), 1);
    let mut declined = g.clone();
    declined.resolve_clone(None).unwrap();
    assert!(
        declined
            .player(One)
            .graveyard
            .iter()
            .any(|c| c.name == "Spark Double")
    );
    g.resolve_clone(choose(One, g.player(One).battlefield[4].id))
        .unwrap();
    let copied = g.player(One).battlefield.last().unwrap();
    assert_eq!(
        (
            copied.card.name,
            copied.loyalty_counters,
            copied.plus_one_counters
        ),
        ("Jace Beleren", 4, 0)
    );
    assert!(copied.is_cloned() && !copied.card.legendary);
}

#[test]
fn gideon_loyalty_grants_the_chosen_keyword_until_cleanup() {
    use forge_native::game::{
        depths::PermanentRef,
        loyalty::{self, CombatKeyword, Targets},
    };
    let mut g = Game::new([
        player(&["Gideon Blackblade", "Runeclaw Bear"], &[]),
        player(&["Runeclaw Bear"], &[]),
    ]);
    g.phase = Phase::Main1;
    g.check_state_effects();
    let host = g.player(One).battlefield[0].id;
    let bear = PermanentRef {
        controller: One,
        id: g.player(One).battlefield[1].id,
    };
    let ability = |r| loyalty::Play {
        source: host,
        ability: 0,
        x: 0,
        targets: Targets::Permanent(r),
    };
    for excluded in [
        PermanentRef {
            controller: One,
            id: host,
        },
        PermanentRef {
            controller: Two,
            id: g.player(Two).battlefield[0].id,
        },
    ] {
        assert!(g.activate_loyalty(One, ability(excluded)).is_err());
    }
    g.activate_loyalty(One, ability(bear)).unwrap();
    for keyword in [
        CombatKeyword::Vigilance,
        CombatKeyword::Lifelink,
        CombatKeyword::Indestructible,
    ] {
        let mut branch = g.clone();
        branch.resolve_loyalty_combat_keyword(keyword).unwrap();
        let body = &branch.player(One).battlefield[1];
        assert_eq!(body.has_vigilance(), keyword == CombatKeyword::Vigilance);
        assert_eq!(
            body.lifelink_instances() != 0,
            keyword == CombatKeyword::Lifelink
        );
        assert_eq!(
            body.has_indestructible(),
            keyword == CombatKeyword::Indestructible
        );
        branch.phase = Phase::End;
        branch.advance().unwrap();
        let body = &branch.player(One).battlefield[1];
        assert!(
            !body.has_vigilance() && body.lifelink_instances() == 0 && !body.has_indestructible()
        );
    }
    let mut removed = g.clone();
    removed
        .move_from_battlefield(One, bear.id, Destination::Hand)
        .unwrap();
    removed.resolve_stack().unwrap();
    assert_eq!(removed.player(One).battlefield[0].loyalty_counters, 5);
}

#[test]
fn gideons_creature_form_follows_its_current_controller() {
    let mut g = Game::with_starting_player(
        [
            player(&["Gideon Blackblade"], &[]),
            player(&["Island"; 6], &["Confiscate"]),
        ],
        Two,
    );
    g.phase = Phase::Main1;
    g.check_state_effects();
    let id = g.player(One).battlefield[0].id;
    assert!(!g.player(One).battlefield[0].card.has_type("Creature"));
    g.cast_main(
        0,
        Target::Creature {
            controller: One,
            id,
        },
    )
    .unwrap();
    g.resolve_stack().unwrap();
    let gideon = "Gideon Blackblade";
    assert!(
        g.player(Two)
            .battlefield
            .iter()
            .find(|b| b.card.name == gideon)
            .unwrap()
            .has_indestructible()
    );
    g.active = One;
    g.check_state_effects();
    assert!(
        g.player(Two)
            .battlefield
            .iter()
            .find(|b| b.card.name == gideon)
            .unwrap()
            .power_toughness()
            .is_none()
    );
    let aura = g
        .player(Two)
        .battlefield
        .iter()
        .find(|b| b.card.name == "Confiscate")
        .unwrap()
        .id;
    g.move_from_battlefield(Two, aura, Destination::Graveyard)
        .unwrap();
    g.check_state_effects();
    assert_eq!(g.player(One).battlefield[0].power_toughness(), Some((4, 4)));
}
