use super::*;
#[test]
fn aTokenMakerIsDiscoveredWithSpareMana() {
    let (g, queen) = ant_queen_board(2, &[]);
    assert!(g.discovers_token_activation(Two, queen));
}
#[test]
fn aTokenMakerWaitsForACreatureInHand() {
    let (g, queen) = ant_queen_board(2, &["Grizzly Bears"]);
    assert!(!g.discovers_token_activation(Two, queen));
}
#[test]
fn aHeldInstantDoesNotTakeTheAbilitysMana() {
    let (game, queen) = ant_queen_board(2, &["Giant Growth"]);
    let ability = game
        .player(Two)
        .battlefield
        .iter()
        .find(|b| b.id == queen)
        .unwrap()
        .card
        .tap_tokens
        .unwrap();
    assert!(game.spares_mana(Two, ability.cost.remaining()));
}
#[test]
fn aSpellOfTheAbilitysColoursIsKept() {
    for (lands, spare) in [(2, false), (4, true)] {
        let (game, queen) = ant_queen_board(lands, &["Grizzly Bears"]);
        let ability = game
            .player(Two)
            .battlefield
            .iter()
            .find(|b| b.id == queen)
            .unwrap()
            .card
            .tap_tokens
            .unwrap();
        assert_eq!(game.spares_mana(Two, ability.cost.remaining()), spare);
    }
}

fn cinder_board(foes: &[&str], hand: &[&str]) -> (Game<'static>, u64) {
    let mut ai = player();
    for _ in 0..4 {
        ai.put_in_play(installed_card("Mountain"));
    }
    ai.put_in_play(installed_card("Cinder Elemental"));
    let cinder = ai.battlefield.last().unwrap().id;
    ai.hand.extend(hand.iter().map(|n| installed_card(n)));
    let mut opp = player();
    for foe in foes {
        opp.put_in_play(installed_card(foe));
    }
    let mut g = Game::new([opp, ai]);
    g.active = Two;
    g.phase = Phase::Main1;
    (g, cinder)
}
#[test]
fn anXAbilityDamagesWhatTheManaKills() {
    let (mut g, cinder) = cinder_board(&["Hill Giant", "Llanowar Elves"], &[]);
    let target = forge_native::game::Target::Creature {
        controller: One,
        id: g.player(One).battlefield[0].id,
    };
    assert_eq!(g.damage_x_plan(Two, cinder), Some((3, target)));
    assert_eq!(g.discover_damage_x(Two, cinder), Some((3, target)));
    g.activate_damage_x(Two, cinder, 3, target).unwrap();
    assert_eq!(
        g.player(Two).graveyard.last().unwrap().name,
        "Cinder Elemental"
    );
    g.resolve_stack().unwrap();
    assert_eq!(g.player(One).graveyard.last().unwrap().name, "Hill Giant");
}
#[test]
fn anXAbilityWithNothingToKillHasNoPlan() {
    let (g, cinder) = cinder_board(&["Serra Angel"], &[]);
    assert_eq!(g.damage_x_plan(Two, cinder), None);
    assert_eq!(g.discover_damage_x(Two, cinder), None);
}
#[test]
fn anXAbilityWaitsForASpellTheManaIsFor() {
    let (g, cinder) = cinder_board(&["Hill Giant"], &["Hill Giant"]);
    assert_eq!(g.discover_damage_x(Two, cinder), None);
}

fn trick_position(own: &[&str], their: &[&str], spell: &str) -> Game<'static> {
    let mut p = player();
    let mut q = player();
    for name in own {
        p.put_in_play(installed_card(name));
    }
    for name in their {
        q.put_in_play(installed_card(name));
    }
    p.hand.push(installed_card(spell));
    Game::with_starting_player([q, p], Two)
}
#[test]
fn theTrickIsForTheBlockedAttacker() {
    use forge_native::game::{Engagement, Target};
    let g = trick_position(
        &["Grizzly Bears", "Vampire Nighthawk", "Serra Angel"],
        &["Hill Giant"],
        "Giant Growth",
    );
    let [blocked, free, ..] = g.player(Two).battlefield.as_slice() else {
        unreachable!()
    };
    let fights = [
        Engagement {
            attacker: blocked.id,
            blockers: vec![g.player(One).battlefield[0].id],
        },
        Engagement {
            attacker: free.id,
            blockers: vec![],
        },
    ];
    assert_eq!(
        g.single_combat_pump_target(Two, &g.player(Two).hand[0], &fights),
        Some(Target::Creature {
            controller: Two,
            id: blocked.id
        })
    );
}
#[test]
fn withNoAttackerThereIsNoTarget() {
    let g = trick_position(&["Grizzly Bears"], &[], "Giant Growth");
    assert_eq!(
        g.single_combat_pump_target(Two, &g.player(Two).hand[0], &[]),
        None
    );
}
#[test]
fn aTrickWithTwoTargetsIsAimedAtTheBlockedAttacker() {
    use forge_native::game::{Engagement, Target};
    let g = trick_position(&["Grizzly Bears"], &["Hill Giant"], "Appeal to Eirdu");
    let id = g.player(Two).battlefield[0].id;
    let fight = Engagement {
        attacker: id,
        blockers: vec![g.player(One).battlefield[0].id],
    };
    assert_eq!(
        g.single_combat_pump_target(Two, &g.player(Two).hand[0], &[fight]),
        Some(Target::Creature {
            controller: Two,
            id
        })
    );
}
#[test]
fn aTrickInAThreePlayerGameIsAimedAtTheBlockedAttacker() {
    use forge_native::{
        duel::{AiPolicy, PriorityPlay, choose_priority_play},
        game::{
            CastFrom, CombatDefender, Seat::Three, TableAttack, TableBlock, Target,
            depths::PermanentRef,
        },
    };
    let mut players = [player(), player(), player()];
    players[0].put_in_play(installed_card("Hill Giant"));
    let ai = &mut players[1];
    for name in ["Grizzly Bears", "Vampire Nighthawk", "Forest"] {
        ai.put_in_play(installed_card(name));
        ai.battlefield.last_mut().unwrap().summoning_sick = false;
    }
    ai.hand.push(installed_card("Giant Growth"));
    let mut game = Game::before_table_play(players.to_vec(), Two, &[None; 3]).unwrap();
    game.phase = Phase::Main1;
    game.advance().unwrap();
    let blocked = PermanentRef {
        controller: Two,
        id: game.player(Two).battlefield[0].id,
    };
    let free = PermanentRef {
        controller: Two,
        id: game.player(Two).battlefield[1].id,
    };
    let giant = PermanentRef {
        controller: One,
        id: game.player(One).battlefield[0].id,
    };
    game.declare_table_attackers(&[
        TableAttack {
            attacker: blocked,
            defender: CombatDefender::Player(One),
        },
        TableAttack {
            attacker: free,
            defender: CombatDefender::Player(Three),
        },
    ])
    .unwrap();
    game.declare_table_blockers(&[TableBlock {
        attacker: blocked,
        blocker: giant,
    }])
    .unwrap();
    assert_eq!(
        game.current_combat_pump_target(Two, &game.player(Two).hand[0]),
        Some(Target::from(blocked))
    );
    let play = choose_priority_play(&mut game, Two, AiPolicy::default()).unwrap();
    assert!(
        matches!(play, PriorityPlay::Cast(CastFrom::Hand(0), target) if target == blocked.target())
    );
    game.play_priority_action(Two, play).unwrap();
    game.resolve_stack().unwrap();
    assert_eq!(
        game.player(Two).battlefield[0].power_toughness(),
        Some((5, 5))
    );
    assert_eq!(
        game.player(Two).battlefield[1].power_toughness(),
        Some((2, 3))
    );
}
#[test]
fn scavengeIsDiscoveredAndAimedAtTheAisCreature() {
    use forge_native::{
        duel::{PriorityPlay, choose_priority_play},
        game::{card_identity::PlayerZone, depths::PermanentRef, zone_counter::Source},
    };
    let mut g = Game::with_starting_player([player(), player()], Two);
    g.phase = Phase::Main1;
    g.add_card_to_zone(Two, PlayerZone::Graveyard, installed_card("Slitherhead"));
    g.add_card_to_zone(
        Two,
        PlayerZone::Battlefield,
        installed_card("Grizzly Bears"),
    );
    g.add_card_to_zone(One, PlayerZone::Battlefield, installed_card("Hill Giant"));
    let source = g.player(Two).graveyard[0].graveyard_id.unwrap();
    let target = PermanentRef {
        controller: Two,
        id: g.player(Two).battlefield[0].id,
    };
    assert!(g.discovers_zone_counters(Two, Source::Scavenge(source)));
    assert_eq!(
        choose_priority_play(&mut g, Two, Default::default()),
        Some(PriorityPlay::Scavenge { source, target })
    );
}

fn equip_board(plains: usize, own_bear: bool, theirs: bool, hand: &[&str]) -> Game<'static> {
    let mut p = player();
    let mut q = player();
    p.put_in_play(installed_card("Short Sword"));
    if own_bear {
        p.put_in_play(installed_card("Grizzly Bears"));
    }
    for _ in 0..plains {
        p.put_in_play(installed_card("Plains"));
    }
    p.hand.extend(hand.iter().map(|name| installed_card(name)));
    if theirs {
        q.put_in_play(installed_card("Hill Giant"));
    }
    let mut g = Game::with_starting_player([q, p], Two);
    g.phase = Phase::Main1;
    g
}
fn equip_target(g: &Game) -> Option<u64> {
    g.preferred_equip_target(Two, g.player(Two).battlefield[0].id)
}
#[test]
fn anEquipWaitsForACreatureInHand() {
    assert_eq!(
        equip_target(&equip_board(2, true, false, &["Silvercoat Lion"])),
        None
    );
}
#[test]
fn anEquipIsDiscoveredWhenTheCreatureStillFits() {
    assert!(equip_target(&equip_board(3, true, false, &["Grizzly Bears"])).is_some());
}
#[test]
fn anEquipIsDiscoveredAndAimedAtTheAisCreature() {
    let g = equip_board(2, true, true, &[]);
    assert_eq!(equip_target(&g), Some(g.player(Two).battlefield[1].id));
}
#[test]
fn anEquipWithNoCreatureIsNotDiscovered() {
    assert_eq!(equip_target(&equip_board(2, false, false, &[])), None);
}

#[test]
fn aFreePingerIsDiscovered() {
    let mut p = player();
    p.put_in_play(installed_card("Prodigal Sorcerer"));
    let source = p.battlefield[0].id;
    let mut g = Game::with_starting_player([player(), p], Two);
    g.phase = Phase::Main1;
    assert!(g.tap_damage_plays(Two).any(|(id, _)| id == source));
}

fn dragon_board(mountains: usize) -> Game<'static> {
    let mut p = player();
    p.put_in_play(installed_card("Shivan Dragon"));
    for _ in 0..mountains {
        p.put_in_play(installed_card("Mountain"));
    }
    let mut g = Game::with_starting_player([player(), p], Two);
    g.phase = Phase::Main1;
    g
}

#[test]
fn firebreathingIsNotOfferedInTheMainPhase() {
    let g = dragon_board(4);
    let dragon = &g.player(Two).battlefield[0];
    assert!(dragon.card.self_pump.is_some() && g.can_pay_self_pump(Two, dragon.id));
    let fight = forge_native::game::Engagement {
        attacker: dragon.id,
        blockers: vec![],
    };
    assert_eq!(g.combat_self_pump_sources(Two, &[fight]).count(), 0);
}
#[test]
fn anAbilityThatCannotBePaidForIsNotDiscovered() {
    let g = dragon_board(0);
    assert!(!g.can_pay_self_pump(Two, g.player(Two).battlefield[0].id));
    assert_eq!(g.combat_self_pump_sources(Two, &[]).count(), 0);
}
#[test]
fn tricksAreTheKindsOfPlayAfterTheBlocks() {
    let mut p = player();
    for _ in 0..4 {
        p.put_in_play(installed_card("Mountain"));
    }
    p.hand = ["Giant Growth", "Lightning Bolt", "Grizzly Bears"]
        .iter()
        .map(|name| installed_card(name))
        .collect();
    for spell in p.hand {
        assert_eq!(
            forge_native::monte_carlo::combat_trick_spell(&spell),
            spell.name != "Grizzly Bears"
        );
    }
}

pub(super) fn graveyard_board(
    lands: &[&str],
    source: &str,
    hand: &[&str],
    scenario: bool,
) -> (Game<'static>, u64) {
    let make = || {
        if scenario {
            super::FlatMonteCarloSpecialScenarioTest::scenario_player()
        } else {
            player()
        }
    };
    let mut p = make();
    for card in lands {
        p.put_in_play(installed_card(card));
    }
    p.hand = hand.iter().map(|n| installed_card(n)).collect();
    p.graveyard.push(installed_card(source));
    let mut g = Game::with_starting_player([make(), p], Two);
    g.phase = Phase::Main1;
    let id = g.player(Two).graveyard[0].graveyard_id.unwrap();
    (g, id)
}
#[test]
fn unearthIsDiscoveredWithSpareMana() {
    let (g, id) = graveyard_board(&["Swamp"; 2], "Dregscape Zombie", &[], false);
    assert!(g.discovers_graveyard_ability(Two, id));
}
#[test]
fn unearthWaitsForACreatureInHand() {
    let (g, id) = graveyard_board(
        &["Swamp"; 3],
        "Dregscape Zombie",
        &["Vampire Nighthawk"],
        false,
    );
    assert!(!g.discovers_graveyard_ability(Two, id));
}
#[test]
fn unearthIsDiscoveredWhenTheCreatureStillFits() {
    let (g, id) = graveyard_board(
        &["Swamp"; 4],
        "Dregscape Zombie",
        &["Vampire Nighthawk"],
        false,
    );
    assert!(g.discovers_graveyard_ability(Two, id));
}
#[test]
fn embalmIsDiscovered() {
    let (g, id) = graveyard_board(&["Plains"], "Sacred Cat", &[], false);
    assert!(g.discovers_graveyard_ability(Two, id));
}
#[test]
fn eternalizeNeedsItsFiveMana() {
    let (mut g, id) = graveyard_board(&["Plains"; 3], "Adorned Pouncer", &[], false);
    assert!(!g.discovers_graveyard_ability(Two, id));
    for _ in 0..2 {
        g.add_card_to_zone(
            Two,
            forge_native::game::card_identity::PlayerZone::Battlefield,
            installed_card("Plains"),
        );
    }
    assert!(g.discovers_graveyard_ability(Two, id));
}

fn targeted_player_board(host: &str, land: &str, count: usize) -> (Game<'static>, u64) {
    let mut p = player();
    for _ in 0..count {
        p.put_in_play(installed_card(land));
    }
    p.put_in_play(installed_card(host));
    let source = p.battlefield.last().unwrap().id;
    let mut g = Game::with_starting_player([player(), p], Two);
    g.phase = Phase::Main1;
    (g, source)
}
#[test]
fn aLifeDrainIsDiscoveredWithSpareMana() {
    let (g, id) = targeted_player_board("Acolyte of Xathrid", "Swamp", 2);
    assert!(g.player_ability_target(Two, id).is_some());
}
#[test]
fn aLifeDrainIsAimedAtTheOpponent() {
    let (g, id) = targeted_player_board("Acolyte of Xathrid", "Swamp", 2);
    assert_eq!(g.player_ability_target(Two, id), Some(One));
}
#[test]
fn aDiscardAbilityIsAimedAtTheOpponent() {
    let (g, id) = targeted_player_board("Disrupting Scepter", "Plains", 3);
    assert_eq!(g.player_ability_target(Two, id), Some(One));
}

#[test]
fn bloodrushIsATrickForAfterTheBlocks() {
    let mut ai = player();
    for land in ["Mountain", "Forest"] {
        ai.put_in_play(installed_card(land));
    }
    ai.hand.push(installed_card("Ghor-Clan Rampager"));
    let mut g = Game::with_starting_player([player(), ai], Two);
    g.phase = Phase::Main1;
    assert!(g.player(Two).hand[0].is_hand_combat_trick());
    assert!(!g.discovers_bloodrush(Two, 0));
}

#[test]
fn ninjutsuIsATrickForAfterTheBlocks() {
    let mut ai = player();
    for _ in 0..2 {
        ai.put_in_play(installed_card("Island"));
    }
    ai.hand.push(installed_card("Ninja of the Deep Hours"));
    let mut g = Game::with_starting_player([player(), ai], Two);
    g.phase = Phase::Main1;
    let ninja = &g.player(Two).hand[0];
    assert!(ninja.ninjutsu.is_some());
    assert!(ninja.is_hand_combat_trick());
    assert!(!g.discovers_ninjutsu(Two, forge_native::game::CastFrom::Hand(0)));
}

#[test]
fn aChannelAbilityIsDiscoveredAsRemoval() {
    let mut ai = player();
    for _ in 0..2 {
        ai.put_in_play(installed_card("Forest"));
    }
    ai.hand.push(installed_card("Boseiju, Who Endures"));
    let mut g = Game::with_starting_player([player(), ai], Two);
    g.phase = Phase::Main1;
    assert!(g.discovers_channel(Two, 0));
}
