use super::{evaluation_card, installed_card, player};
use forge_native::{
    deck_plan::{DeckPlan, Setting},
    game::{Game, Seat::Two},
};

fn guard(with_plan: bool, fodder: &str) -> Option<&'static str> {
    let mut p = player();
    if with_plan {
        for (name, count) in [
            ("Vampire Hexmage", 4),
            ("Dark Depths", 4),
            ("Thespian's Stage", 4),
            ("Lightning Bolt", 4),
            ("Thoughtseize", 4),
            ("Inquisition of Kozilek", 4),
            ("Lotus Petal", 4),
            ("Swamp", 14),
            ("Mountain", 4),
            ("Dark Ritual", 4),
        ] {
            p.library
                .extend(std::iter::repeat_n(evaluation_card(name), count));
        }
        p.deck_plan = DeckPlan::read(p.library.iter(), Setting::Auto);
    }
    let wight = installed_card("Wight of the Reliquary");
    assert!(wight.sacrifice_creature_for_land);
    p.put_in_play(wight);
    let source = p.battlefield[0].id;
    p.put_in_play(installed_card(fodder));
    Game::new([player(), p]).land_tutor_sacrifice_problem(Two, source)
}

#[test]
fn aSacrificeThatWouldThrowAwayAComboPieceIsRefused() {
    assert_eq!(guard(true, "Vampire Hexmage"), Some("sacrifice-key"));
}
#[test]
fn aSacrificeOfOrdinaryFodderIsNotRefused() {
    assert_eq!(guard(true, "Llanowar Elves"), None);
}
#[test]
fn aDeckWithoutAComboPlanSacrificesAsBefore() {
    assert_eq!(guard(false, "Vampire Hexmage"), None);
}
