use super::*;
#[test]
fn test_104_2a_player_wins_if_all_opponents_left_even_if_he_couldnt_win() {
    let mut p = player();
    p.put_in_play(
        forge_native::duel::parse_card(include_str!("../../fixtures/cards/abyssal_persecutor.txt"))
            .unwrap(),
    );
    p.library.push(Card::plain("Swamp"));
    let mut game = Game::new([p, player()]);
    at(&mut game, 3, Phase::Main1);
    assert_eq!(game.outcome, Outcome::InProgress);
    game.concede(Two);
    won(&game, One, 3);
}
#[test]
fn test_104_2b_effect_may_state_that_player_wins() {
    let mut q = player();
    q.life = 1;
    q.put_in_play(
        forge_native::duel::parse_card(include_str!(
            "../../fixtures/cards/near_death_experience.txt"
        ))
        .unwrap(),
    );
    let mut game = Game::new([player(), q]);
    at(&mut game, 2, Phase::Upkeep);
    game.resolve_stack().unwrap();
    won(&game, Two, 2);
}
fn loses_at_start(life: i32, poison: u16) {
    let mut q = player();
    q.life = life;
    q.poison = poison;
    won(&Game::new([player(), q]), One, 1);
}
#[test]
fn test_104_3b_player_with_zero_life_loses_the_game() {
    loses_at_start(0, 0);
}
#[test]
fn test_104_3b_player_with_less_than_zero_life_loses_the_game() {
    loses_at_start(-1, 0);
}
#[test]
fn test_104_3b_player_with_less_than_zero_life_loses_the_game_only_when_a_player_receives_priority()
{
    let mut p = player();
    p.life = 2;
    let helix =
        forge_native::duel::parse_card(include_str!("../../fixtures/cards/lightning_helix.txt"))
            .unwrap();
    p.hand.push(helix.clone());
    let mut game = Game::new([p, player()]);
    at(&mut game, 1, Phase::Main1);
    cast(&mut game, One, One);
    let [resolved] = game.player(One).graveyard.as_slice() else {
        panic!("expected only Lightning Helix in the graveyard")
    };
    assert!(resolved.graveyard_id.is_some());
    assert_eq!(
        resolved,
        &Card {
            graveyard_id: resolved.graveyard_id,
            ..helix
        }
    );
    assert_eq!(game.player(One).life, 2);
    at(&mut game, 1, Phase::Main2);
    game.concede(Two);
    won(&game, One, 1);
}
#[test]
fn test_104_3b_player_with_less_than_zero_life_loses_the_game_only_when_a_player_receives_priority_variant_with_combat()
 {
    let (mut p, mut q) = (player(), player());
    q.life = 2;
    let creature = |name, size, lifelink| {
        permanent(
            name,
            Permanent::Creature {
                power: size,
                toughness: size,
                lifelink,
                deathtouch: false,
            },
        )
    };
    p.put_in_play(creature("Hill Giant", 3, false));
    p.put_in_play(creature("Grizzly Bears", 2, false));
    q.put_in_play(creature("Ajani's Sunstriker", 2, true));
    let mut game = Game::new([p, q]);
    at(&mut game, 1, Phase::Combat);
    game.combat(&[(0, None), (1, Some(0))]).unwrap();
    assert_eq!(game.phase, Phase::CombatEnd);
    assert_eq!(game.player(Two).life, 1);
    at(&mut game, 1, Phase::Main2);
    game.concede(One);
    won(&game, Two, 1);
}
#[test]
fn test_104_3c_player_who_draws_card_with_empty_library_loses() {
    let mut game = Game::new([player(), player()]);
    at(&mut game, 2, Phase::Draw);
    won(&game, One, 2);
}
#[test]
fn test_104_3c_player_who_draws_more_cards_than_library_contains_draw_as_much_as_possible_and_loses()
 {
    let mut p = player();
    let (island, mountain) = (Card::plain("Island"), Card::plain("Mountain"));
    p.library.extend([island.clone(), mountain.clone()]);
    p.hand.push(
        forge_native::duel::parse_card(include_str!("../../fixtures/cards/tidings.txt")).unwrap(),
    );
    let mut game = Game::new([p, player()]);
    at(&mut game, 1, Phase::Main1);
    cast(&mut game, One, One);
    won(&game, Two, 1);
    assert!(game.player(One).hand.contains(&island));
    assert!(game.player(One).hand.contains(&mountain));
}
#[test]
fn test_104_3d_player_with_ten_poison_counters_loses() {
    loses_at_start(20, 10);
}
#[test]
fn test_104_3d_player_with_more_than_ten_poison_counters_loses() {
    loses_at_start(20, 11);
}
#[test]
fn test_104_3e_effect_may_state_that_player_loses() {
    let (mut p, mut q) = (player(), player());
    q.life = 1;
    let mountain = Card::plain("Mountain");
    p.library.push(mountain.clone());
    p.hand.push(
        forge_native::duel::parse_card(include_str!("../../fixtures/cards/final_fortune.txt"))
            .unwrap(),
    );
    let mut game = Game::new([p, q]);
    at(&mut game, 1, Phase::Main1);
    cast(&mut game, One, One);
    at(&mut game, 2, Phase::Main2);
    assert_eq!(game.player(One).hand, [mountain]);
    game.advance().unwrap();
    won(&game, Two, 2);
}

#[test]
fn test_104_3f_if_a_player_would_win_and_lose_simultaneously_he_loses() {
    use forge_native::{
        game::{
            board_ability::{Play, Targets},
            depths::PermanentRef,
        },
        mana::Color,
    };

    let mut p = player();
    for name in [
        "Laboratory Maniac",
        "Nefarious Lich",
        "Thrashing Wumpus",
        "Lifelink",
    ] {
        p.put_in_play(installed_card(name));
    }
    let source = PermanentRef {
        controller: One,
        id: p.battlefield[2].id,
    };
    p.battlefield[3].enchanted = Some(source);
    // The Java fixture puts the activation directly on the stack. Pay its cost here.
    p.mana_pool.push(1 << Color::Black as u8);
    let mut game = Game::new([p, player()]);
    game.phase = Phase::Main1;
    game.check_state_effects();
    game.activate_board_ability(Play {
        source,
        ability: 0,
        targets: Targets::All,
    })
    .unwrap();
    game.resolve_top().unwrap();
    won(&game, Two, 1);
}
