use forge_native::{
    catalog::Catalog,
    duel::parse_card,
    game::{
        Card, CastFrom, Destination, Game, Outcome, Phase, Player, Seat, Target,
        board_ability::{Play, Targets},
        card_identity::PlayerZone,
        depths::PermanentRef,
    },
    mana::Color,
};
use std::sync::OnceLock;

const ANGEL: &str = "Angel of Vitality";
const BOON: &str = "Boon Reflection";
const RAIN: &str = "Rain of Gore";
const REMEDY: &str = "Tainted Remedy";
const VORTEX: &str = "Sulfuric Vortex";
const AJANI: &str = "Ajani's Pridemate";
const FIRE: &str = "Punishing Fire";
const LICH: &str = "Nefarious Lich";
const WUMPUS: &str = "Thrashing Wumpus";
const BLOOD: &str = "Exquisite Blood";
const BOND: &str = "Sanguine Bond";
const FEEDER: &str = "Spike Feeder";
const THUNE: &str = "Archangel of Thune";

fn card(name: &str) -> Card<'static> {
    static CATALOG: OnceLock<Catalog> = OnceLock::new();
    parse_card(
        CATALOG
            .get_or_init(|| Catalog::installed().unwrap())
            .get(name)
            .unwrap(),
    )
    .unwrap_or_else(|error| panic!("{name}: {error}"))
}

fn fixture(own: &[&str], other: &[&str]) -> Game<'static> {
    fixture_with_life(own, other, 20)
}

fn fixture_with_life(own: &[&str], other: &[&str], starting_life: i32) -> Game<'static> {
    let players = [own, other].map(|board| {
        let mut player = Player::default();
        player.starting_life = starting_life;
        player.life = starting_life;
        for &permanent in board {
            player.put_in_play(card(permanent));
            player.battlefield.last_mut().unwrap().summoning_sick = false;
        }
        player.library = vec![card("Island"); 10];
        player
    });
    let mut game = Game::before_first_upkeep(players, Seat::One);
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

fn cast(game: &mut Game<'static>, name: &str, target: Target) {
    game.add_card_to_zone(Seat::One, PlayerZone::Hand, card(name));
    game.cast_main(game.player(Seat::One).hand.len() - 1, target)
        .unwrap();
    game.resolve_top().unwrap();
}

fn mana(game: &mut Game, name: &str, color: Color) {
    let source = permanent(game, Seat::One, name);
    game.activate_mana(Seat::One, source.id, color, None)
        .unwrap();
}

fn checkpoint(game: &Game, label: &str, stage: &str) {
    let actor = game.player(Seat::One);
    let other = game.player(Seat::Two);
    let ajani = actor
        .battlefield
        .iter()
        .find(|body| body.card.name == AJANI)
        .map_or(0, |body| body.plus_one_counters);
    let power = actor
        .battlefield
        .iter()
        .find(|body| body.card.name == ANGEL)
        .and_then(|body| body.power_toughness())
        .map_or(0, |(power, _)| power);
    println!(
        "TRACE life-gain|{label}|{stage}|{}|{}|{}|{}|{ajani}|{power}",
        actor.life,
        other.life,
        game.stack_size(),
        actor.hand.len()
    );
}

#[test]
fn exquisite_blood_and_sanguine_bond_resolve_as_separate_triggers() {
    use Seat::{One, Two};
    let mut game = fixture(&[BLOOD, BOND, "Mountain"], &[]);
    cast(&mut game, "Lightning Bolt", Target::Player(Two));
    assert_eq!(
        (
            game.player(One).life,
            game.player(Two).life,
            game.stack_size()
        ),
        (20, 17, 1)
    );
    checkpoint(&game, "blood-bond", "damage");
    game.resolve_top().unwrap();
    assert_eq!(
        (
            game.player(One).life,
            game.player(Two).life,
            game.stack_size()
        ),
        (23, 17, 1)
    );
    checkpoint(&game, "blood-bond", "gain");
    game.resolve_top().unwrap();
    assert_eq!(
        (
            game.player(One).life,
            game.player(Two).life,
            game.stack_size()
        ),
        (23, 14, 1)
    );
    checkpoint(&game, "blood-bond", "loss");
    game.resolve_stack().unwrap();
    assert_eq!(game.outcome, Outcome::Win(One));
    assert_eq!((game.player(One).life, game.player(Two).life), (38, -1));
    println!("TRACE life-gain|blood-bond|finished|38|-1|true");
}

#[test]
fn sanguine_bond_uses_the_replaced_life_gain_after_it_leaves_play() {
    use Seat::{One, Two};
    let mut game = fixture(&[BOND, BOON], &[]);
    game.set_life_total(One, 23);
    assert_eq!((game.player(One).life, game.stack_size()), (26, 1));
    game.move_from_battlefield(One, permanent(&game, One, BOND).id, Destination::Hand)
        .unwrap();
    game.resolve_stack().unwrap();
    assert_eq!(game.player(Two).life, 14);
    checkpoint(&game, "life-loss", "source-left");

    let mut game = fixture(&[BOND], &["Plains"; 3]);
    game.set_life_total(One, 23);
    game.add_card_to_zone(Two, PlayerZone::Hand, card("Teferi's Protection"));
    game.cast_with_priority(Two, CastFrom::Hand(0), Target::None, 0)
        .unwrap();
    game.resolve_stack().unwrap();
    assert_eq!(game.player(Two).life, 20);
    checkpoint(&game, "life-loss", "protection");
}

#[test]
fn life_changes_track_the_event_recipient_and_the_chosen_opponent() {
    use Seat::{One, Three, Two};
    let setup = fixture(&[BOND, "Ageless Entity"], &[]);
    let [actor, other] = [One, Two].map(|seat| setup.player(seat).clone());
    let mut third = Player::default();
    third.library.push(card("Forest"));
    let mut game = Game::before_table_play(vec![actor, other, third], One, &[None; 3]).unwrap();
    game.phase = Phase::Main1;
    game.set_life_total(One, 23);
    game.resolve_top().unwrap();
    assert!(game.choose_life_loss_trigger_target(One).is_err());
    game.choose_life_loss_trigger_target(Three).unwrap();
    game.resolve_stack().unwrap();
    assert_eq!((game.player(Two).life, game.player(Three).life), (20, 17));
    assert_eq!(game.player(One).battlefield[1].plus_one_counters, 3);

    let mut game = fixture(&["Mindcrank", "Kavu Predator"], &[]);
    game.set_life_total(Two, 25);
    game.resolve_stack().unwrap();
    assert_eq!(game.player(One).battlefield[1].plus_one_counters, 5);
    game.set_life_total(Two, 21);
    game.resolve_stack().unwrap();
    assert_eq!(game.player(Two).graveyard.len(), 4);
    assert_eq!(game.player(One).graveyard.len(), 0);
}

#[test]
fn spike_feeder_and_archangel_of_thune_can_repeat_the_life_gain() {
    use Seat::{One, Two};
    let mut game = fixture(&[FEEDER, THUNE, "Grizzly Bears"], &["Grizzly Bears"]);
    let play = Play {
        source: permanent(&game, One, FEEDER),
        ability: 1,
        targets: Targets::All,
    };
    let counters =
        |game: &Game, seat, index: usize| game.player(seat).battlefield[index].plus_one_counters;
    for repetition in 1..=3 {
        game.activate_board_ability(play).unwrap();
        assert_eq!(
            (
                game.player(One).life,
                counters(&game, One, 0),
                game.stack_size()
            ),
            (18 + 2 * repetition, 1, 1)
        );
        game.resolve_top().unwrap();
        assert_eq!(
            (
                game.player(One).life,
                counters(&game, One, 0),
                game.stack_size()
            ),
            (20 + 2 * repetition, 1, 1)
        );
        game.resolve_top().unwrap();
        assert_eq!(
            (
                counters(&game, One, 0),
                counters(&game, One, 1),
                counters(&game, One, 2),
                counters(&game, Two, 0)
            ),
            (2, repetition as u16, repetition as u16, 0)
        );
        println!(
            "TRACE life-gain|spike-thune|{repetition}|{}|{}|{}|{}|{}",
            game.player(One).life,
            counters(&game, One, 0),
            counters(&game, One, 1),
            counters(&game, One, 2),
            counters(&game, Two, 0)
        );
    }
}

#[test]
fn archangel_counts_current_creatures_and_applies_counter_replacements_to_each() {
    use Seat::{One, Two};
    let mut game = fixture(
        &[THUNE, "Grizzly Bears", "Hardened Scales", "Mind Stone"],
        &[],
    );
    game.set_life_total(One, 23);
    let bear = permanent(&game, One, "Grizzly Bears");
    game.move_from_battlefield(One, bear.id, Destination::Hand)
        .unwrap();
    game.add_card_to_zone(One, PlayerZone::Battlefield, card("Hill Giant"));
    game.add_card_to_zone(Two, PlayerZone::Battlefield, card("Grizzly Bears"));
    game.resolve_stack().unwrap();
    for body in &game.player(One).battlefield {
        assert_eq!(
            body.plus_one_counters,
            if body.card.has_type("Creature") { 2 } else { 0 }
        );
    }
    assert_eq!(game.player(Two).battlefield[0].plus_one_counters, 0);
    println!(
        "TRACE life-gain|spike-thune|replacement|{}|{}|{}|{}",
        game.player(One).life,
        game.player(One).battlefield[0].plus_one_counters,
        game.player(One)
            .battlefield
            .last()
            .unwrap()
            .plus_one_counters,
        game.player(Two).battlefield[0].plus_one_counters
    );
}

#[test]
fn paying_the_last_counter_kills_spike_feeder_before_its_ability_resolves() {
    use Seat::One;
    for target_self in [false, true] {
        let mut game = fixture(&[FEEDER, "Grizzly Bears", "Forest", "Forest"], &[]);
        let source = permanent(&game, One, FEEDER);
        let gain = Play {
            source,
            ability: 1,
            targets: Targets::All,
        };
        game.activate_board_ability(gain).unwrap();
        game.resolve_stack().unwrap();
        assert_eq!(game.player(One).life, 22);
        let bear = permanent(&game, One, "Grizzly Bears");
        let transfer = Play {
            source,
            ability: 0,
            targets: Targets::One(if target_self { source } else { bear }),
        };
        let invalid = Targets::One(PermanentRef {
            controller: One,
            id: u64::MAX,
        });
        assert!(
            game.activate_board_ability(Play {
                targets: invalid,
                ..transfer
            })
            .is_err()
        );
        assert_eq!(game.player(One).battlefield[0].plus_one_counters, 1);
        assert!(game.player(One).battlefield.iter().all(|body| !body.tapped));
        game.activate_board_ability(transfer).unwrap();
        let died = game
            .player(One)
            .graveyard
            .iter()
            .any(|card| card.name == FEEDER);
        assert!(died);
        assert!(game.activate_board_ability(gain).is_err());
        assert_eq!(game.player(One).battlefield[0].plus_one_counters, 0);
        game.resolve_stack().unwrap();
        let received = game.player(One).battlefield[0].plus_one_counters;
        assert_eq!(received, u16::from(!target_self));
        println!("TRACE life-gain|spike-thune|last-{target_self}|{died}|{received}");
    }
}

#[test]
fn affected_player_orders_the_additional_and_doubling_effects() {
    use Seat::One;
    for (label, order, expected) in [("default", false, 28), ("double-first", true, 27)] {
        let mut game = fixture(&[ANGEL, BOON, AJANI], &[]);
        if order {
            game.set_life_gain_replacement_order(One, vec![permanent(&game, One, BOON)]);
        }
        game.set_life_total(One, 23);
        assert_eq!(game.player(One).life, expected);
        assert_eq!(game.stack_size(), 1);
        assert_eq!(
            game.player(One).battlefield[0].power_toughness(),
            Some((4, 4))
        );
        checkpoint(&game, label, "gained");
        game.resolve_stack().unwrap();
        assert_eq!(game.player(One).battlefield[2].plus_one_counters, 1);
        checkpoint(&game, label, "resolved");
    }

    let mut game = fixture(&[BOON, BOON], &[BOON]);
    game.set_life_total(One, 22);
    assert_eq!(game.player(One).life, 28);
    checkpoint(&game, "multiple-doubles", "gained");
}

#[test]
fn gain_replaced_by_loss_or_nothing_creates_no_life_gain_trigger() {
    use Seat::{One, Two};
    for (label, other, double_first, expected) in [
        ("lose", &[REMEDY][..], false, 17),
        ("double-then-lose", &[REMEDY][..], true, 14),
        ("prevent", &[REMEDY, VORTEX][..], false, 20),
    ] {
        let mut game = fixture(&[BOON, AJANI], other);
        game.add_card_to_zone(Two, PlayerZone::Graveyard, card(FIRE));
        if double_first {
            game.set_life_gain_replacement_order(One, vec![permanent(&game, One, BOON)]);
        }
        game.set_life_total(One, 23);
        assert_eq!(game.player(One).life, expected);
        assert_eq!(game.stack_size(), 0);
        checkpoint(&game, label, "settled");
    }
}

#[test]
fn rain_of_gore_distinguishes_the_ability_controller_from_the_recipient() {
    use Seat::{One, Two};
    let mut spell = fixture(&[RAIN, "Plains", "Wastes", "Wastes"], &[]);
    spell.set_life_total(One, 21);
    assert_eq!(spell.player(One).life, 21);
    checkpoint(&spell, "rain", "no-ability");
    cast(&mut spell, "Revitalize", Target::None);
    assert_eq!(spell.player(One).life, 18);
    assert_eq!(spell.player(One).hand.len(), 1);
    checkpoint(&spell, "rain", "spell");

    let mut talisman = fixture(&["Pristine Talisman"], &[RAIN]);
    mana(&mut talisman, "Pristine Talisman", Color::Colorless);
    assert_eq!(
        (talisman.player(One).life, talisman.player(Two).life),
        (19, 20)
    );
    checkpoint(&talisman, "rain", "mana-ability");

    for (label, recipient) in [("own-target", One), ("opposing-target", Two)] {
        let mut swords = fixture(&[RAIN, "Plains", "Grizzly Bears"], &["Grizzly Bears"]);
        let bear = permanent(&swords, recipient, "Grizzly Bears");
        cast(&mut swords, "Swords to Plowshares", bear.target());
        assert_eq!(
            swords.player(recipient).life,
            if recipient == One { 18 } else { 22 }
        );
        checkpoint(&swords, "rain", label);
    }

    let mut combat = fixture(&["Vampire Nighthawk", BOON], &[RAIN]);
    combat.phase = Phase::Combat;
    combat.combat(&[(0, None)]).unwrap();
    assert_eq!((combat.player(One).life, combat.player(Two).life), (24, 18));
    checkpoint(&combat, "rain", "lifelink");
}

#[test]
fn doctor_strange_compares_life_with_the_actual_starting_total() {
    use Seat::One;
    for (incoming, expected) in [(4, 2), (5, 4)] {
        let mut game = fixture_with_life(&["Doctor Strange, Surgeon", "Grizzly Bears"], &[], 40);
        game.set_life_total(One, 40 + incoming);
        game.advance().unwrap();
        assert_eq!(game.stack_size(), usize::from(incoming == 5));
        checkpoint(
            &game,
            "surgeon",
            if incoming == 4 { "lower" } else { "threshold" },
        );
        game.resolve_stack().unwrap();
        let bear = &game.player(One).battlefield[1];
        assert_eq!(bear.power_toughness(), Some((expected, expected)));
        assert_eq!(bear.keywords().vigilance, incoming == 5);
        println!(
            "TRACE life-gain|surgeon|stats-{incoming}|{expected}|{}",
            bear.keywords().vigilance
        );
    }
}

#[test]
fn drawing_instead_of_gaining_life_can_use_the_updated_amount() {
    use Seat::{One, Two};
    for (label, double_first, expected) in [("draw-first", false, 2), ("double-then-draw", true, 4)]
    {
        let mut game = fixture(&[BOON, AJANI], &[]);
        game.add_card_to_zone(One, PlayerZone::Battlefield, card(LICH));
        game.add_card_to_zone(Two, PlayerZone::Graveyard, card(FIRE));
        if double_first {
            game.set_life_gain_replacement_order(One, vec![permanent(&game, One, BOON)]);
        }
        game.set_life_total(One, 22);
        assert_eq!(game.player(One).life, 20);
        assert_eq!(game.player(One).hand.len(), expected);
        assert_eq!(game.stack_size(), 0);
        checkpoint(&game, label, "settled");
    }
}

fn lich_checkpoint(game: &Game, stage: &str) {
    let player = game.player(Seat::One);
    let next = match game.outcome {
        Outcome::InProgress => "playing",
        Outcome::Win(Seat::One) => "one",
        Outcome::Win(Seat::Two) => "two",
        _ => "other",
    };
    println!(
        "TRACE life-gain|lich|{stage}|{}|{}|{}|{}|{}|{}|{next}",
        player.life,
        game.player(Seat::Two).life,
        player.hand.len(),
        player.graveyard.len(),
        player.exile.len(),
        game.stack_size()
    );
}

fn shock(game: &mut Game<'static>) {
    use Seat::{One, Two};
    let i = game.player(Two).hand.len();
    game.add_card_to_zone(Two, PlayerZone::Hand, card("Shock"));
    game.cast_with_priority(Two, CastFrom::Hand(i), Target::Player(One), 0)
        .unwrap();
    game.resolve_top().unwrap();
}

#[test]
fn lich_replaces_damage_with_exile_and_requires_the_entire_amount() {
    use Seat::One;
    for (count, label) in [(1, "short-graveyard"), (2, "enough-cards")] {
        let mut game = fixture(&[LICH], &["Mountain"]);
        for &name in &["Swamp", "Island"][..count] {
            game.add_card_to_zone(One, PlayerZone::Graveyard, card(name));
        }
        shock(&mut game);
        assert_eq!(game.player(One).life, 20);
        assert_eq!(game.player(One).exile.len(), if count == 2 { 2 } else { 0 });
        assert_eq!(
            game.outcome,
            if count == 2 {
                Outcome::InProgress
            } else {
                Outcome::Win(Seat::Two)
            }
        );
        lich_checkpoint(&game, label);
    }
}

#[test]
fn lich_can_exile_player_selected_cards_and_accept_prevention_first() {
    use Seat::One;
    let mut game = fixture(&[LICH, "Samite Healer"], &["Mountain"]);
    game.add_card_to_zone(One, PlayerZone::Graveyard, card("Forest"));
    let island = game.add_card_to_zone(One, PlayerZone::Graveyard, card("Island"));
    game.set_damage_graveyard_exile_order(One, vec![island]);
    let healer = permanent(&game, One, "Samite Healer");
    game.activate_prevention(One, healer.id, Target::Player(One))
        .unwrap();
    game.resolve_top().unwrap();
    shock(&mut game);
    assert_eq!(game.outcome, Outcome::InProgress);
    assert_eq!(game.player(One).exile.len(), 1);
    assert_eq!(game.player(One).exile[0].name, "Island");
    assert_eq!(game.player(One).graveyard[0].name, "Forest");
    lich_checkpoint(&game, "after-prevention");
}

#[test]
fn lich_replaces_unpreventable_damage() {
    use Seat::One;
    let mut game = fixture(&[LICH, "Mountain", "Mountain"], &["Mountain"]);
    game.add_card_to_zone(One, PlayerZone::Graveyard, card("Forest"));
    cast(&mut game, "Flaring Pain", Target::None);
    assert_eq!(game.player(One).graveyard.len(), 2);
    shock(&mut game);
    assert_eq!(game.outcome, Outcome::InProgress);
    assert_eq!(game.player(One).life, 20);
    assert_eq!(game.player(One).exile.len(), 2);
    lich_checkpoint(&game, "unpreventable");
}

#[test]
fn lich_puts_its_loss_on_the_stack_when_it_leaves() {
    use Seat::{One, Two};
    let mut game = fixture(&[LICH], &["Island"]);
    let lich = permanent(&game, One, LICH);
    game.move_from_battlefield(One, lich.id, Destination::Hand)
        .unwrap();
    assert_eq!(game.outcome, Outcome::InProgress);
    assert_eq!(game.stack_size(), 1);
    lich_checkpoint(&game, "leaves");

    let mut stifled = game.clone();
    let trigger = stifled.abilities_on_stack().next_back().unwrap().id;
    stifled.add_card_to_zone(Two, PlayerZone::Hand, card("Stifle"));
    stifled
        .cast_with_priority(Two, CastFrom::Hand(0), Target::Ability(trigger), 0)
        .unwrap();
    stifled.resolve_top().unwrap();
    assert_eq!(stifled.outcome, Outcome::InProgress);
    assert_eq!(stifled.stack_size(), 0);

    game.resolve_top().unwrap();
    assert_eq!(game.outcome, Outcome::Win(Two));
    lich_checkpoint(&game, "left-and-lost");
}

#[test]
fn lich_draws_from_lifelink_only_for_damage_that_was_dealt() {
    use Seat::{One, Two};
    let mut game = fixture(&[LICH, WUMPUS, "Laboratory Maniac", "Plains", "Swamp"], &[]);
    game.add_card_to_zone(One, PlayerZone::Graveyard, card("Forest"));
    let source = permanent(&game, One, WUMPUS);
    cast(&mut game, "Lifelink", source.target());
    game.activate_board_ability(Play {
        source,
        ability: 0,
        targets: Targets::All,
    })
    .unwrap();
    game.resolve_top().unwrap();
    assert_eq!(game.outcome, Outcome::InProgress);
    assert_eq!(game.player(One).hand.len(), 3);
    assert_eq!(game.player(One).life, 20);
    assert_eq!(game.player(Two).life, 19);
    assert_eq!(game.player(One).exile.len(), 1);
    lich_checkpoint(&game, "lifelink-draws");
}

fn activate_sweep(game: &mut Game, name: &str) {
    let source = permanent(game, Seat::One, name);
    game.activate_board_ability(Play {
        source,
        ability: 0,
        targets: Targets::All,
    })
    .unwrap();
}

fn sweep_checkpoint(game: &Game, stage: &str) {
    let battlefield = |seat| {
        game.player(seat)
            .battlefield
            .iter()
            .filter(|body| body.power_toughness().is_some())
            .map(|body| format!("{}:{}", body.card.name, body.marked_damage()))
            .collect::<Vec<_>>()
            .join(",")
    };
    println!(
        "TRACE life-gain|sweep|{stage}|{}|{}|{}|{}",
        game.player(Seat::One).life,
        game.player(Seat::Two).life,
        battlefield(Seat::One),
        battlefield(Seat::Two)
    );
}

#[test]
fn fixed_sweeps_support_player_only_and_flying_filters() {
    use Seat::{One, Two};
    let mut blocked_air = fixture(&["Hammerfist Giant"], &["Serra Angel", "Grizzly Bears"]);
    activate_sweep(&mut blocked_air, "Hammerfist Giant");
    blocked_air.resolve_top().unwrap();
    assert_eq!(blocked_air.player(One).life, 16);
    assert_eq!(blocked_air.player(Two).life, 16);
    assert!(blocked_air.player(One).battlefield.is_empty());
    assert_eq!(
        blocked_air.player(Two).battlefield[0].card.name,
        "Serra Angel"
    );
    assert_eq!(blocked_air.player(Two).battlefield[0].marked_damage(), 0);
    sweep_checkpoint(&blocked_air, "ground-and-players");

    let mut players_only = fixture(&["Spear Spewer"], &["Grizzly Bears"]);
    activate_sweep(&mut players_only, "Spear Spewer");
    players_only.resolve_top().unwrap();
    assert_eq!(players_only.player(One).life, 19);
    assert_eq!(players_only.player(Two).life, 19);
    assert_eq!(players_only.player(One).battlefield[0].marked_damage(), 0);
    assert_eq!(players_only.player(Two).battlefield[0].marked_damage(), 0);
    sweep_checkpoint(&players_only, "players-only");
}

#[test]
fn sacrificing_a_sweep_source_keeps_its_last_known_lifelink() {
    use Seat::{One, Two};
    let mut game = fixture(
        &["Bloodfire Colossus", "Plains", "Mountain"],
        &["Grizzly Bears"],
    );
    let source = permanent(&game, One, "Bloodfire Colossus");
    cast(&mut game, "Lifelink", source.target());
    activate_sweep(&mut game, "Bloodfire Colossus");
    assert_eq!(game.player(One).graveyard[0].name, "Bloodfire Colossus");
    game.resolve_top().unwrap();
    assert_eq!(game.player(One).life, 32);
    assert_eq!(game.player(Two).life, 14);
    sweep_checkpoint(&game, "sacrificed-with-lifelink");
}
