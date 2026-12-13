use forge_native::{
    catalog::Catalog,
    duel::parse_card,
    game::{
        Card, CastFrom, Destination, Game, Phase, Player, Seat, Target, card_identity::PlayerZone,
    },
    mana::Color,
};
use std::sync::OnceLock;

const GROVE: &str = "Grove of the Burnwillows";
const FIRE: &str = "Punishing Fire";
const KNIGHT: &str = "Deathless Knight";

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

fn fixture(lands: &[&str], graveyard: &[&str]) -> Game<'static> {
    let mut actor = Player::default();
    for &land in lands {
        actor.put_in_play(card(land));
    }
    actor
        .graveyard
        .extend(graveyard.iter().map(|name| card(name)));
    let mut opponent = Player::default();
    for player in [&mut actor, &mut opponent] {
        player.library = vec![card("Island"); 4];
    }
    let mut game = Game::new([actor, opponent]);
    game.phase = Phase::Main1;
    game
}

fn checkpoint(game: &Game, label: &str, stage: &str, name: &str) {
    let actor = game.player(Seat::One);
    let count = |zone: &[Card]| zone.iter().filter(|card| card.name == name).count();
    let red = actor
        .mana_pool
        .iter()
        .filter(|&&mana| mana & (1 << Color::Red as u8) != 0)
        .count();
    println!(
        "TRACE life-recovery|{label}|{stage}|{}|{}|{}|{red}|{}|{}|{}",
        game.stack_size(),
        actor.life,
        game.player(Seat::Two).life,
        count(&actor.hand),
        count(&actor.graveyard),
        count(&actor.exile)
    );
}

#[test]
fn colored_grove_mana_can_pay_for_the_trigger_it_creates() {
    use Seat::{One, Two};
    for (label, color, pay) in [
        ("colorless", Color::Colorless, false),
        ("red-accept", Color::Red, true),
        ("red-decline", Color::Red, false),
    ] {
        let mut game = fixture(&[GROVE], &[FIRE]);
        let fire = game.player(One).graveyard[0].game_id;
        game.activate_mana(One, game.player(One).battlefield[0].id, color, None)
            .unwrap();
        let colored = color == Color::Red;
        assert_eq!(game.player(Two).life, if colored { 21 } else { 20 });
        assert_eq!(game.stack_size(), usize::from(colored));
        checkpoint(&game, label, "produced", FIRE);
        if colored {
            game.resolve_life_gain_return(pay).unwrap();
        }
        assert_eq!(
            game.player(One).hand.first().and_then(|card| card.game_id),
            if pay { fire } else { None }
        );
        assert_eq!(game.player(One).graveyard.len(), usize::from(!pay));
        assert_eq!(game.player(One).mana_pool.len(), usize::from(!pay));
        assert_eq!(game.stack_size(), 0);
        checkpoint(&game, label, "settled", FIRE);
    }
}

#[test]
fn paying_with_a_fresh_grove_triggers_another_return_for_the_old_visit() {
    use Seat::{One, Two};
    let mut game = fixture(&[GROVE], &[FIRE]);
    game.set_life_total(Two, 21);
    assert_eq!(game.stack_size(), 1);
    checkpoint(&game, "fresh", "triggered", FIRE);
    game.resolve_life_gain_return(true).unwrap();
    assert_eq!(game.player(Two).life, 22);
    assert_eq!(game.player(One).hand[0].name, FIRE);
    assert_eq!(game.stack_size(), 1);
    checkpoint(&game, "fresh", "paid", FIRE);
    assert!(game.resolve_life_gain_return(true).is_err());
    assert_eq!(game.stack_size(), 1);
    game.resolve_top().unwrap();
    assert_eq!(game.stack_size(), 0);
    assert_eq!(game.player(One).hand.len(), 1);
    checkpoint(&game, "fresh", "settled", FIRE);
}

#[test]
fn return_from_paying_for_another_spell_resolves_above_that_spell() {
    use Seat::{One, Two};
    let mut game = fixture(&[GROVE], &[FIRE]);
    game.add_card_to_zone(One, PlayerZone::Hand, card("Lightning Bolt"));
    game.cast_main(0, Target::Player(Two)).unwrap();
    assert_eq!(game.stack_size(), 2);
    checkpoint(&game, "other-spell", "cast", FIRE);
    game.resolve_life_gain_return(false).unwrap();
    assert_eq!(game.stack_size(), 1);
    assert_eq!(game.player(Two).life, 21);
    checkpoint(&game, "other-spell", "declined", FIRE);
    game.resolve_top().unwrap();
    assert_eq!(game.player(Two).life, 18);
    checkpoint(&game, "other-spell", "resolved", FIRE);
}

#[test]
fn a_return_trigger_cannot_move_a_new_visit_to_the_graveyard() {
    use Seat::{One, Two};
    let mut game = fixture(&["Mountain", "Wild Mongrel"], &[FIRE]);
    let original = &game.player(One).graveyard[0];
    let id = original.game_id;
    let visit = original.graveyard_id;
    game.set_life_total(Two, 21);
    game.move_from_graveyard(One, 0, Destination::Hand).unwrap();
    game.activate_discard_pump(One, game.player(One).battlefield[1].id, 0, Color::Green)
        .unwrap();
    game.resolve_top().unwrap();
    let returned = &game.player(One).graveyard[0];
    assert_eq!(returned.game_id, id);
    assert_ne!(returned.graveyard_id, visit);
    assert_eq!(game.stack_size(), 1);
    checkpoint(&game, "new-visit", "reentered", FIRE);
    game.resolve_life_gain_return(true).unwrap();
    assert!(game.player(One).battlefield[0].tapped);
    assert_eq!(game.player(One).graveyard[0].game_id, id);
    assert_eq!(game.stack_size(), 0);
    checkpoint(&game, "new-visit", "settled", FIRE);
}

#[test]
fn frozen_life_totals_do_not_trigger_graveyard_returns() {
    use Seat::{One, Two};
    let mut game = fixture(&[GROVE], &[FIRE]);
    game.add_card_to_zone(Two, PlayerZone::Battlefield, card("Platinum Emperion"));
    game.activate_mana(One, game.player(One).battlefield[0].id, Color::Red, None)
        .unwrap();
    assert_eq!(game.player(Two).life, 20);
    assert_eq!(game.stack_size(), 0);
    checkpoint(&game, "frozen", "produced", FIRE);
}

#[test]
fn a_spell_being_cast_from_the_graveyard_cannot_see_its_own_mana_payment() {
    use Seat::{One, Two};
    let mut game = fixture(&["Swamp", "Swamp", "Swamp", GROVE, "Wastes"], &[FIRE]);
    for index in 0..3 {
        game.activate_mana(
            One,
            game.player(One).battlefield[index].id,
            Color::Black,
            None,
        )
        .unwrap();
    }
    let fire = game.player(One).graveyard[0].graveyard_id.unwrap();
    game.add_card_to_zone(One, PlayerZone::Hand, card("Yawgmoth's Will"));
    game.cast_main(0, Target::None).unwrap();
    game.resolve_top().unwrap();
    game.cast_from(CastFrom::Graveyard(fire), Target::Player(Two))
        .unwrap();
    assert_eq!(game.player(Two).life, 21);
    assert_eq!(game.stack_size(), 1);
    checkpoint(&game, "self-cast", "cast", FIRE);
    game.resolve_top().unwrap();
    assert_eq!(game.player(Two).life, 19);
    assert!(game.player(One).exile.iter().any(|card| card.name == FIRE));
    checkpoint(&game, "self-cast", "resolved", FIRE);
}

#[test]
fn deathless_knight_triggers_on_its_controllers_first_gain_each_turn() {
    use Seat::{One, Two};
    let mut game = fixture(&[], &[]);
    game.set_life_total(One, 21);
    game.add_card_to_zone(One, PlayerZone::Graveyard, card(KNIGHT));
    game.set_life_total(Two, 21);
    game.set_life_total(One, 22);
    assert_eq!(game.stack_size(), 0);
    checkpoint(&game, "knight", "later-gain", KNIGHT);
    while game.active != Two {
        game.advance().unwrap();
    }
    game.set_life_total(One, 22);
    assert_eq!(game.stack_size(), 0);
    checkpoint(&game, "knight", "nothing-gained", KNIGHT);
    game.set_life_total(One, 24);
    game.set_life_total(One, 25);
    assert_eq!(game.stack_size(), 1);
    checkpoint(&game, "knight", "new-turn", KNIGHT);
    game.resolve_top().unwrap();
    assert!(game.player(One).hand.iter().any(|card| card.name == KNIGHT));
    assert!(game.player(One).graveyard.is_empty());
    checkpoint(&game, "knight", "settled", KNIGHT);
}
