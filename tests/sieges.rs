use forge_native::{
    catalog::Catalog,
    duel::parse_card,
    game::{
        Attack, Card, CastFrom, CombatDefender, Destination, Game, InPlay, Phase, Player,
        Seat::{One, Three, Two},
        TableAttack, TableBlock, Target,
        card_identity::PlayerZone,
        cast_restriction::EntryChoice,
        depths::PermanentRef,
    },
};
use std::sync::OnceLock;

const FRONT: &str = "Invasion of Zendikar";
const BACK: &str = "Awakened Skyclave";

fn card(name: &str) -> Card<'static> {
    static DB: OnceLock<Catalog> = OnceLock::new();
    parse_card(
        DB.get_or_init(|| Catalog::installed().unwrap())
            .get(name)
            .unwrap(),
    )
    .unwrap_or_else(|error| panic!("{name}: {error}"))
}

fn game(doubling: bool) -> Game<'static> {
    let (mut owner, mut defender) = (Player::default(), Player::default());
    owner.put_in_play(card("Hill Giant"));
    owner.put_in_play(card("Grizzly Bears"));
    if doubling {
        owner.put_in_play(card("Doubling Season"));
    }
    for _ in 0..4 {
        owner.put_in_play(card("Forest"));
    }
    for name in ["Mountain", "Island", "Swamp"] {
        defender.put_in_play(card(name));
    }
    owner.hand.push(card(FRONT));
    defender.hand = ["Lightning Bolt", "Stifle", "Doom Blade"]
        .map(card)
        .to_vec();
    owner.library = ["Breeding Pool", "Plains", "Mountain"].map(card).to_vec();
    let mut game = Game::new([owner, defender]);
    game.phase = Phase::Main1;
    game
}

fn invade(game: &mut Game) -> PermanentRef {
    game.cast_with_priority(One, CastFrom::Hand(0), Target::None, 0)
        .unwrap();
    game.with_entry_choices(&[(One, EntryChoice::BattleProtector(Two))], |g| {
        g.resolve_top()
    })
    .unwrap();
    let body = game
        .player(One)
        .battlefield
        .iter()
        .find(|b| b.card.name == FRONT)
        .unwrap();
    assert_eq!(body.battle_protector(), Some(Two));
    PermanentRef {
        controller: One,
        id: body.id,
    }
}

fn on_board<'g>(game: &'g Game<'static>, reference: PermanentRef) -> &'g InPlay<'static> {
    game.player(reference.controller)
        .battlefield
        .iter()
        .find(|body| body.id == reference.id)
        .unwrap()
}

fn names<'a>(cards: impl Iterator<Item = &'a str>) -> String {
    let mut names = cards.collect::<Vec<_>>();
    names.sort_unstable();
    names.join(",")
}

fn trace(game: &Game, mode: &str, step: &str) {
    let owner = game.player(One);
    let body = owner
        .battlefield
        .iter()
        .find(|b| matches!(b.card.name, FRONT | BACK));
    let top = game
        .top_spell_id()
        .and_then(|id| game.spell_on_stack(id))
        .map(|(card, _)| card);
    println!(
        "TRACE siege|{mode}|{step}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}",
        game.stack_size(),
        body.map_or("-", |b| b.card.name),
        body.map_or(0, |b| b.defense_counters),
        body.is_some_and(|b| b.battle_protector() == Some(Two)),
        body.is_some_and(|b| b.card.is_land()),
        top.map_or("-", |c| c.name),
        names(
            owner
                .battlefield
                .iter()
                .filter(|b| b.tapped && matches!(b.card.name, "Plains" | "Mountain"))
                .map(|b| b.card.name)
        ),
        names(owner.library.iter().map(|c| c.name)),
        names(owner.graveyard.iter().map(|c| c.name)),
        names(owner.exile.iter().map(|c| c.name)),
    );
}

#[test]
fn any_target_damage_defeats_a_siege_and_the_trigger_can_be_countered() {
    for mode in ["cast", "countered"] {
        let mut game = game(false);
        let battle = invade(&mut game);
        let physical = on_board(&game, battle).card.game_id.unwrap();
        trace(&game, mode, "entry");
        assert!(game.resolve_fetch_land_choices([Some(0), Some(2)]).is_err());
        assert!(game.resolve_fetch_land_choices([Some(0), Some(0)]).is_err());
        game.resolve_fetch_land_choices([Some(0), Some(1)]).unwrap();
        assert_eq!(game.player(One).library.len(), 1);
        trace(&game, mode, "searched");
        let target = Target::Creature {
            controller: One,
            id: battle.id,
        };
        assert!(
            game.cast_with_priority(Two, CastFrom::Hand(2), target, 0)
                .is_err()
        );
        game.cast_with_priority(Two, CastFrom::Hand(0), target, 0)
            .unwrap();
        game.resolve_top().unwrap();
        assert_eq!(on_board(&game, battle).defense_counters, 0);
        assert_eq!(game.stack_size(), 1);
        trace(&game, mode, "defeated");
        if mode == "countered" {
            let trigger = game.abilities_on_stack().last().unwrap().id;
            game.cast_with_priority(Two, CastFrom::Hand(0), Target::Ability(trigger), 0)
                .unwrap();
            game.resolve_top().unwrap();
            assert_eq!(game.player(One).graveyard[0].name, FRONT);
            assert_eq!(game.card_by_id(physical).unwrap().name, FRONT);
            trace(&game, mode, "countered");
        } else {
            game.resolve_top().unwrap();
            let id = game.top_spell_id().unwrap();
            let (on_stack, _) = game.spell_on_stack(id).unwrap();
            assert_eq!(on_stack.game_id, Some(physical));
            assert!(on_stack.is_transformed() && !on_stack.is_land());
            assert_eq!(game.targeted_spell_mana_value(Target::Spell(id)), Some(4));
            trace(&game, mode, "back-spell");
            game.resolve_top().unwrap();
            let creature = game.player(One).battlefield.last().unwrap();
            assert_eq!(creature.card.name, BACK);
            assert_eq!(creature.power_toughness(), Some((4, 4)));
            assert!(
                creature.card.is_land() && creature.has_vigilance() && creature.keywords().haste
            );
            assert_eq!(creature.card.game_id, Some(physical));
            trace(&game, mode, "back-permanent");
            let id = creature.id;
            game.activate_mana(One, id, forge_native::mana::Color::Blue, None)
                .unwrap();
            assert!(game.player(One).battlefield.last().unwrap().tapped);
            game.move_from_battlefield(One, id, Destination::Graveyard)
                .unwrap();
            assert_eq!(game.card_by_id(physical).unwrap().name, FRONT);
            assert!(!game.card_by_id(physical).unwrap().is_land());
        }
    }
}

#[test]
fn combat_damage_removes_defense_and_can_leave_the_front_face_exiled() {
    let mut game = game(true);
    let battle = invade(&mut game);
    trace(&game, "combat", "entry");
    game.resolve_fetch_land_choices([Some(0), Some(1)]).unwrap();
    assert_eq!(on_board(&game, battle).defense_counters, 6);
    assert_eq!(game.player(One).library.len(), 1);
    game.phase = Phase::Combat;
    let wrong = CombatDefender::Battle {
        battle,
        protector: One,
    };
    assert!(
        game.declare_attacks_at_defenders(&[0], &[(0, wrong)], |_| true)
            .is_err()
    );
    let defender = CombatDefender::Battle {
        battle,
        protector: Two,
    };
    game.declare_attacks_at_defenders(&[0, 1], &[(0, defender), (1, defender)], |_| true)
        .unwrap();
    game.declare_blocks(&[
        Attack {
            attacker: 0,
            blockers: vec![],
        },
        Attack {
            attacker: 1,
            blockers: vec![],
        },
    ])
    .unwrap();
    game.advance_combat_damage().unwrap();
    assert_eq!(game.player(Two).life, 20);
    assert_eq!(on_board(&game, battle).defense_counters, 1);
    trace(&game, "combat", "damage");
    game.remove_defense_counters(battle, 1).unwrap();
    trace(&game, "combat", "defeated");
    game.resolve_battle_defeat(None).unwrap();
    assert_eq!(game.stack_size(), 0);
    assert_eq!(game.player(One).exile[0].name, FRONT);
    trace(&game, "combat", "declined");
}

#[test]
fn a_siege_cast_from_another_players_exile_keeps_its_owner() {
    let mut game = game(false);
    let old = invade(&mut game);
    game.resolve_stack().unwrap();
    game.add_card_to_zone(Two, PlayerZone::Hand, card("Confiscate"));
    game.cast_without_paying(
        Two,
        3,
        Target::Creature {
            controller: One,
            id: old.id,
        },
    )
    .unwrap();
    game.resolve_top().unwrap();
    let body = game
        .player(Two)
        .battlefield
        .iter()
        .find(|b| b.card.name == FRONT)
        .unwrap();
    assert_eq!(body.battle_protector(), Some(One));
    let battle = PermanentRef {
        controller: Two,
        id: body.id,
    };
    game.remove_defense_counters(battle, 3).unwrap();
    game.resolve_stack().unwrap();
    let body = game
        .player(Two)
        .battlefield
        .iter()
        .find(|b| b.card.name == BACK)
        .unwrap();
    assert_eq!(body.card.owner, Some(One));
    assert!(game.player(One).exile.is_empty());
}

#[test]
fn only_the_designated_protector_can_block_an_attack_on_a_siege() {
    let mut players = vec![Player::default(); 3];
    players[0].put_in_play(card("Hill Giant"));
    players[0].hand.push(card(FRONT));
    players[1].put_in_play(card("Grizzly Bears"));
    players[2].put_in_play(card("Runeclaw Bear"));
    let mut game = Game::before_table_play(players, One, &[None; 3]).unwrap();
    game.phase = Phase::Main1;
    game.with_entry_choices(&[(One, EntryChoice::BattleProtector(Three))], |g| {
        g.put_from_hand_onto_battlefield(One, 0)
    })
    .unwrap();
    game.resolve_fetch_land_choices([None, None]).unwrap();
    game.advance().unwrap();
    let attacker = PermanentRef {
        controller: One,
        id: game.player(One).battlefield[0].id,
    };
    let battle = PermanentRef {
        controller: One,
        id: game.player(One).battlefield[1].id,
    };
    assert_eq!(on_board(&game, battle).battle_protector(), Some(Three));
    let mut attack = TableAttack {
        attacker,
        defender: CombatDefender::Battle {
            battle,
            protector: Two,
        },
    };
    assert!(game.declare_table_attackers(&[attack]).is_err());
    attack.defender = CombatDefender::Battle {
        battle,
        protector: Three,
    };
    game.declare_table_attackers(&[attack]).unwrap();
    for (seat, allowed) in [(Two, false), (Three, true)] {
        let blocker = PermanentRef {
            controller: seat,
            id: game.player(seat).battlefield[0].id,
        };
        assert_eq!(
            game.can_block_at_table(TableBlock { attacker, blocker }),
            allowed
        );
    }
}

#[test]
fn belenon_and_dominaria_share_siege_rules_with_distinct_entry_and_back_faces() {
    for (front, back) in [
        ("Invasion of Belenon", "Belenon War Anthem"),
        ("Invasion of Dominaria", "Serra Faithkeeper"),
    ] {
        let mut game = game(false);
        game.add_card_to_zone(One, PlayerZone::Hand, card(front));
        game.cast_without_paying(One, 1, Target::None).unwrap();
        game.resolve_stack().unwrap();
        let body = game
            .player(One)
            .battlefield
            .iter()
            .find(|b| b.card.name == front)
            .unwrap();
        assert_eq!(body.defense_counters, 5);
        let battle = PermanentRef {
            controller: One,
            id: body.id,
        };
        game.remove_defense_counters(battle, 5).unwrap();
        game.resolve_stack().unwrap();
        let body = game.player(One).battlefield.last().unwrap();
        assert_eq!(body.card.name, back);
        if front == "Invasion of Belenon" {
            let knight = game
                .player(One)
                .battlefield
                .iter()
                .find(|b| b.card.is_token)
                .unwrap();
            assert_eq!(knight.power_toughness(), Some((3, 3)));
            assert!(knight.has_vigilance());
        } else {
            assert_eq!(game.player(One).life, 24);
            assert_eq!(game.player(One).library.len(), 2);
            assert!(body.keywords().flying && body.has_vigilance());
        }
    }
}
