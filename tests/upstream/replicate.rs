use super::{installed_card, player};
use forge_native::game::{
    CastFrom, Game, Phase, Seat,
    Seat::{One, Two},
    Target,
};

fn paid(stack: &[(&str, Seat)]) -> u16 {
    let mut players = [player(), player()];
    for _ in 0..5 {
        players[Two as usize].put_in_play(installed_card("Island"));
    }
    for &(name, owner) in stack {
        players[owner as usize].hand.push(installed_card(name));
    }
    players[Two as usize]
        .hand
        .push(installed_card("Consign to Memory"));
    let mut g = Game::with_starting_player(players, Two);
    g.phase = Phase::Main1;
    for &(_, owner) in stack {
        g.cast_without_paying(owner, 0, Target::None).unwrap();
    }
    let target = Target::Spell(g.top_spell_id().unwrap());
    g.ai_replicates(Two, CastFrom::Hand(0), target, 10)
}
#[test]
fn replicateIsNotPaidWithOneTargetToCounter() {
    assert_eq!(paid(&[("Sol Ring", One)]), 0);
}
#[test]
fn replicateIsPaidOncePerOtherTarget() {
    assert_eq!(paid(&[("Sol Ring", One), ("Mind Stone", One)]), 1);
}
#[test]
fn replicateIsPaidOncePerOtherTargetWithThreeSpells() {
    assert_eq!(
        paid(&[
            ("Sol Ring", One),
            ("Mind Stone", One),
            ("Wayfarer's Bauble", One)
        ]),
        2
    );
}
#[test]
fn replicateDoesNotCountTheAisOwnSpells() {
    assert_eq!(paid(&[("Sol Ring", Two), ("Mind Stone", One)]), 0);
}

fn vial_board(giants: usize, vials: usize) -> (Game<'static>, u64) {
    let mut p = player();
    p.library.extend(vec![installed_card("Grizzly Bears"); 3]);
    p.library.extend(vec![installed_card("Hill Giant"); giants]);
    for _ in 0..vials {
        p.put_in_play(installed_card("Aether Vial"));
        p.battlefield.last_mut().unwrap().charge_counters = 2;
    }
    let last = p.battlefield.last().unwrap().id;
    (Game::with_starting_player([player(), p], Two), last)
}
#[test]
fn twoVialsAtTheSameNumberDoNotBothStop() {
    let (g, id) = vial_board(2, 2);
    assert!(g.ai_charge_at_upkeep(Two, id));
}
#[test]
fn aLoneVialStaysOnTheBestNumber() {
    let (g, id) = vial_board(1, 1);
    assert!(!g.ai_charge_at_upkeep(Two, id));
}
fn timing_board(land: &str, count: usize, hand: &str, giant: bool) -> Game<'static> {
    let mut p = player();
    let mut q = player();
    for owner in [&mut p, &mut q] {
        owner.library = vec![installed_card("Mountain"); 20];
    }
    for _ in 0..count {
        p.put_in_play(installed_card(land));
    }
    p.hand.push(installed_card(hand));
    if giant {
        q.put_in_play(installed_card("Hill Giant"));
    }
    Game::with_starting_player([q, p], Two)
}
#[test]
fn nothingIsCastInTheUpkeepOrTheDrawStep() {
    let mut g = timing_board("Mountain", 2, "Lightning Bolt", true);
    for phase in [Phase::Upkeep, Phase::Draw] {
        g.phase = phase;
        assert!(
            forge_native::duel::plan_main_casts(&g, 1)
                .unwrap()
                .is_empty()
        );
    }
}
#[test]
fn aFlashCreatureIsNotCastInTheMainPhase() {
    let mut g = timing_board("Forest", 2, "Ambush Viper", false);
    for phase in [Phase::Main1, Phase::Main2] {
        g.phase = phase;
        assert!(
            forge_native::duel::plan_main_casts(&g, 1)
                .unwrap()
                .is_empty()
        );
    }
}
#[test]
fn anExileOnEnteringIsNotCastWithNothingToExile() {
    let mut g = timing_board("Plains", 6, "Leyline Binding", false);
    for phase in [Phase::Main1, Phase::Main2] {
        g.phase = phase;
        assert!(
            forge_native::duel::plan_main_casts(&g, 1)
                .unwrap()
                .is_empty()
        );
    }
}
