use forge_native::duel::parse_card;
use forge_native::game::{
    Card, CastFrom, Game, Outcome, Phase, Player,
    Seat::{One, Two},
    Target,
};
const DOG: &str = include_str!("../fixtures/cards/isamaru_hound_of_konda.txt");
const FROG: &str = include_str!("../fixtures/cards/yargle_glutton_of_urborg.txt");
const BOLT: &str = include_str!("../fixtures/cards/lightning_bolt.txt");
const PLAINS: &str = include_str!("../fixtures/cards/plains.txt");
fn card(s: &'static str) -> Card<'static> {
    parse_card(s).unwrap()
}
fn setup(n: usize, partners: bool) -> Game<'static> {
    let mut a = Player::default();
    let mut b = Player::default();
    for _ in 0..n {
        a.put_in_play(card(PLAINS));
    }
    a.library = vec![card(PLAINS); 30];
    b.library = a.library.clone();
    b.hand = vec![card(BOLT); 3];
    let mut first = vec![card(DOG)];
    if partners {
        first.push(card(FROG));
    }
    let mut g = Game::commander_game([a, b], [first, vec![card(DOG)]]).unwrap();
    g.advance().unwrap();
    g
}
#[test]
fn tax_tracks_the_card_across_death_and_is_charged_only_for_its_own_command_casts() {
    let mut g = setup(3, true);
    assert_eq!(g.player(One).life, 40);
    g.cast_from(CastFrom::Command(0), Target::None).unwrap();
    g.resolve_top().unwrap();
    let dog = g.player(One).battlefield.last().unwrap();
    let (id, object) = (dog.card.commander.unwrap(), dog.id);
    g.cast_without_paying(
        Two,
        0,
        Target::Creature {
            controller: One,
            id: object,
        },
    )
    .unwrap();
    g.resolve_top().unwrap();
    assert!(g.player(One).graveyard.is_empty());
    assert_eq!(g.player(One).command_zone[1].commander, Some(id));
    assert!(g.cast_from(CastFrom::Command(1), Target::None).is_err());
    assert_eq!(
        g.player(One)
            .battlefield
            .iter()
            .filter(|p| p.tapped)
            .count(),
        1
    );
    assert_eq!(g.player(One).commanders[0].command_casts, 1);
    assert_eq!(g.player(One).commanders[1].command_casts, 0);
    while !(g.turn == 3 && g.phase == Phase::Main1) {
        g.advance().unwrap();
    }
    g.cast_from(CastFrom::Command(1), Target::None).unwrap();
    assert_eq!(
        g.player(One)
            .battlefield
            .iter()
            .filter(|p| p.tapped)
            .count(),
        3
    );
    g.resolve_top().unwrap();
    let dog = g.player(One).battlefield.last().unwrap();
    assert_eq!(dog.card.commander, Some(id));
    assert_ne!(dog.id, object);
}
#[test]
fn declining_a_command_zone_return_is_a_one_time_choice() {
    let mut g = setup(1, false);
    g.cast_from(CastFrom::Command(0), Target::None).unwrap();
    g.resolve_top().unwrap();
    let dog = g.player(One).battlefield.last().unwrap();
    let (id, object) = (dog.card.commander.unwrap(), dog.id);
    g.set_commander_return(id, false).unwrap();
    g.cast_without_paying(
        Two,
        0,
        Target::Creature {
            controller: One,
            id: object,
        },
    )
    .unwrap();
    g.resolve_top().unwrap();
    g.set_commander_return(id, true).unwrap();
    g.cast_without_paying(Two, 0, One).unwrap();
    g.resolve_top().unwrap();
    assert!(g.player(One).command_zone.is_empty());
    assert_eq!(g.player(One).graveyard[0].commander, Some(id));
}
#[test]
fn combat_damage_from_one_commander_wins_at_twenty_one_while_life_remains_positive() {
    let mut g = setup(1, false);
    g.cast_from(CastFrom::Command(0), Target::None).unwrap();
    g.resolve_top().unwrap();
    let id = g.player(One).battlefield[1].card.commander.unwrap();
    // Eleven unblocked attacks for two. Direct damage from the defending player's spell does not count.
    g.cast_without_paying(Two, 0, Two).unwrap();
    g.resolve_top().unwrap();
    for hit in 1..=11 {
        let turn = 2 * hit + 1;
        while !(g.turn == turn && g.phase == Phase::Combat) {
            g.advance().unwrap();
        }
        g.combat(&[(1, None)]).unwrap();
        assert_eq!(g.player(Two).damage_from(id), 2 * hit);
        if hit < 11 {
            assert_eq!(g.outcome, Outcome::InProgress);
        }
    }
    assert_eq!(g.outcome, Outcome::Win(One));
    assert_eq!(g.player(Two).life, 15);
}

const KRENKO: &str = include_str!("../fixtures/cards/krenko_mob_boss.txt");
const SRAM: &str = include_str!("../fixtures/cards/sram_senior_edificer.txt");
const BONESPLITTER: &str = include_str!("../fixtures/cards/bonesplitter.txt");
const BRUTE: &str = include_str!("../fixtures/cards/boggart_brute.txt");

#[test]
fn krenko_counts_surviving_goblins_on_resolution_after_removal() {
    let mut owner = Player::default();
    owner.put_in_play(card(BRUTE));
    owner.put_in_play(card(DOG));
    owner.hand.push(card(KRENKO));
    owner.library = vec![card(PLAINS); 5];
    let mut other = Player::default();
    other.hand = vec![card(BOLT); 2];
    other.library = owner.library.clone();
    let mut g = Game::new([owner, other]);
    g.cast_without_paying(One, 0, Target::None).unwrap();
    g.resolve_top().unwrap();
    let id = g.player(One).battlefield.last().unwrap().id;
    assert!(g.activate_tokens(One, id).is_err());
    while !(g.turn == 3 && g.phase == Phase::Main1) {
        g.advance().unwrap();
    }
    g.activate_tokens(One, id).unwrap();
    assert!(g.activate_tokens(One, id).is_err());
    g.cast_without_paying(
        Two,
        0,
        Target::Creature {
            controller: One,
            id,
        },
    )
    .unwrap();
    g.resolve_top().unwrap();
    assert_eq!(g.stack_size(), 1);
    g.resolve_top().unwrap();
    let tokens: Vec<_> = g
        .player(One)
        .battlefield
        .iter()
        .filter(|b| b.card.is_token)
        .collect();
    assert_eq!(tokens.len(), 1);
    assert!(tokens[0].summoning_sick && tokens[0].card.has_type("Goblin"));
    let token_id = tokens[0].id;
    g.cast_without_paying(
        Two,
        0,
        Target::Creature {
            controller: One,
            id: token_id,
        },
    )
    .unwrap();
    g.resolve_stack().unwrap();
    assert_eq!(
        g.player(One)
            .graveyard
            .iter()
            .map(|c| c.name)
            .collect::<Vec<_>>(),
        ["Krenko, Mob Boss"]
    );
}

#[test]
fn sram_draws_before_equipment_enters_and_an_illegal_reequip_keeps_its_attachment() {
    let mut p = Player::default();
    p.put_in_play(card(SRAM));
    p.put_in_play(card(DOG));
    for _ in 0..3 {
        p.put_in_play(card(PLAINS));
    }
    p.hand.push(card(BONESPLITTER));
    p.library.push(card(PLAINS));
    let mut q = Player::default();
    q.hand = vec![card(BOLT); 2];
    let mut g = Game::new([p, q]);
    g.advance().unwrap();
    let (sram, dog) = (
        g.player(One).battlefield[0].id,
        g.player(One).battlefield[1].id,
    );
    g.cast_main(0, Target::None).unwrap();
    assert_eq!(g.stack_size(), 2);
    g.resolve_top().unwrap();
    assert_eq!(g.player(One).hand[0].name, "Plains");
    assert_eq!(g.stack_cards().next().unwrap().name, "Bonesplitter");
    g.resolve_top().unwrap();
    let e = g.player(One).battlefield.last().unwrap().id;
    assert!(g.equip(e, e).is_err());
    g.equip(e, sram).unwrap();
    g.resolve_top().unwrap();
    assert_eq!(g.player(One).battlefield[0].power_toughness(), Some((4, 2)));
    g.equip(e, dog).unwrap();
    g.cast_without_paying(
        Two,
        0,
        Target::Creature {
            controller: One,
            id: dog,
        },
    )
    .unwrap();
    g.resolve_stack().unwrap();
    assert_eq!(
        g.player(One).battlefield.last().unwrap().attached_to,
        Some(sram)
    );
    g.cast_without_paying(
        Two,
        0,
        Target::Creature {
            controller: One,
            id: sram,
        },
    )
    .unwrap();
    g.resolve_stack().unwrap();
    assert_eq!(g.player(One).battlefield.last().unwrap().attached_to, None);
}

#[test]
fn partners_have_independent_damage_thresholds() {
    let mut g = setup(1, true);
    let a = g.player(One).command_zone[0].commander.unwrap();
    let b = g.player(One).command_zone[1].commander.unwrap();
    g.record_commander_damage(Two, a, 11).unwrap();
    g.record_commander_damage(Two, b, 10).unwrap();
    g.cast_without_paying(Two, 0, One).unwrap();
    g.resolve_top().unwrap();
    assert_eq!(g.outcome, Outcome::InProgress);
    g.record_commander_damage(Two, b, 11).unwrap();
    g.cast_without_paying(Two, 0, One).unwrap();
    g.resolve_top().unwrap();
    assert_eq!(g.outcome, Outcome::Win(One));
}

#[test]
fn moving_a_commander_applies_the_destination_choice_and_preserves_last_known_power() {
    use forge_native::catalog::Catalog;
    let catalog = Catalog::installed().unwrap();
    for name in [
        "Swords to Plowshares",
        "Unsummon",
        "Time Ebb",
        "Oust",
        "Murder",
    ] {
        for return_to_command in [true, false] {
            let mut p = Player::default();
            p.put_in_play(card(PLAINS));
            p.library = vec![card(PLAINS); 3];
            let mut q = Player::default();
            q.hand.push(parse_card(catalog.get(name).unwrap()).unwrap());
            let mut g = Game::commander_game([p, q], [vec![card(DOG)], vec![card(FROG)]]).unwrap();
            g.advance().unwrap();
            g.cast_from(CastFrom::Command(0), Target::None).unwrap();
            g.resolve_stack().unwrap();
            let b = &g.player(One).battlefield[1];
            let (object, designation) = (b.id, b.card.commander.unwrap());
            g.set_commander_return(designation, return_to_command)
                .unwrap();
            assert!(g.cast_without_paying(Two, 0, One).is_err());
            g.cast_without_paying(
                Two,
                0,
                Target::Creature {
                    controller: One,
                    id: object,
                },
            )
            .unwrap();
            g.resolve_stack().unwrap();
            let p = g.player(One);
            assert_eq!(p.battlefield.len(), 1);
            assert_eq!(
                p.life,
                match name {
                    "Swords to Plowshares" => 42,
                    "Oust" => 43,
                    _ => 40,
                }
            );
            let dest = if return_to_command {
                p.command_zone.last()
            } else {
                match name {
                    "Unsummon" => p.hand.last(),
                    "Time Ebb" => p.library.last(),
                    "Oust" => p.library.get(p.library.len() - 2),
                    "Murder" => p.graveyard.last(),
                    _ => p.exile.last(),
                }
            };
            assert_eq!(
                dest.unwrap().commander,
                Some(designation),
                "{name} / {return_to_command}"
            );
        }
    }
}

#[test]
fn a_flashback_sacrifice_and_named_discard_resolve_from_the_original_card_script() {
    let catalog = forge_native::catalog::Catalog::installed().unwrap();
    let therapy = parse_card(catalog.get("Cabal Therapy").unwrap()).unwrap();
    let mut p = Player::default();
    p.graveyard.push(therapy);
    p.put_in_play(card(DOG));
    let mut q = Player::default();
    q.hand = vec![card(FROG), card(BOLT), card(BOLT), card(PLAINS)];
    let mut g = Game::new([p, q]);
    g.advance().unwrap();
    g.cast_from(
        CastFrom::Flashback {
            index: 0,
            sacrifice: 0,
        },
        Two,
    )
    .unwrap();
    assert!(g.player(One).battlefield.is_empty());
    assert_eq!(g.player(One).graveyard[0].name, card(DOG).name);
    assert!(g.resolve_top_naming(Some(&card(PLAINS))).is_err());
    assert_eq!(g.stack_size(), 1);
    g.resolve_top_naming(Some(&card(BOLT))).unwrap();
    assert_eq!(
        g.player(Two)
            .hand
            .iter()
            .map(|c| c.name)
            .collect::<Vec<_>>(),
        [card(FROG).name, "Plains"]
    );
    assert_eq!(g.player(Two).graveyard.len(), 2);
    assert_eq!(g.player(One).exile[0].name, "Cabal Therapy");
}

#[test]
fn printed_copy_limits_and_same_name_bonuses_apply_to_the_correct_players() {
    use forge_native::deck::{DeckList, Printed};
    let catalog = forge_native::catalog::Catalog::installed().unwrap();
    let script = |n| catalog.get(n).unwrap();
    for (name, leader, land, limit) in [
        ("Seven Dwarves", "Krenko, Mob Boss", "Mountain", 7),
        ("Relentless Rats", "Yargle, Glutton of Urborg", "Swamp", 99),
        ("Nazgûl", "Yargle, Glutton of Urborg", "Swamp", 9),
    ] {
        let c = Printed::read(script(name)).unwrap();
        let mut deck = DeckList::new(name, vec![c; limit]);
        deck.main.resize(99, Printed::read(script(land)).unwrap());
        deck.commanders.push(Printed::read(script(leader)).unwrap());
        assert_eq!(deck.conformance_problem(), None, "{name}");
        if limit < 99 {
            deck.main[limit] = c;
            assert!(deck.conformance_problem().is_some());
        }
    }
    for (name, before, after) in [("Seven Dwarves", 3, 3), ("Relentless Rats", 4, 3)] {
        let body = parse_card(script(name)).unwrap();
        let mut p = Player::default();
        let mut q = Player::default();
        p.put_in_play(body.clone());
        p.put_in_play(body.clone());
        q.put_in_play(body);
        let mut g = Game::new([p, q]);
        assert_eq!(
            g.player(One).battlefield[0].power_toughness(),
            Some((before, before))
        );
        g.move_from_battlefield(Two, 0, forge_native::game::Destination::Hand)
            .unwrap();
        assert_eq!(
            g.player(One).battlefield[0].power_toughness(),
            Some((after, after))
        );
    }
}

#[test]
fn the_pinned_commander_ban_list_applies_to_the_library_and_command_zone() {
    use forge_native::deck::{DeckList, Printed};
    let catalog = forge_native::catalog::Catalog::installed().unwrap();
    let p = |n| Printed::read(catalog.get(n).unwrap()).unwrap();
    let mut deck = DeckList::new("test", vec![p("Forest"); 99]);
    deck.commanders.push(p("Ezuri, Renegade Leader"));
    assert!(deck.conformance_problem().is_none());
    deck.main[0] = p("Mana Crypt");
    assert!(deck.conformance_problem().unwrap().contains("Mana Crypt"));
    deck.main[0] = p("Forest");
    deck.commanders[0] = p("Rofellos, Llanowar Emissary");
    assert!(deck.conformance_problem().unwrap().contains("Rofellos"));
}

#[test]
fn command_tower_uses_the_combined_identity_even_after_a_commander_leaves_command() {
    let db = forge_native::catalog::Catalog::installed().unwrap();
    let tower = parse_card(db.get("Command Tower").unwrap()).unwrap();
    let mut owner = Player::default();
    owner.put_in_play(tower.clone());
    let mut g = Game::commander_game(
        [owner, Player::default()],
        [vec![card(DOG), card(FROG)], vec![card(DOG)]],
    )
    .unwrap();
    let probe = card(DOG);
    let can_pay = |g: &Game, cost: &str| {
        g.player(One)
            .plan_spell_payment(&probe, cost.parse().unwrap(), 0)
            .is_some()
    };
    assert!(can_pay(&g, "W") && can_pay(&g, "B"));
    assert!(!can_pay(&g, "C") && !can_pay(&g, "R"));
    g.phase = Phase::Main1;
    g.cast_from(CastFrom::Command(0), Target::None).unwrap();
    g.resolve_stack().unwrap();
    assert!(g.player(One).battlefield[0].tapped);
    assert!(g.player(One).commander_color_identity() & 1 != 0);

    let mut normal = Player::default();
    normal.put_in_play(tower);
    let g = Game::new([normal, Player::default()]);
    assert!(!can_pay(&g, "1"));
}
