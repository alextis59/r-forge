use forge_native::{
    catalog::Catalog,
    duel::parse_card,
    game::{
        Card, CastFrom, Destination, Game, Phase, Player,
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

fn setup(lands: &[&str], treasures: usize, opponent: Player<'static>) -> Game<'static> {
    let mut player = Player::default();
    player.library.extend([card("Forest"), card("Island")]);
    for &name in lands {
        player.put_in_play(card(name));
    }
    let mut game = Game::new([player, opponent]);
    game.phase = Phase::Main1;
    let token_spell = parse_card("Name:Test Treasure\nManaCost:0\nTypes:Instant\nA:SP$ Token | TokenScript$ c_a_treasure_sac\n").unwrap();
    for _ in 0..treasures {
        let index = game.player(One).hand.len();
        game.add_card_to_zone(One, PlayerZone::Hand, token_spell.clone());
        game.cast_without_paying(One, index, Target::None).unwrap();
        game.resolve_stack().unwrap();
    }
    game
}

fn cast(game: &mut Game<'static>, name: &str, target: Target) {
    let index = game.player(One).hand.len();
    game.add_card_to_zone(One, PlayerZone::Hand, card(name));
    game.cast_main(index, target).unwrap();
    game.resolve_top().unwrap();
}

fn blink(game: &mut Game<'static>, id: u64) {
    game.add_card_to_zone(One, PlayerZone::Battlefield, card("Plains"));
    let index = game.player(One).hand.len();
    game.add_card_to_zone(One, PlayerZone::Hand, card("Cloudshift"));
    game.cast_target_clauses(
        One,
        CastFrom::Hand(index),
        &[&[Target::Creature {
            controller: One,
            id,
        }]],
    )
    .unwrap();
    game.resolve_top().unwrap();
}

fn treasures(game: &Game<'_>) -> usize {
    game.player(One)
        .battlefield
        .iter()
        .filter(|body| body.card.is_token && body.card.has_type("Treasure"))
        .count()
}

#[test]
fn hexblade_draws_and_loses_life_only_for_its_treasure_paid_cast() {
    for paid in [false, true] {
        let lands = if paid {
            &["Swamp"][..]
        } else {
            &["Swamp", "Swamp"][..]
        };
        let mut game = setup(lands, usize::from(paid), Player::default());
        if paid {
            let token = game.player(One).battlefield[1].id;
            game.activate_mana(One, token, Color::Black, None).unwrap();
        }
        cast(&mut game, "Hired Hexblade", Target::None);
        let triggers = game.stack_size();
        assert_eq!(triggers, usize::from(paid));
        assert_eq!(game.player(One).life, 20);
        game.resolve_stack().unwrap();
        let cards = game.player(One).hand.len();
        let life = game.player(One).life;
        assert_eq!(cards, usize::from(paid));
        assert_eq!(life, 20 - i32::from(paid));
        println!("TRACE treasure-spent|hexblade-{paid}|{triggers}|{cards}|{life}");
        if paid {
            let id = game.player(One).battlefield.last().unwrap().id;
            blink(&mut game, id);
            assert_eq!(game.stack_size(), 0);
            assert_eq!(game.player(One).life, life);
            assert_eq!(game.player(One).hand.len(), cards);
            println!("TRACE treasure-spent|hexblade-blink|0|{cards}|{life}");
        }
    }
}

#[test]
fn sell_sword_gains_both_keywords_for_the_original_battlefield_visit() {
    for paid in [false, true] {
        let lands = if paid {
            &["Mountain"; 3][..]
        } else {
            &["Mountain"; 4][..]
        };
        let mut game = setup(lands, usize::from(paid), Player::default());
        cast(&mut game, "Jaded Sell-Sword", Target::None);
        let triggers = game.stack_size();
        assert_eq!(triggers, usize::from(paid));
        if paid {
            let mut departed = game.clone();
            let body = departed.player(One).battlefield.last().unwrap();
            let identity = body.card.game_id;
            let id = body.id;
            blink(&mut departed, id);
            assert_eq!(departed.stack_size(), 1);
            departed.resolve_stack().unwrap();
            let returned = departed.player(One).battlefield.last().unwrap();
            assert_eq!(returned.card.game_id, identity);
            assert!(!returned.keywords().first_strike && !returned.has_haste());
        }
        game.resolve_stack().unwrap();
        let body = game.player(One).battlefield.last().unwrap();
        assert_eq!(body.keywords().first_strike, paid);
        assert_eq!(body.has_haste(), paid);
        println!(
            "TRACE treasure-spent|sell-sword-{paid}|{triggers}|{}|{}",
            body.keywords().first_strike,
            body.has_haste()
        );
    }
}

#[test]
fn marut_remembers_the_actual_payment_after_leaving_before_its_trigger_resolves() {
    for paid in [0, 2] {
        let lands = ["Island"; 8];
        let mut game = setup(&lands[..8 - paid], paid, Player::default());
        cast(&mut game, "Marut", Target::None);
        assert_eq!(treasures(&game), 0);
        let triggers = game.stack_size();
        assert_eq!(triggers, usize::from(paid != 0));
        let id = game.player(One).battlefield.last().unwrap().id;
        game.move_from_battlefield(One, id, Destination::Graveyard)
            .unwrap();
        game.resolve_stack().unwrap();
        assert_eq!(treasures(&game), paid);
        println!(
            "TRACE treasure-spent|marut-{paid}|{triggers}|{}",
            treasures(&game)
        );
    }
}

#[test]
fn price_of_loyalty_only_conditions_the_power_bonus_on_the_payment() {
    for paid in [false, true] {
        let mut opponent = Player::default();
        opponent.put_in_play(card("Hill Giant"));
        opponent.battlefield[0].tapped = true;
        let lands = if paid {
            &["Mountain"; 2][..]
        } else {
            &["Mountain"; 3][..]
        };
        let mut game = setup(lands, usize::from(paid), opponent);
        let giant = &game.player(Two).battlefield[0];
        let identity = giant.card.game_id;
        let giant_id = giant.id;
        cast(
            &mut game,
            "Price of Loyalty",
            Target::Creature {
                controller: Two,
                id: giant_id,
            },
        );
        assert!(game.player(Two).battlefield.is_empty());
        let borrowed = game.player(One).battlefield.last().unwrap();
        let (power, toughness) = borrowed.power_toughness().unwrap();
        assert_eq!(borrowed.card.game_id, identity);
        assert_eq!((power, toughness), (3 + 2 * u16::from(paid), 3));
        assert!(borrowed.has_haste());
        assert!(!borrowed.tapped);
        println!(
            "TRACE treasure-spent|price-{paid}|{power}|{toughness}|{}|{}",
            borrowed.has_haste(),
            borrowed.tapped
        );
        game.phase = Phase::End;
        game.advance().unwrap();
        let returned = game.player(Two).battlefield.last().unwrap();
        assert_eq!(returned.card.game_id, identity);
        assert_eq!(returned.power_toughness(), Some((3, 3)));
        assert!(!returned.has_haste());
    }
}

#[test]
fn jetmirs_fixer_puts_on_a_counter_instead_of_a_temporary_pump() {
    let name = "Jetmir's Fixer";
    for paid in [false, true] {
        let lands = if paid {
            &["Mountain"][..]
        } else {
            &["Mountain", "Forest"][..]
        };
        let mut game = setup(lands, usize::from(paid), Player::default());
        game.add_card_to_zone(One, PlayerZone::Battlefield, card(name));
        let id = game.player(One).battlefield.last().unwrap().id;
        game.activate_board_ability(Play {
            source: PermanentRef {
                controller: One,
                id,
            },
            ability: 0,
            targets: Targets::All,
        })
        .unwrap();
        game.resolve_stack().unwrap();
        let body = game.player(One).battlefield.last().unwrap();
        let counters = body.plus_one_counters;
        assert_eq!(counters, u16::from(paid));
        assert_eq!(body.power_toughness(), Some((3, 3)));
        game.phase = Phase::End;
        game.advance().unwrap();
        let (power, _) = game
            .player(One)
            .battlefield
            .last()
            .unwrap()
            .power_toughness()
            .unwrap();
        assert_eq!(power, 2 + u16::from(paid));
        println!("TRACE treasure-spent|fixer-{paid}|{counters}|{power}");
    }
}

#[test]
fn forsworn_paladin_creates_treasure_and_conditions_deathtouch_on_spending_it() {
    for paid in [false, true] {
        let mut one = Player::default();
        one.put_in_play(card("Forsworn Paladin"));
        one.battlefield[0].summoning_sick = false;
        one.put_in_play(card("Grizzly Bears"));
        for _ in 0..if paid { 4 } else { 3 } {
            one.put_in_play(card("Swamp"));
        }
        let mut game = Game::new([one, Player::default()]);
        game.phase = Phase::Main1;
        let source = PermanentRef {
            controller: One,
            id: game.player(One).battlefield[0].id,
        };
        let target = PermanentRef {
            controller: One,
            id: game.player(One).battlefield[1].id,
        };
        if paid {
            game.activate_board_ability(Play {
                source,
                ability: 0,
                targets: Targets::All,
            })
            .unwrap();
            assert_eq!(game.player(One).life, 19);
            assert!(game.player(One).battlefield[0].tapped);
            game.resolve_stack().unwrap();
            assert_eq!(treasures(&game), 1);
        }
        game.activate_board_ability(Play {
            source,
            ability: 1,
            targets: Targets::One(target),
        })
        .unwrap();
        game.resolve_stack().unwrap();
        let bear = &game.player(One).battlefield[1];
        assert_eq!(bear.power_toughness(), Some((4, 2)));
        assert_eq!(bear.keywords().deathtouch, paid);
        let life = game.player(One).life;
        assert_eq!(life, 20 - i32::from(paid));
        assert_eq!(treasures(&game), 0);
        println!(
            "TRACE treasure-spent|paladin-{paid}|4|{}|{life}",
            bear.keywords().deathtouch
        );
    }
}
