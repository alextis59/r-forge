use super::*;
use forge_native::duel::choose_main_spell;
use std::time::Duration;

fn board(spell: &str, permanents: &[(&str, usize, bool)], bears: bool) -> Game<'static> {
    let mut ai = player();
    for &(name, count, sick) in permanents {
        for _ in 0..count {
            ai.put_in_play(installed_card(name));
            ai.battlefield.last_mut().unwrap().summoning_sick = sick;
        }
    }
    ai.hand.push(installed_card(spell));
    let mut opp = player();
    if bears {
        opp.put_in_play(installed_card("Grizzly Bears"));
        opp.battlefield[0].summoning_sick = true;
    }
    let mut game = Game::new([opp, ai]);
    game.active = Two;
    game.phase = Phase::Main1;
    game.set_random_seed(0);
    game
}
fn payment(game: &Game) -> Vec<forge_native::mana::Payment> {
    let p = game.player(Two);
    let spell = &p.hand[0];
    p.plan_spell_payment(spell, spell.cost, 0).unwrap()
}
#[test]
fn scanSeesConvokeOnlySpellInMainOne() {
    let game = board("Stoke the Flames", &[("Raging Goblin", 4, true)], false);
    assert!(
        game.actionable_hand(Two, Duration::from_millis(5000))
            .contains(&0)
    );
}
#[test]
fn landsPayBeforeCreatures() {
    let game = board(
        "Stoke the Flames",
        &[("Mountain", 4, false), ("Hill Giant", 4, true)],
        false,
    );
    assert!(payment(&game).iter().all(|p| !p.convoked));
}
#[test]
fn aiConvokesWithCreaturesThatCannotAttack() {
    let game = board("Martyr's Soul", &[("Savannah Lions", 3, true)], false);
    assert_eq!(choose_main_spell(&game), Some(0));
}
#[test]
fn aiRatherAttacksThanConvokesWithItsAttackers() {
    let game = board("Martyr's Soul", &[("Savannah Lions", 3, false)], false);
    assert_eq!(payment(&game).len(), 3);
    assert_eq!(choose_main_spell(&game), None);
}
#[test]
fn aiKeepsNextTurnsBlockersInMainOne() {
    let game = board(
        "Martyr's Soul",
        &[("Hill Giant", 2, true), ("Savannah Lions", 1, true)],
        true,
    );
    assert_eq!(payment(&game).len(), 3);
    assert_eq!(choose_main_spell(&game), None);
}
