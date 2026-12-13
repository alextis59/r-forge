use super::*;

#[test]
fn optionalPayLifeTriggerRespectsLifeSafety() {
    for (life, should_tutor) in [(20, true), (5, false)] {
        let mut p = player();
        p.put_in_play(installed_card("Bringer of the Black Dawn"));
        p.library.extend(vec![installed_card("Forest"); 6]);
        p.library.push(installed_card("Griselbrand"));
        p.life = life;
        let mut game = Game::with_starting_player([player(), p], Two);
        let source = &game.player(Two).battlefield[0].card;
        let life_cost = source.upkeep_life_tutor.expect("missing upkeep tutor");
        assert_eq!(
            game.wants_to_pay_for_upkeep_tutor(Two, life_cost),
            should_tutor
        );
        game.resolve_stack().unwrap();
        assert_eq!(
            game.player(Two).life,
            if should_tutor { life - 2 } else { life }
        );
        assert_eq!(
            game.player(Two).library.last().unwrap().name,
            if should_tutor {
                "Forest"
            } else {
                "Griselbrand"
            }
        );
    }
}
