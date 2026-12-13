use forge_native::{
    catalog::Catalog,
    duel::parse_card,
    game::{
        Card, CastFrom, CreatureCastCost, Game, Phase, Player, Seat,
        Seat::{One, Two},
        Target,
        card_identity::PlayerZone,
    },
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

fn board(lands: usize, hand: &[&str], library: &[&str]) -> Game<'static> {
    let mut game = Game::new([Player::default(), Player::default()]);
    game.phase = Phase::Main2;
    for _ in 0..lands {
        game.add_card_to_zone(One, PlayerZone::Battlefield, card("Forest"));
    }
    for &name in hand {
        game.add_card_to_zone(One, PlayerZone::Hand, card(name));
    }
    for &name in library {
        game.add_card_to_zone(One, PlayerZone::Library, card(name));
    }
    game
}

#[test]
fn tutor_color_and_mana_rules_are_checked_on_resolution_independently_of_the_ai() {
    for (name, cap) in [
        ("Green Sun's Zenith", 2),
        ("Nature's Rhythm", 2),
        ("Chord of Calling", 4),
    ] {
        let mut g = board(8, &[name], &["Grizzly Bears", "Hill Giant", "Forest"]);
        let src = CastFrom::Hand(0);
        let host = g.player(One).hand[0].game_id.unwrap();
        let value = g.player(One).hand[0].printed_mana_value();
        assert!(g.card_is_valid(host, &format!("Spell.cmcEQ{value}"), One, host));
        assert_eq!(g.ai_x(src, Target::None), cap);
        g.cast_from_x(src, Target::None, 4).unwrap();
        assert!(g.card_is_valid(host, &format!("Spell.cmcEQ{}", value + 4), One, host));
        assert!(g.resolve_creature_tutor(Some(2)).is_err());
        if name == "Green Sun's Zenith" {
            assert!(g.resolve_creature_tutor(Some(1)).is_err());
            g.resolve_creature_tutor(Some(0)).unwrap();
            assert!(g.player(One).library.iter().any(|c| c.name == name));
            assert_eq!(
                g.player(One).battlefield.last().unwrap().card.name,
                "Grizzly Bears"
            );
        } else {
            g.resolve_creature_tutor(Some(1)).unwrap();
            assert_eq!(
                g.player(One).battlefield.last().unwrap().card.name,
                "Hill Giant"
            );
        }
    }
}

#[test]
fn harmonize_pays_for_x_with_the_tapped_creatures_power_and_exiles_the_spell() {
    let mut g = board(4, &[], &["Endurance", "Apex Devastator"]);
    g.add_card_to_zone(One, PlayerZone::Battlefield, card("Hill Giant"));
    let giant = g.player(One).battlefield.last().unwrap().id;
    g.add_card_to_zone(One, PlayerZone::Graveyard, card("Nature's Rhythm"));
    let spell = g.player(One).graveyard[0].graveyard_id.unwrap();
    let source = CastFrom::CreatureGraveyard {
        owner: One,
        id: spell,
        cost: CreatureCastCost::Harmonize(Some(giant)),
    };
    assert_eq!(g.ai_x(source, Target::None), 3);
    assert!(g.cast_from_x(source, Target::None, 4).is_err());
    g.cast_from_x(source, Target::None, 3).unwrap();
    assert!(g.player(One).battlefield.iter().all(|b| b.tapped));
    assert!(g.resolve_creature_tutor(Some(1)).is_err());
    g.resolve_creature_tutor(Some(0)).unwrap();
    assert_eq!(g.player(One).exile[0].name, "Nature's Rhythm");
    assert_eq!(g.stack_size(), 1);
}

#[test]
fn chord_uses_convoke_for_x_on_the_opponents_turn_and_can_fail_to_find() {
    let mut g = board(3, &["Chord of Calling"], &["Grizzly Bears"]);
    for _ in 0..2 {
        g.add_card_to_zone(One, PlayerZone::Battlefield, card("Grizzly Bears"));
    }
    g.active = Two;
    assert_eq!(g.ai_x_for(One, CastFrom::Hand(0), Target::None), 2);
    g.cast_with_priority(One, CastFrom::Hand(0), Target::None, 2)
        .unwrap();
    assert!(g.player(One).battlefield.iter().all(|b| b.tapped));
    g.resolve_creature_tutor(None).unwrap();
    assert_eq!(g.player(One).library.len(), 1);
}

#[test]
fn endurance_bottoms_only_the_announced_players_graveyard_and_preserves_the_top() {
    for target in [Some(One), Some(Two), None] {
        let mut g = board(3, &["Endurance"], &["Birds of Paradise", "Grizzly Bears"]);
        g.add_card_to_zone(Two, PlayerZone::Library, card("Forest"));
        for seat in [One, Two] {
            for name in ["Mountain", "Island"] {
                g.add_card_to_zone(seat, PlayerZone::Graveyard, card(name));
            }
        }
        g.cast_main(0, Target::None).unwrap();
        g.resolve_top().unwrap();
        g.choose_graveyard_bottom_target(target).unwrap();
        g.resolve_top().unwrap();
        for seat in [One, Two] {
            let p = g.player(seat);
            assert_eq!(p.graveyard.len(), if target == Some(seat) { 0 } else { 2 });
            assert_eq!(
                p.library.last().unwrap().name,
                if seat == One {
                    "Birds of Paradise"
                } else {
                    "Forest"
                }
            );
            if target == Some(seat) {
                let mut bottom = [p.library[0].name, p.library[1].name];
                bottom.sort();
                assert_eq!(bottom, ["Island", "Mountain"]);
            }
        }
    }
}

fn creature(g: &Game, seat: Seat, index: usize) -> Target {
    Target::Creature {
        controller: seat,
        id: g.player(seat).battlefield[index].id,
    }
}

#[test]
fn emrakuls_cast_trigger_resolves_ahead_of_the_spell_and_annihilator_uses_the_stack() {
    let mut g = board(15, &["Emrakul, the Aeons Torn"], &["Forest"]);
    for _ in 0..7 {
        g.add_card_to_zone(Two, PlayerZone::Battlefield, card("Plains"));
    }
    g.cast_main(0, Target::None).unwrap();
    assert_eq!(g.stack_size(), 2);
    g.resolve_top().unwrap();
    assert_eq!(g.pending_extra_turns(One), 1);
    g.resolve_top().unwrap();
    let index = g.player(One).battlefield.len() - 1;
    g.phase = Phase::End;
    g.advance().unwrap();
    assert_eq!(g.active, One);
    while g.phase != Phase::Combat {
        g.advance().unwrap();
    }
    g.declare_attackers(&[index], |_| true).unwrap();
    assert_eq!(g.stack_size(), 1);
    let ids: Vec<_> = g.player(Two).battlefield.iter().map(|b| b.id).collect();
    assert!(g.resolve_annihilator(&ids[..5]).is_err());
    assert!(g.resolve_annihilator(&[ids[0]; 6]).is_err());
    g.resolve_annihilator(&ids[1..]).unwrap();
    assert_eq!(g.player(Two).battlefield.len(), 1);
    assert_eq!(g.player(Two).battlefield[0].id, ids[0]);
    assert_eq!(g.player(Two).graveyard.len(), 6);
}

#[test]
fn emrakuls_protection_checks_whether_the_source_is_a_spell() {
    let mut player = Player::default();
    for name in ["Mountain", "Mountain", "Prodigal Pyromancer"] {
        player.put_in_play(card(name));
    }
    player.battlefield[2].summoning_sick = false;
    player.hand = ["Lightning Bolt", "Pyroclasm"].map(card).to_vec();
    let mut g = Game::new([player, Player::default()]);
    g.phase = Phase::Main1;
    g.add_card_to_zone(
        Two,
        PlayerZone::Battlefield,
        card("Emrakul, the Aeons Torn"),
    );
    let target = creature(&g, Two, 0);
    assert!(g.cast_main(0, target).is_err());
    g.cast_main(1, Target::None).unwrap();
    let mut ping = g.clone();
    let id = ping.player(One).battlefield[2].id;
    ping.activate_damage(One, id, target).unwrap();
    ping.resolve_top().unwrap();
    assert_eq!(ping.player(Two).battlefield[0].marked_damage(), 1);
    g.resolve_top().unwrap();
    assert_eq!(g.player(Two).battlefield[0].marked_damage(), 0);
}

#[test]
fn stifle_can_counter_emrakuls_cast_trigger_and_counterspell_cannot_counter_the_creature() {
    let mut game = board(15, &["Emrakul, the Aeons Torn"], &[]);
    for _ in 0..3 {
        game.add_card_to_zone(Two, PlayerZone::Battlefield, card("Island"));
    }
    for name in ["Stifle", "Counterspell"] {
        game.add_card_to_zone(Two, PlayerZone::Hand, card(name));
    }
    game.cast_main(0, Target::None).unwrap();
    let trigger = game.abilities_on_stack().next_back().unwrap().id;
    game.cast_with_priority(Two, CastFrom::Hand(0), Target::Ability(trigger), 0)
        .unwrap();
    game.resolve_top().unwrap();
    assert_eq!(game.stack_size(), 1);
    let creature_spell = game.top_spell_id().unwrap();
    game.cast_with_priority(Two, CastFrom::Hand(0), Target::Spell(creature_spell), 0)
        .unwrap();
    game.resolve_stack().unwrap();
    assert_eq!(game.pending_extra_turns(One), 0);
    assert_eq!(
        game.player(One).battlefield.last().unwrap().card.name,
        "Emrakul, the Aeons Torn"
    );
}

#[test]
fn milling_emrakul_puts_its_graveyard_shuffle_trigger_on_the_stack() {
    let mut game = board(0, &[], &["Emrakul, the Aeons Torn", "Forest"]);
    game.add_card_to_zone(One, PlayerZone::Graveyard, card("Grizzly Bears"));
    game.mill(One, 1);
    game.check_state_effects();
    assert_eq!(game.stack_size(), 1);
    assert_eq!(game.player(One).graveyard.len(), 2);
    game.resolve_top().unwrap();
    assert!(game.player(One).graveyard.is_empty());
    assert_eq!(game.player(One).library.len(), 3);
}

#[test]
fn evoking_endurance_without_mana_stacks_the_sacrifice_and_the_graveyard_trigger() {
    let mut game = board(0, &["Endurance", "Grizzly Bears"], &[]);
    game.add_card_to_zone(Two, PlayerZone::Graveyard, card("Lightning Bolt"));
    let pitch = game.player(One).hand[1].game_id;
    game.cast_hand_with_mana(
        One,
        0,
        Target::None,
        0,
        forge_native::game::SpellMana::Evoke(pitch),
    )
    .unwrap();
    game.resolve_top().unwrap();
    assert_eq!(game.stack_size(), 2);
    game.resolve_stack().unwrap();
    assert_eq!(game.player(One).exile[0].name, "Grizzly Bears");
    assert_eq!(game.player(One).graveyard[0].name, "Endurance");
    assert!(game.player(Two).graveyard.is_empty());
    assert_eq!(game.player(Two).library[0].name, "Lightning Bolt");
}

#[test]
fn compass_gnome_reveals_either_legal_card_and_keeps_illegal_choices_on_the_stack() {
    let mut game = board(
        2,
        &["Compass Gnome"],
        &["Shock", "Promising Vein", "Forest", "Grizzly Bears"],
    );
    game.cast_from(CastFrom::Hand(0), Target::None).unwrap();
    game.resolve_top().unwrap();
    let before: Vec<_> = game.player(One).library.iter().map(|c| c.game_id).collect();
    for illegal in [&[0][..], &[3][..], &[1, 2][..], &[4][..]] {
        assert!(game.resolve_library_tutor(illegal, None).is_err());
        assert_eq!(game.stack_size(), 1);
        assert!(
            before
                .iter()
                .copied()
                .eq(game.player(One).library.iter().map(|c| c.game_id))
        );
    }
    for (depth, expected) in [(1, "Promising Vein"), (2, "Forest")] {
        let mut copy = game.clone();
        let visit = copy
            .player(One)
            .library
            .iter()
            .rev()
            .nth(depth)
            .unwrap()
            .game_id;
        copy.resolve_library_tutor(&[depth], None).unwrap();
        assert_eq!(copy.stack_size(), 0);
        let revealed = copy.known_library_top(One, Two).unwrap();
        assert_eq!((revealed.name, revealed.game_id), (expected, visit));
        assert_eq!(copy.player(One).library.len(), 4);
    }
}

#[test]
fn declining_an_entry_search_keeps_the_library_order_and_failing_to_find_shuffles_once() {
    let mut game = board(
        2,
        &["Campus Guide"],
        &["Forest", "Shock", "Plains", "Grizzly Bears", "Swamp"],
    );
    game.cast_from(CastFrom::Hand(0), Target::None).unwrap();
    assert!(game.decline_library_tutor().is_err());
    game.resolve_top().unwrap();
    let ids = |g: &Game| {
        g.player(One)
            .library
            .iter()
            .map(|c| c.game_id.unwrap())
            .collect::<Vec<_>>()
    };
    let mut declined = game.clone();
    declined.decline_library_tutor().unwrap();
    assert_eq!(declined.stack_size(), 0);
    assert_eq!(ids(&declined), ids(&game));
    let mut failed = game.clone();
    failed.resolve_library_tutor(&[], None).unwrap();
    game.shuffle_library(One);
    declined.shuffle_library(One);
    assert_eq!(ids(&failed), ids(&game));
    assert_eq!(ids(&declined), ids(&game));
    assert!(failed.player(One).public_library_top().is_none());
}
