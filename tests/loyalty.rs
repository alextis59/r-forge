use forge_native::{
    catalog::Catalog,
    duel::parse_card,
    game::{
        Card, CastFrom, Destination, Game, Phase, Player,
        Seat::{One, Two},
        Target,
        card_identity::PlayerZone,
        depths::PermanentRef,
        loyalty::{LossChoice, OptionalChoice, Play, Targets},
    },
};
use std::sync::OnceLock;

fn card(name: &str) -> Card<'static> {
    static CAT: OnceLock<Catalog> = OnceLock::new();
    parse_card(
        CAT.get_or_init(|| Catalog::installed().unwrap())
            .get(name)
            .unwrap(),
    )
    .unwrap()
}
fn sorin() -> (Game<'static>, u64) {
    let mut p = Player::default();
    p.put_in_play(card("Sorin, Imperious Bloodlord"));
    p.put_in_play(card("Barony Vampire"));
    p.library = vec![card("Forest"); 5];
    let mut q = Player::default();
    q.library.clone_from(&p.library);
    q.put_in_play(card("Island"));
    q.put_in_play(card("Grizzly Bears"));
    let mut g = Game::new([p, q]);
    g.phase = Phase::Main1;
    let host = g.player(One).battlefield[0].id;
    (g, host)
}
fn play(source: u64, ability: usize, targets: Targets) -> Play {
    Play {
        source,
        ability,
        x: 0,
        targets,
    }
}

fn torch(top: Option<&str>, lands: &[&str], loyalty: u16) -> (Game<'static>, u64) {
    let mut p = Player::default();
    p.put_in_play(card("Chandra, Torch of Defiance"));
    p.battlefield[0].loyalty_counters = loyalty;
    for land in lands {
        p.put_in_play(card(land));
    }
    if let Some(name) = top {
        p.library.push(card(name));
    }
    let mut g = Game::new([p, Player::default()]);
    g.phase = Phase::Main2;
    let host = g.player(One).battlefield[0].id;
    (g, host)
}

fn walker_board(
    name: &str,
    loyalty: u16,
    mut p: Player<'static>,
    q: Player<'static>,
) -> (Game<'static>, u64) {
    p.put_in_play(card(name));
    p.battlefield.last_mut().unwrap().loyalty_counters = loyalty;
    let mut g = Game::new([p, q]);
    g.phase = Phase::Main2;
    let id = g.player(One).battlefield.last().unwrap().id;
    (g, id)
}

#[test]
fn liliana_returns_only_a_nonlegendary_creature_at_the_paid_mana_value() {
    let mut p = Player::default();
    p.graveyard
        .extend([card("Grizzly Bears"), card("Liliana, Heretical Healer")]);
    let (mut game, source) = walker_board("Liliana, Heretical Healer", 4, p, Player::default());
    assert!(game.transform_permanent(PermanentRef {
        controller: One,
        id: source
    }));
    let play = |index: usize, x| Play {
        source,
        ability: 1,
        x,
        targets: Targets::Graveyard(forge_native::game::cauldron::GraveyardCard {
            owner: One,
            id: game.player(One).graveyard[index].graveyard_id.unwrap(),
        }),
    };
    let wrong_cost = play(0, 1);
    let legendary = play(1, 3);
    let bears = play(0, 2);
    assert!(game.activate_loyalty(One, wrong_cost).is_err());
    assert!(game.activate_loyalty(One, legendary).is_err());
    game.activate_loyalty(One, bears).unwrap();
    game.resolve_stack().unwrap();
    assert_eq!(game.player(One).battlefield[0].loyalty_counters, 2);
    assert_eq!(game.player(One).battlefield[1].card.name, "Grizzly Bears");
    assert_eq!(
        game.player(One).graveyard[0].name,
        "Liliana, Heretical Healer"
    );
}

#[test]
fn lilianas_emblem_returns_an_opponents_creature_after_its_delayed_trigger() {
    let mut q = Player::default();
    q.put_in_play(card("Grizzly Bears"));
    let (mut game, source) = walker_board("Liliana, Heretical Healer", 8, Player::default(), q);
    assert!(game.transform_permanent(PermanentRef {
        controller: One,
        id: source
    }));
    game.activate_loyalty(One, play(source, 2, Targets::None))
        .unwrap();
    game.resolve_stack().unwrap();
    let victim = &game.player(Two).battlefield[0];
    let physical = victim.card.game_id;
    game.move_from_battlefield(Two, victim.id, Destination::Graveyard)
        .unwrap();
    assert_eq!(game.stack_size(), 1);
    game.resolve_stack().unwrap();
    assert!(game.player(One).battlefield.is_empty());
    assert_eq!(game.player(Two).graveyard[0].game_id, physical);

    game.advance().unwrap();
    assert_eq!(game.phase, Phase::End);
    assert_eq!(game.stack_size(), 1);
    game.resolve_stack().unwrap();
    let returned = &game.player(One).battlefield[0].card;
    assert_eq!(returned.game_id, physical);
    assert_eq!(returned.owner, Some(Two));
    assert!(game.player(Two).graveyard.is_empty());
}

#[test]
fn liliana_accepts_discard_choices_for_all_players_at_a_table() {
    let mut players = vec![Player::default(); 3];
    for player in &mut players {
        player.hand.extend([card("Mountain"), card("Forest")]);
    }
    players[0].put_in_play(card("Liliana, Heretical Healer"));
    players[0].battlefield[0].loyalty_counters = 3;
    let mut game = Game::before_table_play(players, One, &[None; 3]).unwrap();
    game.phase = Phase::Main2;
    let source = game.player(One).battlefield[0].id;
    assert!(game.transform_permanent(PermanentRef {
        controller: One,
        id: source
    }));
    game.activate_loyalty(One, play(source, 0, Targets::None))
        .unwrap();
    game.resolve_loyalty_loss(LossChoice::TableDiscards([Some(0), Some(1), Some(0), None]))
        .unwrap();
    for (&seat, name) in game.seats().iter().zip(["Mountain", "Forest", "Mountain"]) {
        assert_eq!(game.player(seat).graveyard[0].name, name);
    }
    assert_eq!(game.player(One).battlefield[0].loyalty_counters, 5);
}

#[test]
fn teferi_schedules_one_counterable_untap_after_resolving_the_draw() {
    let mut p = Player::default();
    p.library.push(card("Forest"));
    let mut q = Player::default();
    for (owner, name) in [(&mut p, "Island"), (&mut q, "Forest")] {
        owner.put_in_play(card(name));
        owner.battlefield[0].tapped = true;
    }
    let (mut g, host) = walker_board("Teferi, Hero of Dominaria", 4, p, q);
    g.activate_loyalty(One, play(host, 0, Targets::None))
        .unwrap();
    g.move_from_battlefield(One, host, Destination::Hand)
        .unwrap();
    g.resolve_top().unwrap();
    assert_eq!(g.player(One).hand.len(), 2);
    assert!(g.player(One).battlefield[0].tapped);
    g.advance().unwrap();
    assert_eq!(g.phase, Phase::End);
    assert_eq!(g.stack_size(), 1);
    let mut countered = g.clone();
    let ability = countered.abilities_on_stack().next_back().unwrap();
    countered.add_card_to_zone(Two, PlayerZone::Hand, card("Stifle"));
    countered
        .cast_without_paying(Two, 0, Target::Ability(ability.id))
        .unwrap();
    countered.resolve_stack().unwrap();
    assert!(countered.player(One).battlefield[0].tapped);
    let own = PermanentRef {
        controller: One,
        id: g.player(One).battlefield[0].id,
    };
    let enemy = PermanentRef {
        controller: Two,
        id: g.player(Two).battlefield[0].id,
    };
    assert!(g.resolve_untap_lands(&[own, own]).is_err());
    g.resolve_untap_lands(&[enemy]).unwrap();
    assert!(g.player(One).battlefield[0].tapped);
    assert!(!g.player(Two).battlefield[0].tapped);
}

#[test]
fn teferi_tucks_a_nonland_third_or_as_deep_as_the_library_allows() {
    for count in [0, 1, 2, 4] {
        let mut q = Player::default();
        q.library = vec![card("Island"); count];
        q.put_in_play(card("Craw Wurm"));
        q.put_in_play(card("Forest"));
        let (mut g, host) = walker_board("Teferi, Hero of Dominaria", 4, Player::default(), q);
        let target = |i: usize| {
            Targets::Permanent(PermanentRef {
                controller: Two,
                id: g.player(Two).battlefield[i].id,
            })
        };
        let land = target(1);
        let creature = target(0);
        assert!(g.activate_loyalty(One, play(host, 1, land)).is_err());
        g.activate_loyalty(One, play(host, 1, creature)).unwrap();
        g.resolve_top().unwrap();
        assert_eq!(
            g.player(Two)
                .library
                .iter()
                .rev()
                .position(|c| c.name == "Craw Wurm"),
            Some(count.min(2))
        );
    }
}

#[test]
fn teferi_emblem_triggers_per_card_drawn_and_requires_an_opposing_target() {
    let mut p = Player::default();
    p.library = vec![card("Forest"); 5];
    p.put_in_play(card("Island"));
    let mut q = Player::default();
    q.put_in_play(card("Hill Giant"));
    q.put_in_play(card("Forest"));
    let (mut g, host) = walker_board("Teferi, Hero of Dominaria", 8, p, q);
    g.activate_loyalty(One, play(host, 2, Targets::None))
        .unwrap();
    g.resolve_top().unwrap();
    g.add_card_to_zone(One, PlayerZone::Graveyard, card("Golgari Thug"));
    let dredger = g.player(One).graveyard.last().unwrap().graveyard_id;
    let mut dredged = g.clone();
    dredged.draw_with_dredge(One, dredger).unwrap();
    dredged.check_state_effects();
    assert_eq!(dredged.stack_size(), 0);
    g.draw_cards(One, 2);
    g.check_state_effects();
    assert_eq!(g.stack_size(), 2);
    let own = PermanentRef {
        controller: One,
        id: g.player(One).battlefield[0].id,
    };
    let foe = PermanentRef {
        controller: Two,
        id: g.player(Two).battlefield[0].id,
    };
    assert!(g.choose_triggered_exile_targets(&[own]).is_err());
    g.choose_triggered_exile_targets(&[foe]).unwrap();
    g.resolve_top().unwrap();
    g.resolve_top().unwrap();
    assert_eq!(g.player(Two).exile.len(), 1);
    assert_eq!(g.player(Two).exile[0].name, "Hill Giant");
}

#[test]
fn ugin_exiles_colored_permanents_from_both_sides_including_at_zero() {
    let mut p = Player::default();
    p.put_in_play(card("Grizzly Bears"));
    p.put_in_play(card("Memnite"));
    let mut q = Player::default();
    q.put_in_play(card("Hill Giant"));
    q.put_in_play(card("Dryad Arbor"));
    let (g, host) = walker_board("Ugin, the Spirit Dragon", 7, p, q);
    for (x, expected) in [
        (0, vec!["Dryad Arbor"]),
        (2, vec!["Dryad Arbor"]),
        (4, vec!["Dryad Arbor", "Hill Giant"]),
    ] {
        let mut g = g.clone();
        g.activate_loyalty(
            One,
            Play {
                x,
                ..play(host, 1, Targets::None)
            },
        )
        .unwrap();
        g.resolve_top().unwrap();
        let mut names: Vec<_> = g.player(Two).exile.iter().map(|c| c.name).collect();
        names.sort();
        assert_eq!(names, expected);
        assert_eq!(g.player(One).exile.len(), usize::from(x >= 2));
        assert!(
            g.player(One)
                .battlefield
                .iter()
                .any(|b| b.card.name == "Memnite")
        );
    }
}

#[test]
fn ugin_chooses_after_drawing_and_puts_the_selected_permanents_in_together() {
    let mut p = Player::default();
    p.hand.push(card("Lightning Bolt"));
    p.library = vec![card("Forest"); 5];
    p.library.push(card("Grizzly Bears"));
    p.library.push(card("Impact Tremors"));
    let (mut g, host) = walker_board("Ugin, the Spirit Dragon", 10, p, Player::default());
    g.activate_loyalty(One, play(host, 2, Targets::None))
        .unwrap();
    for invalid in [vec![0], vec![1, 1], (0..8).collect()] {
        assert!(
            g.resolve_loyalty_hand_permanents(|_, _| invalid.clone())
                .is_err()
        );
        assert_eq!(g.player(One).life, 20);
        assert_eq!(g.player(One).library.len(), 7);
        assert_eq!(g.stack_size(), 1);
    }
    let mut declined = g.clone();
    declined
        .resolve_loyalty_hand_permanents(|_, _| Vec::new())
        .unwrap();
    assert!(declined.player(One).battlefield.is_empty());
    assert_eq!(declined.player(One).hand.len(), 8);
    g.resolve_loyalty_hand_permanents(|hand, max| {
        assert_eq!(max, 7);
        assert_eq!(hand[2].name, "Grizzly Bears");
        vec![1, 2]
    })
    .unwrap();
    assert_eq!(g.player(One).life, 27);
    assert_eq!(g.player(One).hand.len(), 6);
    assert_eq!(g.player(One).battlefield.len(), 2);
    assert_eq!(g.stack_size(), 1);
    g.resolve_stack().unwrap();
    assert_eq!(g.player(Two).life, 19);
}

#[test]
fn torch_exiles_then_offers_a_paid_cast_during_resolution() {
    use forge_native::game::SpellMana;
    let (mut g, host) = torch(Some("Grizzly Bears"), &["Forest", "Mountain"], 4);
    g.activate_loyalty(One, play(host, 0, Targets::None))
        .unwrap();
    let mut declined = g.clone();
    declined.resolve_loyalty_exile_cast(None).unwrap();
    assert_eq!(declined.player(One).exile[0].name, "Grizzly Bears");
    assert_eq!(declined.player(Two).life, 18);
    assert_eq!(
        declined
            .player(One)
            .battlefield
            .iter()
            .filter(|b| b.tapped)
            .count(),
        0
    );
    assert!(
        g.resolve_loyalty_exile_cast(Some((Target::None, SpellMana::WithoutMana, 0)))
            .is_err()
    );
    assert_eq!(g.stack_size(), 1);
    assert!(g.player(One).exile.is_empty());
    assert_eq!(g.player(One).library.len(), 1);
    assert!(
        g.resolve_loyalty_exile_cast(Some((Target::Player(Two), SpellMana::Printed, 0)))
            .is_err()
    );
    g.resolve_loyalty_exile_cast(Some((Target::None, SpellMana::Printed, 0)))
        .unwrap();
    assert_eq!(g.stack_size(), 1);
    assert_eq!(g.player(Two).life, 20);
    assert!(g.player(One).exile.is_empty());
    assert_eq!(
        g.player(One)
            .battlefield
            .iter()
            .filter(|b| b.tapped)
            .count(),
        2
    );
    g.resolve_stack().unwrap();
    assert_eq!(
        g.player(One).battlefield.last().unwrap().card.name,
        "Grizzly Bears"
    );
}

#[test]
fn torch_paid_exile_supports_x_alternate_costs_and_spell_limits() {
    use forge_native::game::SpellMana;
    for (name, lands, mana, x, damage) in [
        ("Blaze", vec!["Mountain"; 4], SpellMana::Printed, 3, 3),
        (
            "Fireblast",
            vec!["Mountain"; 2],
            SpellMana::Alternative(0),
            0,
            4,
        ),
    ] {
        let (mut g, host) = torch(Some(name), &lands, 4);
        g.activate_loyalty(One, play(host, 0, Targets::None))
            .unwrap();
        let mut automatic = g.clone();
        automatic.resolve_stack().unwrap();
        g.resolve_loyalty_exile_cast(Some((Target::Player(Two), mana, x)))
            .unwrap();
        g.resolve_stack().unwrap();
        for game in [&g, &automatic] {
            assert_eq!(game.player(Two).life, 20 - damage, "{name}");
            assert_eq!(
                game.player(One)
                    .graveyard
                    .iter()
                    .filter(|c| c.name == name)
                    .count(),
                1
            );
            if name == "Fireblast" {
                assert_eq!(
                    game.player(One)
                        .graveyard
                        .iter()
                        .filter(|c| c.name == "Mountain")
                        .count(),
                    2
                );
            }
        }
    }
    let (mut g, host) = torch(Some("Memnite"), &[], 4);
    g.add_card_to_zone(One, PlayerZone::Battlefield, card("Rule of Law"));
    g.add_card_to_zone(One, PlayerZone::Hand, card("Ornithopter"));
    g.cast_main(0, Target::None).unwrap();
    g.resolve_top().unwrap();
    g.activate_loyalty(One, play(host, 0, Targets::None))
        .unwrap();
    assert!(
        g.resolve_loyalty_exile_cast(Some((Target::None, SpellMana::Printed, 0)))
            .is_err()
    );
    g.resolve_stack().unwrap();
    assert_eq!(g.player(Two).life, 18);
    assert_eq!(g.player(One).exile[0].name, "Memnite");
}

#[test]
fn torch_emblem_triggers_for_a_spell_and_leaves_storm_copies_alone() {
    let (mut g, host) = torch(None, &["Mountain", "Mountain"], 7);
    g.activate_loyalty(One, play(host, 3, Targets::None))
        .unwrap();
    g.resolve_top().unwrap();
    g.add_card_to_zone(One, PlayerZone::Hand, card("Memnite"));
    g.cast_main(0, Target::None).unwrap();
    g.resolve_stack().unwrap();
    g.add_card_to_zone(One, PlayerZone::Hand, card("Grapeshot"));
    g.cast_main(0, Target::Player(Two)).unwrap();
    assert_eq!(g.stack_size(), 3);
    g.resolve_storm_targets(&[Target::Player(Two)]).unwrap();
    assert_eq!(g.stack_size(), 3);
    g.resolve_stack().unwrap();
    assert_eq!(g.player(Two).life, 8);
}

#[test]
fn torch_burns_on_an_empty_library_land_or_unpayable_card() {
    for name in [None, Some("Mountain"), Some("Grizzly Bears")] {
        let (mut g, host) = torch(name, &[], 4);
        g.activate_loyalty(One, play(host, 0, Targets::None))
            .unwrap();
        g.resolve_stack().unwrap();
        assert_eq!(g.player(Two).life, 18);
        assert_eq!(g.player(One).exile.first().map(|c| c.name), name);
        assert!(g.player(One).command_zone.is_empty());
    }
}

#[test]
fn torch_ritual_uses_the_stack_and_requires_a_separate_activation() {
    let (mut g, host) = torch(None, &[], 4);
    g.add_card_to_zone(One, PlayerZone::Hand, card("Lightning Bolt"));
    let target = Target::Player(Two);
    assert!(
        g.cast_with_priority(One, CastFrom::Hand(0), target, 0)
            .is_err()
    );
    g.activate_loyalty(One, play(host, 1, Targets::None))
        .unwrap();
    assert!(g.player(One).mana_pool.is_empty());
    g.resolve_top().unwrap();
    assert_eq!(&g.player(One).mana_pool[..], &[8, 8]);
    assert!(
        g.activate_loyalty(One, play(host, 1, Targets::None))
            .is_err()
    );
    g.cast_with_priority(One, CastFrom::Hand(0), target, 0)
        .unwrap();
    g.resolve_top().unwrap();
    assert_eq!(g.player(Two).life, 17);
    assert_eq!(&g.player(One).mana_pool[..], &[8]);
}

#[test]
fn torch_emblems_stack_survive_the_walker_and_recheck_their_targets() {
    let (mut g, host) = torch(None, &[], 7);
    g.activate_loyalty(One, play(host, 3, Targets::None))
        .unwrap();
    g.resolve_top().unwrap();
    assert!(g.player(One).battlefield.is_empty());
    g.add_card_to_zone(One, PlayerZone::Battlefield, card("Doubling Season"));
    g.add_card_to_zone(
        One,
        PlayerZone::Battlefield,
        card("Chandra, Torch of Defiance"),
    );
    let second = g.player(One).battlefield.last().unwrap().id;
    g.activate_loyalty(One, play(second, 3, Targets::None))
        .unwrap();
    g.resolve_top().unwrap();
    g.add_card_to_zone(Two, PlayerZone::Battlefield, card("Hill Giant"));
    let giant = &g.player(Two).battlefield[0];
    let id = giant.card.game_id.unwrap();
    let victim = Target::Creature {
        controller: Two,
        id: giant.id,
    };
    g.add_card_to_zone(One, PlayerZone::Hand, card("Memnite"));
    g.cast_main(0, Target::None).unwrap();
    assert_eq!(g.stack_size(), 3);
    assert!(g.choose_triggered_damage_target(Target::None).is_err());
    g.choose_triggered_damage_target(victim).unwrap();
    g.move_scenario_permanent_to_hand(Two, id).unwrap();
    g.resolve_top().unwrap();
    g.choose_triggered_damage_target(Target::Player(Two))
        .unwrap();
    g.resolve_stack().unwrap();
    assert_eq!(g.player(Two).life, 15);
    assert_eq!(
        g.player(One).battlefield.last().unwrap().card.name,
        "Memnite"
    );
    g.add_card_to_zone(Two, PlayerZone::Battlefield, card("Mountain"));
    g.add_card_to_zone(Two, PlayerZone::Hand, card("Lightning Bolt"));
    g.cast_with_priority(Two, CastFrom::Hand(1), Target::Player(One), 0)
        .unwrap();
    assert_eq!(g.stack_size(), 1);
}

#[test]
fn ajani_steadfast_can_gain_loyalty_without_a_target_and_bolster_other_walkers() {
    let mut p = Player::default();
    for name in [
        "Ajani Steadfast",
        "Sorin, Imperious Bloodlord",
        "Grizzly Bears",
    ] {
        p.put_in_play(card(name));
    }
    let mut g = Game::new([p, Player::default()]);
    g.phase = Phase::Main1;
    let ajani = &g.player(One).battlefield[0];
    let host = ajani.id;
    let loyalty = ajani.loyalty_counters;
    let mut none = g.clone();
    none.activate_loyalty(One, play(host, 0, Targets::None))
        .unwrap();
    none.resolve_stack().unwrap();
    assert_eq!(
        none.player(One).battlefield[0].loyalty_counters,
        loyalty + 1
    );
    assert_eq!(
        none.player(One).battlefield[2].power_toughness(),
        Some((2, 2))
    );
    let sorin = g.player(One).battlefield[1].loyalty_counters;
    g.activate_loyalty(One, play(host, 1, Targets::None))
        .unwrap();
    g.resolve_stack().unwrap();
    let board = &g.player(One).battlefield;
    assert_eq!(board[0].loyalty_counters, loyalty - 2);
    assert_eq!(board[1].loyalty_counters, sorin + 1);
    assert_eq!(board[2].plus_one_counters, 1);
}

#[test]
fn costs_survive_stifle_and_the_source_can_activate_again_on_its_next_turn() {
    let (mut g, source) = sorin();
    let plus = play(source, 1, Targets::None);
    assert!(g.activate_loyalty(Two, plus).is_err());
    g.activate_loyalty(One, plus).unwrap();
    let id = g.abilities_on_stack().next_back().unwrap().id;
    g.add_card_to_zone(Two, PlayerZone::Hand, card("Stifle"));
    g.cast_with_priority(Two, CastFrom::Hand(0), Target::Ability(id), 0)
        .unwrap();
    g.resolve_stack().unwrap();
    assert_eq!(g.player(One).battlefield[0].loyalty_counters, 5);
    assert!(g.activate_loyalty(One, plus).is_err());
    g.phase = Phase::End;
    while g.active != One || g.phase != Phase::Main1 {
        g.advance().unwrap();
        g.resolve_stack().unwrap();
    }
    g.activate_loyalty(One, plus).unwrap();
    g.resolve_optional_loyalty(OptionalChoice::Decline).unwrap();
    assert_eq!(g.player(One).battlefield[0].loyalty_counters, 6);
    assert_eq!(g.player(One).battlefield.len(), 2);
}

#[test]
fn choosing_a_sacrifice_and_choosing_its_damage_target_are_separate_from_paying_loyalty() {
    let (mut g, source) = sorin();
    let victim = g.player(One).battlefield[1].id;
    let bear = Target::Creature {
        controller: Two,
        id: g.player(Two).battlefield[1].id,
    };
    g.activate_loyalty(One, play(source, 1, Targets::None))
        .unwrap();
    assert!(
        g.resolve_optional_loyalty(OptionalChoice::Sacrifice {
            permanent: source,
            target: bear
        })
        .is_err()
    );
    assert_eq!(g.stack_size(), 1);
    assert_eq!(g.player(One).battlefield.len(), 2);
    g.resolve_optional_loyalty(OptionalChoice::Sacrifice {
        permanent: victim,
        target: bear,
    })
    .unwrap();
    assert_eq!(g.player(One).graveyard[0].name, "Barony Vampire");
    assert_eq!(g.stack_size(), 1);
    let mut fizzled = g.clone();
    fizzled
        .move_from_battlefield(
            Two,
            fizzled.player(Two).battlefield[1].id,
            Destination::Hand,
        )
        .unwrap();
    fizzled.resolve_stack().unwrap();
    assert_eq!(fizzled.player(One).life, 20);
    let mut stifled = g.clone();
    let id = stifled.abilities_on_stack().next_back().unwrap().id;
    stifled.add_card_to_zone(Two, PlayerZone::Hand, card("Stifle"));
    stifled
        .cast_with_priority(Two, CastFrom::Hand(0), Target::Ability(id), 0)
        .unwrap();
    stifled.resolve_stack().unwrap();
    assert_eq!(stifled.player(One).life, 20);
    g.move_from_battlefield(One, source, Destination::Hand)
        .unwrap();
    g.resolve_stack().unwrap();
    assert_eq!(g.player(One).life, 23);
    assert_eq!(g.player(Two).graveyard[0].name, "Grizzly Bears");
}

#[test]
fn tribal_deployment_can_be_declined_or_resolve_after_sorin_leaves() {
    let (mut g, source) = sorin();
    for n in ["Grizzly Bears", "Vampire Nighthawk"] {
        g.add_card_to_zone(One, PlayerZone::Hand, card(n));
    }
    g.activate_loyalty(One, play(source, 2, Targets::None))
        .unwrap();
    assert!(
        g.resolve_optional_loyalty(OptionalChoice::Deploy(0))
            .is_err()
    );
    let mut decline = g.clone();
    decline
        .resolve_optional_loyalty(OptionalChoice::Decline)
        .unwrap();
    assert_eq!(decline.player(One).hand.len(), 2);
    g.move_from_battlefield(One, source, Destination::Graveyard)
        .unwrap();
    g.resolve_optional_loyalty(OptionalChoice::Deploy(1))
        .unwrap();
    assert_eq!(g.player(One).hand[0].name, "Grizzly Bears");
    assert_eq!(
        g.player(One).battlefield.last().unwrap().card.name,
        "Vampire Nighthawk"
    );
}

#[test]
fn changelings_get_the_counter_and_ordinary_creatures_get_only_the_keywords() {
    for (name, expected) in [("Universal Automaton", 1), ("Grizzly Bears", 0)] {
        let (mut g, source) = sorin();
        g.add_card_to_zone(One, PlayerZone::Battlefield, card(name));
        let id = g.player(One).battlefield.last().unwrap().id;
        g.activate_loyalty(
            One,
            play(
                source,
                0,
                Targets::Permanent(PermanentRef {
                    controller: One,
                    id,
                }),
            ),
        )
        .unwrap();
        g.resolve_stack().unwrap();
        let body = g.player(One).battlefield.last().unwrap();
        assert_eq!(body.plus_one_counters, expected);
        assert!(body.has_deathtouch());
        assert_eq!(body.lifelink_instances(), 1);
        g.phase = Phase::End;
        g.advance().unwrap();
        let body = g.player(One).battlefield.last().unwrap();
        assert_eq!(body.plus_one_counters, expected);
        assert!(!body.has_deathtouch());
        assert_eq!(body.lifelink_instances(), 0);
    }
}

#[test]
fn a_new_battlefield_visit_can_activate_again_and_excess_x_is_rejected_before_payment() {
    let mut p = Player::default();
    p.put_in_play(card("Chandra Nalaar"));
    for _ in 0..5 {
        p.put_in_play(card("Mountain"));
    }
    let mut q = Player::default();
    q.put_in_play(card("Grizzly Bears"));
    let mut g = Game::new([p, q]);
    g.phase = Phase::Main1;
    let source = g.player(One).battlefield[0].id;
    let mut x = play(
        source,
        1,
        Targets::Permanent(PermanentRef {
            controller: Two,
            id: g.player(Two).battlefield[0].id,
        }),
    );
    x.x = 7;
    assert!(g.activate_loyalty(One, x).is_err());
    assert_eq!(g.stack_size(), 0);
    g.activate_loyalty(One, play(source, 0, Targets::Player(Two)))
        .unwrap();
    g.resolve_stack().unwrap();
    g.move_from_battlefield(One, source, Destination::Hand)
        .unwrap();
    g.cast_main(0, Target::None).unwrap();
    g.resolve_stack().unwrap();
    let fresh = g.player(One).battlefield.last().unwrap();
    assert_ne!(source, fresh.id);
    assert_eq!(fresh.loyalty_counters, 6);
    let plus = play(fresh.id, 0, Targets::Player(Two));
    g.activate_loyalty(One, plus).unwrap();
    g.resolve_stack().unwrap();
    assert_eq!(g.player(Two).life, 18);
}

#[test]
fn a_nonplaneswalker_can_gain_and_spend_loyalty_without_dying_at_zero() {
    // A creature card in a graveyard can grant a loyalty ability to Necrotic Ooze.
    let donor=parse_card("Name:Loyalty donor\nManaCost:G\nTypes:Creature Druid\nPT:1/1\nA:AB$ Token | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | TokenScript$ g_3_3_beast | TokenOwner$ You\nA:AB$ Token | Cost$ SubCounter<1/LOYALTY> | Planeswalker$ True | TokenScript$ g_3_3_beast | TokenOwner$ You").unwrap();
    let mut p = Player::default();
    p.put_in_play(card("Necrotic Ooze"));
    p.library = vec![card("Forest"); 5];
    let mut other = Player::default();
    other.library.clone_from(&p.library);
    let mut g = Game::new([p, other]);
    g.phase = Phase::Main1;
    g.add_card_to_zone(Two, PlayerZone::Graveyard, donor);
    g.check_state_effects();
    let id = g.player(One).battlefield[0].id;
    assert!(!g.player(One).battlefield[0].is_planeswalker());
    assert_eq!(g.loyalty_plays(One).len(), 1);
    g.activate_loyalty(One, play(id, 0, Targets::None)).unwrap();
    g.resolve_stack().unwrap();
    assert_eq!(g.player(One).battlefield[0].loyalty_counters, 1);
    g.phase = Phase::End;
    while g.active != One || g.phase != Phase::Main1 {
        g.advance().unwrap();
        g.resolve_stack().unwrap();
    }
    g.activate_loyalty(One, play(id, 1, Targets::None)).unwrap();
    g.resolve_stack().unwrap();
    assert_eq!(g.player(One).battlefield[0].card.name, "Necrotic Ooze");
    assert_eq!(g.player(One).battlefield[0].loyalty_counters, 0);
    assert_eq!(g.player(One).battlefield.len(), 3);
}

#[test]
fn the_sacrificing_player_can_choose_a_creature_when_the_emblem_trigger_resolves() {
    let mut p = Player::default();
    p.put_in_play(card("Sorin, Solemn Visitor"));
    p.battlefield[0].loyalty_counters = 6;
    let mut q = Player::default();
    for n in ["Forest", "Grizzly Bears", "Hill Giant"] {
        q.put_in_play(card(n));
    }
    let mut g = Game::new([p, q]);
    g.phase = Phase::Main2;
    let source = g.player(One).battlefield[0].id;
    g.activate_loyalty(One, play(source, 2, Targets::None))
        .unwrap();
    g.resolve_stack().unwrap();
    g.phase = Phase::End;
    while g.active == One {
        g.advance().unwrap();
    }
    let board = &g.player(Two).battlefield;
    let (land, giant) = (board[0].id, board[2].id);
    assert!(g.resolve_creature_sacrifice(land).is_err());
    assert_eq!(g.stack_size(), 1);
    g.resolve_creature_sacrifice(giant).unwrap();
    assert_eq!(g.player(Two).graveyard[0].name, "Hill Giant");
    assert_eq!(g.player(Two).battlefield[1].card.name, "Grizzly Bears");
    assert_eq!(g.stack_size(), 0);
}

#[test]
fn sorins_boost_expires_on_the_activators_next_turn_even_if_the_creature_phases_out() {
    let mut p = Player::default();
    for n in ["Sorin, Solemn Visitor", "Grizzly Bears"] {
        p.put_in_play(card(n));
    }
    p.library = vec![card("Plains"); 4];
    let mut q = Player::default();
    q.library.clone_from(&p.library);
    let mut g = Game::new([p, q]);
    g.phase = Phase::Main1;
    let bear = PermanentRef {
        controller: One,
        id: g.player(One).battlefield[1].id,
    };
    let plus = play(g.player(One).battlefield[0].id, 0, Targets::None);
    g.activate_loyalty(One, plus).unwrap();
    g.resolve_stack().unwrap();
    let stats = |g: &Game| {
        let b = &g
            .player(One)
            .battlefield
            .iter()
            .find(|b| b.id == bear.id)
            .unwrap();
        (b.power_toughness(), b.lifelink_instances())
    };
    assert_eq!(stats(&g), (Some((3, 2)), 1));
    g.phase = Phase::End;
    while g.active == One {
        g.advance().unwrap();
    }
    assert_eq!(stats(&g), (Some((3, 2)), 1));
    g.phase_out(bear).unwrap();
    g.phase = Phase::End;
    while g.active == Two {
        g.advance().unwrap();
    }
    if g.player(One).battlefield.iter().all(|b| b.id != bear.id) {
        g.phase_in(bear).unwrap();
    }
    assert_eq!(stats(&g), (Some((2, 2)), 0));
}

#[test]
fn an_emblem_updates_when_its_controller_borrows_then_returns_an_opposing_creature() {
    let mut p = Player::default();
    for n in [
        "Gideon, Ally of Zendikar",
        "Mountain",
        "Mountain",
        "Mountain",
    ] {
        p.put_in_play(card(n));
    }
    p.hand.push(card("Act of Treason"));
    p.library = vec![card("Mountain"); 4];
    let mut q = Player::default();
    q.put_in_play(card("Grizzly Bears"));
    q.library.clone_from(&p.library);
    let mut g = Game::new([p, q]);
    g.phase = Phase::Main1;
    g.activate_loyalty(One, play(g.player(One).battlefield[0].id, 2, Targets::None))
        .unwrap();
    g.resolve_stack().unwrap();
    let bear = &g.player(Two).battlefield[0];
    assert_eq!(bear.power_toughness(), Some((2, 2)));
    g.cast_main(
        0,
        Target::Creature {
            controller: Two,
            id: bear.id,
        },
    )
    .unwrap();
    g.resolve_stack().unwrap();
    let stats = |g: &Game, seat| {
        g.player(seat)
            .battlefield
            .iter()
            .find(|b| b.card.name == "Grizzly Bears")
            .unwrap()
            .power_toughness()
    };
    assert_eq!(stats(&g, One), Some((3, 3)));
    g.phase = Phase::End;
    while g.active == One {
        g.advance().unwrap();
    }
    assert_eq!(stats(&g, Two), Some((2, 2)));
}

#[test]
fn karn_reveals_two_and_a_later_karn_can_recover_the_other_card() {
    let mut p = Player::default();
    p.put_in_play(card("Karn, Scion of Urza"));
    p.library = vec![card("Island"), card("Hill Giant"), card("Forest")];
    let mut g = Game::new([p, Player::default()]);
    g.phase = Phase::Main2;
    let host = g.player(One).battlefield[0].id;
    let id = |g: &Game, name: &str| {
        g.cards_in_game()
            .find(|c| c.name == name)
            .unwrap()
            .game_id
            .unwrap()
    };
    let (forest, giant, island) = (id(&g, "Forest"), id(&g, "Hill Giant"), id(&g, "Island"));
    g.activate_loyalty(One, play(host, 0, Targets::None))
        .unwrap();
    assert!(g.resolve_loyalty_silver_choice(island).is_err());
    assert_eq!(g.stack_size(), 1);
    let mut automatic = g.clone();
    automatic.resolve_stack().unwrap();
    assert_eq!(automatic.player(One).hand[0].name, "Forest");
    assert_eq!(automatic.player(One).exile[0].name, "Hill Giant");
    g.move_from_battlefield(One, host, Destination::Graveyard)
        .unwrap();
    g.resolve_loyalty_silver_choice(giant).unwrap();
    assert_eq!(g.player(One).hand[0].name, "Hill Giant");
    assert_eq!(g.player(One).exile[0].silver_counters, 1);
    assert_eq!(g.player(One).exile[0].game_id, Some(forest));
    let unmarked = g.add_card_to_zone(One, PlayerZone::Exile, card("Lightning Bolt"));
    g.add_card_to_zone(One, PlayerZone::Battlefield, card("Karn, Scion of Urza"));
    let new_host = g.player(One).battlefield.last().unwrap().id;
    g.activate_loyalty(One, play(new_host, 1, Targets::None))
        .unwrap();
    assert!(g.resolve_loyalty_silver_choice(unmarked).is_err());
    g.resolve_loyalty_silver_choice(forest).unwrap();
    assert_eq!(g.player(One).hand.last().unwrap().name, "Forest");
    assert_eq!(g.player(One).hand.last().unwrap().silver_counters, 0);
}

#[test]
fn karns_construct_counts_itself_and_currently_controlled_artifacts() {
    let mut p = Player::default();
    p.put_in_play(card("Karn, Scion of Urza"));
    p.put_in_play(card("Memnite"));
    let mut g = Game::new([p, Player::default()]);
    g.phase = Phase::Main1;
    let host = g.player(One).battlefield[0].id;
    let memnite = g.player(One).battlefield[1].id;
    g.activate_loyalty(One, play(host, 2, Targets::None))
        .unwrap();
    g.resolve_stack().unwrap();
    let stats = |g: &Game| {
        g.player(One)
            .battlefield
            .iter()
            .find(|b| b.card.is_token)
            .unwrap()
            .power_toughness()
    };
    assert_eq!(stats(&g), Some((2, 2)));
    g.move_from_battlefield(One, memnite, Destination::Hand)
        .unwrap();
    g.check_state_effects();
    assert_eq!(stats(&g), Some((1, 1)));
    g.add_card_to_zone(Two, PlayerZone::Battlefield, card("Memnite"));
    g.check_state_effects();
    assert_eq!(stats(&g), Some((1, 1)));
}
