use forge_native::{
    catalog::Catalog,
    duel::parse_card,
    game::{
        Card, CastFrom, Destination, Game, Phase, Player, Seat,
        Seat::{One, Two},
        SpellMana, Target,
        card_identity::PlayerZone,
        cauldron::GraveyardCard,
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

fn body<'g>(g: &'g Game<'static>, r: PermanentRef) -> &'g forge_native::game::InPlay<'static> {
    g.player(r.controller)
        .battlefield
        .iter()
        .find(|b| b.id == r.id)
        .unwrap()
}

fn battlefield(g: &Game, seat: Seat, name: &str) -> PermanentRef {
    let b = g
        .player(seat)
        .battlefield
        .iter()
        .find(|b| b.card.name == name)
        .unwrap();
    PermanentRef {
        controller: seat,
        id: b.id,
    }
}

fn game(own: &[&str], opposing: &[&str]) -> Game<'static> {
    let mut g = Game::new([Player::default(), Player::default()]);
    for (seat, names) in [(One, own), (Two, opposing)] {
        for name in names {
            g.add_card_to_zone(seat, PlayerZone::Battlefield, card(name));
        }
    }
    g.phase = Phase::Main1;
    g
}

#[test]
fn choose_a_partner_at_resolution_and_keep_both_physical_identities_after_blink() {
    let mut g = game(
        &[
            "Graf Rats",
            "Midnight Scavengers",
            "Plains",
            "Plains",
            "Plains",
            "Plains",
        ],
        &[],
    );
    let rats = g.player(One).battlefield[0].card.game_id;
    let original_partner = g.player(One).battlefield[1].card.game_id;
    let chosen = g.add_card_to_zone(One, PlayerZone::Battlefield, card("Midnight Scavengers"));
    let id = g.player(One).battlefield.last().unwrap().id;
    g.advance().unwrap();
    assert!(g.resolve_meld_with(0).is_err());
    assert_eq!(g.stack_size(), 1);
    g.resolve_meld_with(id).unwrap();
    g.resolve_stack().unwrap();
    let host = battlefield(&g, One, "Chittering Host");
    let b = body(&g, host);
    assert_eq!(b.card.game_id, rats);
    assert_eq!(b.meld_partner(), Some(chosen));
    assert_eq!(b.mutation_count(), 0);
    assert_eq!(g.merged_zone(One).count(), 0);
    let remaining = body(&g, battlefield(&g, One, "Midnight Scavengers"));
    assert_eq!(remaining.card.game_id, original_partner);
    assert_eq!(remaining.power_toughness(), Some((4, 3)));
    g.add_card_to_zone(One, PlayerZone::Hand, card("Restoration Angel"));
    g.cast_from(CastFrom::Hand(0), Target::None).unwrap();
    g.resolve_top().unwrap();
    g.choose_blink_target(host).unwrap();
    g.resolve_stack().unwrap();
    let field = &g.player(One).battlefield;
    assert!(!field.iter().any(|b| b.meld_partner().is_some()));
    for id in [rats, Some(chosen), original_partner] {
        assert_eq!(field.iter().filter(|b| b.card.game_id == id).count(), 1);
    }
    assert!(g.player(One).exile.is_empty());
}

#[test]
fn a_cloned_partner_is_exiled_as_its_own_card() {
    let mut g = game(
        &["Graf Rats", "Island", "Island", "Island", "Island"],
        &["Midnight Scavengers"],
    );
    g.add_card_to_zone(One, PlayerZone::Hand, card("Clone"));
    g.cast_from(CastFrom::Hand(0), Target::None).unwrap();
    g.resolve_clone(Some(battlefield(&g, Two, "Midnight Scavengers")))
        .unwrap();
    g.resolve_stack().unwrap();
    g.advance().unwrap();
    assert_eq!(g.stack_size(), 1);
    g.resolve_stack().unwrap();
    let mut names: Vec<_> = g.player(One).exile.iter().map(|c| c.name).collect();
    names.sort_unstable();
    assert_eq!(names, ["Clone", "Graf Rats"]);
    assert!(
        g.player(One)
            .battlefield
            .iter()
            .all(|b| b.meld_partner().is_none())
    );
}

#[test]
fn a_stolen_partner_cannot_meld() {
    let mut g = game(
        &["Graf Rats", "Mountain", "Mountain", "Mountain"],
        &["Midnight Scavengers"],
    );
    g.add_card_to_zone(One, PlayerZone::Hand, card("Act of Treason"));
    g.cast_from(
        CastFrom::Hand(0),
        battlefield(&g, Two, "Midnight Scavengers").target(),
    )
    .unwrap();
    g.resolve_stack().unwrap();
    assert_eq!(
        body(&g, battlefield(&g, One, "Midnight Scavengers"))
            .card
            .owner,
        Some(Two)
    );
    g.advance().unwrap();
    assert_eq!(g.stack_size(), 0);
}

#[test]
fn mutating_a_melded_host_tracks_one_mutation_and_splits_three_cards() {
    for top in [true, false] {
        let mut g = game(
            &[
                "Graf Rats",
                "Midnight Scavengers",
                "Forest",
                "Forest",
                "Forest",
            ],
            &[],
        );
        g.advance().unwrap();
        g.resolve_stack().unwrap();
        let host = battlefield(&g, One, "Chittering Host");
        g.phase = Phase::Main2;
        let gem = g.add_card_to_zone(One, PlayerZone::Hand, card("Gemrazer"));
        g.cast_from_with_mana(One, CastFrom::Hand(0), host.target(), 0, SpellMana::Mutate)
            .unwrap();
        g.resolve_mutate(top).unwrap();
        g.resolve_stack().unwrap();
        let b = body(&g, host);
        assert_eq!(b.merged_cards().len(), 3);
        assert!(b.meld_partner().is_some());
        assert_eq!(b.mutation_count(), 1);
        assert_eq!(b.card.printed_mana_value(), if top { 4 } else { 7 });
        assert_eq!(
            g.merged_zone(One).map(|c| c.game_id).collect::<Vec<_>>(),
            [Some(gem)]
        );
        g.move_from_battlefield(One, host.id, Destination::Graveyard)
            .unwrap();
        let mut names: Vec<_> = g.player(One).graveyard.iter().map(|c| c.name).collect();
        names.sort_unstable();
        assert_eq!(names, ["Gemrazer", "Graf Rats", "Midnight Scavengers"]);
    }
}

#[test]
fn brunas_controller_can_choose_or_decline_an_eligible_target() {
    for accept in [true, false] {
        let mut g = game(&["Plains"; 7], &[]);
        let mut add = |seat, name| {
            let id = g.add_card_to_zone(seat, PlayerZone::Graveyard, card(name));
            GraveyardCard {
                owner: seat,
                id: g.card_by_id(id).unwrap().graveyard_id.unwrap(),
            }
        };
        let human = add(One, "Midnight Scavengers");
        let angel = add(One, "Serra Angel");
        let bear = add(One, "Grizzly Bears");
        let enemy = add(Two, "Serra Angel");
        g.add_card_to_zone(One, PlayerZone::Hand, card("Bruna, the Fading Light"));
        g.cast_from(CastFrom::Hand(0), Target::None).unwrap();
        assert!(g.choose_triggered_recovery_target(Some(bear)).is_err());
        assert!(g.choose_triggered_recovery_target(Some(enemy)).is_err());
        assert!(g.choose_triggered_recovery_target(None).is_err());
        g.choose_triggered_recovery_target(Some(angel)).unwrap();
        g.choose_triggered_recovery_target(Some(human)).unwrap();
        if !accept {
            g.decline_triggered_recovery().unwrap();
        }
        g.resolve_stack().unwrap();
        let p = g.player(One);
        assert_eq!(
            p.battlefield
                .iter()
                .any(|b| b.card.name == "Midnight Scavengers"),
            accept
        );
        assert!(
            p.battlefield
                .iter()
                .any(|b| b.card.name == "Bruna, the Fading Light")
        );
        assert!(p.graveyard.iter().any(|c| c.graveyard_id == Some(angel.id)));
    }
}

#[test]
fn either_half_can_be_the_commander_and_only_that_card_returns_to_command() {
    for (leader, other) in [
        ("Gisela, the Broken Blade", "Bruna, the Fading Light"),
        ("Bruna, the Fading Light", "Gisela, the Broken Blade"),
    ] {
        let mut p = Player::default();
        p.put_in_play(card(other));
        for _ in 0..7 {
            p.put_in_play(card("Plains"));
        }
        let mut g = Game::commander_game(
            [p, Player::default()],
            [vec![card(leader)], vec![card("Isamaru, Hound of Konda")]],
        )
        .unwrap();
        let commander = g.player(One).command_zone[0].commander.unwrap();
        let physical = g.player(One).command_zone[0].game_id;
        g.phase = Phase::Main1;
        g.cast_from(CastFrom::Command(0), Target::None).unwrap();
        g.resolve_stack().unwrap();
        g.phase = Phase::Main2;
        g.advance().unwrap();
        g.resolve_stack().unwrap();
        let combined = battlefield(&g, One, "Brisela, Voice of Nightmares");
        assert_eq!(body(&g, combined).card.commander, Some(commander));
        assert!(g.player(One).command_zone.is_empty());
        g.move_from_battlefield(One, combined.id, Destination::Graveyard)
            .unwrap();
        let p = g.player(One);
        assert_eq!(p.command_zone.len(), 1);
        assert_eq!(p.command_zone[0].game_id, physical);
        assert_eq!(p.command_zone[0].name, leader);
        assert_eq!(p.graveyard.len(), 1);
        assert_eq!(p.graveyard[0].name, other);
        assert!(p.graveyard[0].commander.is_none());
    }
}

#[test]
fn the_battlements_spend_five_mana_and_tap_separately_and_the_ai_waits_for_a_partner() {
    use forge_native::game::board_ability::{Play, Targets};
    let mut g = game(
        &[
            "Hanweir Battlements",
            "Mountain",
            "Mountain",
            "Mountain",
            "Mountain",
        ],
        &[],
    );
    let land = battlefield(&g, One, "Hanweir Battlements");
    let activate = Play {
        source: land,
        ability: 1,
        targets: Targets::All,
    };
    assert!(g.activate_board_ability(activate).is_err());
    assert!(g.player(One).battlefield.iter().all(|b| !b.tapped));
    g.add_card_to_zone(One, PlayerZone::Battlefield, card("Mountain"));
    assert_eq!(
        g.board_activation_problem(One, land, 1),
        Some("missing-meld-partner")
    );
    assert!(g.preferred_board_ability(One).is_none());
    let mut with_partner = g.clone();
    g.activate_board_ability(activate).unwrap();
    assert!(g.player(One).battlefield.iter().all(|b| b.tapped));
    g.resolve_stack().unwrap();
    assert!(g.player(One).battlefield.iter().any(|b| b.id == land.id));

    with_partner.add_card_to_zone(One, PlayerZone::Battlefield, card("Hanweir Garrison"));
    assert_eq!(with_partner.board_activation_problem(One, land, 1), None);
    assert_eq!(with_partner.preferred_board_ability(One), Some(activate));
    with_partner.activate_board_ability(activate).unwrap();
    with_partner.resolve_stack().unwrap();
    let joined = battlefield(&with_partner, One, "Hanweir, the Writhing Township");
    assert!(body(&with_partner, joined).meld_partner().is_some());
}

#[test]
fn the_garrisons_attacking_tokens_are_mandatory_and_can_attack_different_defenders() {
    let mut p = Player::default();
    p.put_in_play(card("Hanweir Garrison"));
    p.put_in_play(card("Doubling Season"));
    let mut q = Player::default();
    q.put_in_play(card("Jace Beleren"));
    let mut g = Game::new([p, q]);
    g.phase = Phase::Main1;
    g.advance().unwrap();
    g.declare_attackers(&[0], |_| true).unwrap();
    assert!(g.resolve_optional_tokens(false).is_err());
    assert_eq!(g.stack_size(), 1);
    let walker = g.player(Two).battlefield[0].id;
    assert!(g.resolve_attacking_tokens_at(&[Some(walker)]).is_err());
    g.resolve_attacking_tokens_at(&[None, Some(walker), None, Some(walker)])
        .unwrap();
    let tokens: Vec<_> = g
        .player(One)
        .battlefield
        .iter()
        .filter(|b| b.card.is_token)
        .collect();
    assert_eq!(tokens.len(), 4);
    assert!(
        tokens
            .iter()
            .all(|b| b.is_attacking() && b.tapped && b.card.has_type("Human"))
    );
    let attacks: Vec<_> = g
        .player(One)
        .battlefield
        .iter()
        .enumerate()
        .filter(|(_, b)| b.is_attacking())
        .map(|(attacker, _)| forge_native::game::Attack {
            attacker,
            blockers: vec![],
        })
        .collect();
    g.finish_declared_blocks(&attacks).unwrap();
    assert_eq!(g.player(Two).life, 16);
    assert_eq!(g.player(Two).battlefield[0].loyalty_counters, 1);
}

const URZA: &str = "Urza, Lord Protector";
const STONE: &str = "The Mightstone and Weakstone";
const WALKER: &str = "Urza, Planeswalker";

#[test]
fn the_stones_entry_modes_lock_targets_and_allow_a_response() {
    use forge_native::game::modal::ModeChoice;
    let mut g = game(&["Plains"; 5], &["Spectral Snatcher", "Serra Angel"]);
    for name in ["Island", "Forest", "Mountain"] {
        g.add_card_to_zone(One, PlayerZone::Library, card(name));
    }
    g.add_card_to_zone(One, PlayerZone::Hand, card(STONE));
    g.cast_from(CastFrom::Hand(0), Target::None).unwrap();
    g.resolve_top().unwrap();
    let angel = battlefield(&g, Two, "Serra Angel");
    let snatcher = battlefield(&g, Two, "Spectral Snatcher");
    let draw = ModeChoice::untargeted(0);
    let shrink = |r: PermanentRef| {
        ModeChoice::targeted(
            1,
            Target::Creature {
                controller: r.controller,
                id: r.id,
            },
        )
    };
    assert!(
        g.choose_entry_modes(&[draw.clone(), shrink(angel)])
            .is_err()
    );
    assert!(g.choose_entry_modes(&[ModeChoice::untargeted(1)]).is_err());
    g.choose_entry_modes(&[shrink(snatcher)]).unwrap();
    assert_eq!(g.stack_size(), 2);
    g.choose_entry_modes(std::slice::from_ref(&draw)).unwrap();
    assert_eq!(g.stack_size(), 1);
    let mut draw_game = g.clone();
    draw_game.resolve_stack().unwrap();
    assert_eq!(draw_game.player(One).hand.len(), 2);
    assert_eq!(draw_game.player(Two).battlefield.len(), 2);
    g.choose_entry_modes(&[shrink(angel)]).unwrap();
    let mut missing = g.clone();
    missing
        .move_from_battlefield(Two, angel.id, Destination::Hand)
        .unwrap();
    missing.resolve_stack().unwrap();
    assert!(missing.player(One).hand.is_empty());
    assert_eq!(missing.player(Two).hand[0].name, "Serra Angel");
    let mut countered = g.clone();
    let trigger = countered.abilities_on_stack().last().unwrap().id;
    countered.add_card_to_zone(Two, PlayerZone::Hand, card("Stifle"));
    countered
        .cast_without_paying(Two, 0, Target::Ability(trigger))
        .unwrap();
    assert!(countered.choose_entry_modes(&[draw]).is_err());
    countered.resolve_stack().unwrap();
    assert_eq!(countered.player(Two).battlefield.len(), 2);
    let stone = battlefield(&g, One, STONE);
    g.move_from_battlefield(One, stone.id, Destination::Hand)
        .unwrap();
    g.resolve_stack().unwrap();
    assert_eq!(g.player(Two).graveyard[0].name, "Serra Angel");
    assert_eq!(g.player(One).hand[0].name, STONE);
}

fn urza_game() -> Game<'static> {
    let mut g = game(
        &[URZA, STONE, "Sol Ring", "Plains", "Plains", "Plains"],
        &["Grizzly Bears", "Forest"],
    );
    for seat in [One, Two] {
        for _ in 0..16 {
            g.add_card_to_zone(seat, PlayerZone::Library, card("Island"));
        }
    }
    g
}

fn meld_urza(g: &mut Game<'static>) {
    use forge_native::game::board_ability::{Play, Targets};
    let play = Play {
        source: battlefield(g, One, URZA),
        ability: 0,
        targets: Targets::All,
    };
    g.activate_board_ability(play).unwrap();
    g.resolve_stack().unwrap();
}
fn loyalty(g: &Game, ability: usize) -> forge_native::game::loyalty::Play {
    forge_native::game::loyalty::Play {
        source: g
            .player(One)
            .battlefield
            .iter()
            .find(|b| b.card.name == WALKER)
            .unwrap()
            .id,
        ability,
        x: 0,
        targets: forge_native::game::loyalty::Targets::None,
    }
}

#[test]
fn urzas_activation_limit_follows_the_battlefield_object_and_counts_countered_abilities() {
    use forge_native::game::board_ability::{Play, Targets};
    let mut g = urza_game();
    let play = Play {
        source: battlefield(&g, One, URZA),
        ability: 0,
        targets: Targets::All,
    };
    g.phase = Phase::Upkeep;
    assert!(g.activate_board_ability(play).is_err());
    assert!(g.player(One).battlefield.iter().all(|b| !b.tapped));
    g.phase = Phase::Main1;
    let front = body(&g, play.source).card.game_id;
    meld_urza(&mut g);
    let walker = battlefield(&g, One, WALKER);
    assert_eq!(body(&g, walker).card.game_id, front);
    assert_eq!(body(&g, walker).loyalty_counters, 7);
    assert_eq!(body(&g, walker).card.printed_mana_value(), 8);
    let plus = loyalty(&g, 0);
    g.activate_loyalty(One, plus).unwrap();
    let id = g.abilities_on_stack().last().unwrap().id;
    g.add_card_to_zone(Two, PlayerZone::Hand, card("Stifle"));
    g.cast_without_paying(Two, 0, Target::Ability(id)).unwrap();
    g.resolve_stack().unwrap();
    assert_eq!(g.player(One).life, 20);
    assert_eq!(body(&g, walker).loyalty_counters, 9);
    g.activate_loyalty(One, plus).unwrap();
    g.resolve_stack().unwrap();
    assert_eq!(g.player(One).life, 22);
    assert_eq!(g.loyalty_activations_this_turn(One, walker.id), 2);
    assert!(g.activate_loyalty(One, loyalty(&g, 2)).is_err());
    g.move_from_battlefield(One, walker.id, Destination::Hand)
        .unwrap();
    for name in [URZA, STONE] {
        assert!(g.player(One).hand.iter().any(|c| c.name == name));
    }
    g.add_card_to_zone(One, PlayerZone::Hand, card("Mind Stone"));
    let index = g
        .player(One)
        .hand
        .iter()
        .position(|c| c.name == "Mind Stone")
        .unwrap();
    let mut future = g.clone();
    g.cast_from(CastFrom::Hand(index), Target::None).unwrap();
    g.resolve_stack().unwrap();
    future.phase = Phase::End;
    future.advance().unwrap();
    future.phase = Phase::Main2;
    assert!(
        future
            .cast_from(CastFrom::Hand(index), Target::None)
            .is_err()
    );
}

#[test]
fn urza_loots_using_the_hand_after_the_draw_and_resets_at_the_next_turn() {
    let mut g = urza_game();
    meld_urza(&mut g);
    let loot = loyalty(&g, 1);
    g.activate_loyalty(One, loot).unwrap();
    assert!(
        g.resolve_top_choosing_discards(|_, _| vec![usize::MAX])
            .is_err()
    );
    assert_eq!(g.stack_size(), 1);
    assert_eq!(g.player(One).library.len(), 16);
    g.resolve_top_choosing_discards(|hand, n| {
        assert_eq!((hand.len(), n), (2, 1));
        vec![1]
    })
    .unwrap();
    assert_eq!(g.player(One).graveyard.len(), 1);
    let tokens = loyalty(&g, 2);
    g.activate_loyalty(One, tokens).unwrap();
    g.resolve_stack().unwrap();
    assert_eq!(
        g.player(One)
            .battlefield
            .iter()
            .filter(|b| b.card.is_token && b.card.has_type("Artifact"))
            .count(),
        2
    );
    assert!(!g.can_activate_loyalty(One, tokens));
    let initial = g.turn;
    while g.turn == initial || g.active != One || g.phase != Phase::Main1 {
        g.advance().unwrap();
        g.resolve_stack().unwrap();
    }
    assert_eq!(g.loyalty_activations_this_turn(One, tokens.source), 0);
    assert!(g.can_activate_loyalty(One, tokens));
}

const TITANIA: &str = "Titania, Voice of Gaea";
const ARGOTH: &str = "Argoth, Sanctum of Nature";
const AVATAR: &str = "Titania, Gaea Incarnate";

fn titania_upkeep() -> Game<'static> {
    let mut p = Player::default();
    for name in [TITANIA, ARGOTH, "Forest", "Forest", "Forest", "Forest"] {
        p.put_in_play(card(name));
    }
    for name in ["Mountain", "Swamp", "Forest", "Plains", "Grizzly Bears"] {
        p.graveyard.push(card(name));
    }
    let mut q = Player::default();
    q.put_in_play(card("Island"));
    q.graveyard.push(card("Forest"));
    Game::new([p, q])
}

#[test]
fn titania_rechecks_the_four_lands_and_returns_only_her_controllers_lands_tapped() {
    let mut g = titania_upkeep();
    assert_eq!(g.stack_size(), 1);
    let mut missing = g.clone();
    missing.exile_from_graveyard(One, 0).unwrap();
    missing.resolve_stack().unwrap();
    assert_eq!(
        missing
            .player(One)
            .battlefield
            .iter()
            .filter(|b| b.card.name == TITANIA || b.card.name == ARGOTH)
            .count(),
        2
    );
    let mut interrupted = g.clone();
    interrupted.resolve_top().unwrap();
    let avatar = battlefield(&interrupted, One, AVATAR);
    assert_eq!(body(&interrupted, avatar).power_toughness(), Some((4, 4)));
    let trigger = interrupted.abilities_on_stack().last().unwrap().id;
    interrupted.add_card_to_zone(Two, PlayerZone::Hand, card("Stifle"));
    interrupted
        .cast_with_priority(Two, CastFrom::Hand(0), Target::Ability(trigger), 0)
        .unwrap();
    interrupted.resolve_stack().unwrap();
    assert_eq!(body(&interrupted, avatar).power_toughness(), Some((4, 4)));
    assert_eq!(interrupted.player(One).graveyard.len(), 5);
    g.resolve_stack().unwrap();
    let avatar = battlefield(&g, One, AVATAR);
    assert_eq!(body(&g, avatar).power_toughness(), Some((8, 8)));
    assert_eq!(
        g.player(One)
            .battlefield
            .iter()
            .filter(|b| b.card.is_land() && b.tapped)
            .count(),
        4
    );
    assert_eq!(g.player(One).graveyard.len(), 1);
    assert_eq!(g.player(Two).graveyard.len(), 1);
    g.move_from_battlefield(One, avatar.id, Destination::Hand)
        .unwrap();
    assert_eq!(g.player(One).hand.len(), 2);
    for name in [TITANIA, ARGOTH] {
        assert!(g.player(One).hand.iter().any(|c| c.name == name));
    }
}

#[test]
fn titanias_land_animation_lasts_across_cleanup_and_keeps_mana_production() {
    use forge_native::game::board_ability::{Play, Targets};
    use forge_native::mana::Color;
    let mut g = titania_upkeep();
    g.resolve_stack().unwrap();
    g.phase = Phase::Main1;
    let land = battlefield(&g, One, "Mountain");
    let host = battlefield(&g, One, AVATAR);
    let play = Play {
        source: host,
        ability: 0,
        targets: Targets::One(land),
    };
    g.activate_board_ability(play).unwrap();
    g.resolve_stack().unwrap();
    let animated = body(&g, land);
    assert!(animated.card.has_type("Elemental") && animated.card.is_land() && animated.has_haste());
    assert_eq!(animated.power_toughness(), Some((4, 4)));
    g.move_from_battlefield(One, host.id, Destination::Hand)
        .unwrap();
    g.phase = Phase::End;
    g.advance().unwrap();
    let animated = body(&g, land);
    assert_eq!(animated.power_toughness(), Some((4, 4)));
    assert!(animated.has_haste());
    g.phase = Phase::End;
    g.advance().unwrap();
    g.activate_mana(One, land.id, Color::Red, None).unwrap();
    assert!(body(&g, land).tapped);
}

#[test]
fn argoth_requires_sorcery_timing_and_titania_observes_one_graveyard_event_per_batch() {
    let mut g = game(
        &[TITANIA, ARGOTH, "Forest", "Forest", "Forest", "Forest"],
        &[],
    );
    for name in ["Forest", "Forest", "Mountain", "Forest"] {
        g.add_card_to_zone(One, PlayerZone::Library, card(name));
    }
    let land = battlefield(&g, One, ARGOTH);
    g.phase = Phase::Combat;
    assert!(!g.can_activate_tokens(One, land.id));
    assert!(g.activate_tokens(One, land.id).is_err());
    assert!(g.player(One).battlefield.iter().all(|b| !b.tapped));
    g.phase = Phase::Main1;
    g.activate_tokens(One, land.id).unwrap();
    assert!(!g.can_activate_tokens(One, land.id));
    g.resolve_top().unwrap();
    assert_eq!(g.player(One).graveyard.len(), 3);
    assert_eq!(g.player(One).life, 20);
    assert_eq!(g.stack_size(), 1);
    g.resolve_stack().unwrap();
    assert_eq!(g.player(One).life, 22);
    g.add_card_to_zone(One, PlayerZone::Hand, card("Tome Scour"));
    g.cast_without_paying(One, 0, Target::Player(One)).unwrap();
    g.resolve_stack().unwrap();
    assert_eq!(g.player(One).life, 24);
    assert_eq!(
        g.player(One)
            .battlefield
            .iter()
            .filter(|b| b.card.is_token && b.card.has_type("Bear"))
            .count(),
        1
    );
}
