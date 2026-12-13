use super::{installed_card, player};
#[path = "../../examples/combo_assembly/fixture.rs"]
mod full_turn;

use forge_native::{
    duel::{AiPolicy, main_phase_with_limit},
    game::{
        CastFrom, Game, Outcome, Phase,
        Seat::{One, Two},
        Target,
    },
};

fn game(
    spell: &str,
    opponent_library: usize,
    lands: &[(&str, usize)],
    dreams: bool,
) -> Game<'static> {
    let mut ai = player();
    let mut opponent = player();
    ai.library = vec![installed_card("Plains"); 20];
    opponent.library = vec![installed_card("Plains"); opponent_library];
    ai.hand.push(installed_card(spell));
    for &(land, copies) in lands {
        for _ in 0..copies {
            ai.put_in_play(installed_card(land));
        }
    }
    if dreams {
        ai.put_in_play(installed_card("Underworld Dreams"));
    }
    let mut g = Game::with_starting_player([opponent, ai], Two);
    g.phase = Phase::Main1;
    g
}

fn stroke(library: usize, copies: usize) -> Game<'static> {
    game(
        "Stroke of Genius",
        library,
        &[
            ("Plains", copies),
            ("Island", copies),
            ("Swamp", copies),
            ("Mountain", copies),
            ("Forest", copies),
        ],
        false,
    )
}

#[test]
fn theFinishingDrawIsMadeAtAnOpponentItEmpties() {
    let g = stroke(3, 5);
    assert_eq!(
        g.finishing_draw(Two, [CastFrom::Hand(0)]),
        Some((CastFrom::Hand(0), Target::Player(One)))
    );
}
#[test]
fn theFinishingDrawIsNotMadeWhenTheLibraryIsTooBig() {
    let g = stroke(30, 2);
    assert_eq!(g.finishing_draw(Two, [CastFrom::Hand(0)]), None);
}
#[test]
fn strokeOfGeniusIsCastAtAnOpponentWhoCanBeDrawnOut() {
    let mut g = stroke(3, 5);
    g.phase = Phase::Main2;
    let policy = AiPolicy {
        spell_search: Some(Default::default()),
        ..Default::default()
    };
    main_phase_with_limit(&mut g, policy, 800).unwrap();
    assert_eq!(g.outcome, Outcome::Win(Two));
    assert!(g.player(Two).hand.is_empty());
    assert_eq!(g.player(One).hand.len(), 3);
}
#[test]
fn peerIntoTheAbyssIsCastWhenUnderworldDreamsKills() {
    let g = game("Peer into the Abyss", 40, &[("Swamp", 10)], true);
    assert_eq!(
        g.finishing_draw(Two, [CastFrom::Hand(0)]),
        Some((CastFrom::Hand(0), Target::Player(One)))
    );
}
#[test]
fn peerIntoTheAbyssWithoutDreamsIsLeftToTheAi() {
    let g = game("Peer into the Abyss", 30, &[("Swamp", 10)], false);
    assert_eq!(g.finishing_draw(Two, [CastFrom::Hand(0)]), None);
}

// These upstream methods give ComboAssembly.next an approval predicate that always returns true.
// The picker here reads the real card names, types and mana costs, independently of spell resolution.
fn planning_card(name: &str) -> forge_native::game::Card<'static> {
    if let Ok(c) = forge_native::duel::parse_card(super::card_database().get(name).unwrap()) {
        return c;
    }
    let mut c = super::evaluation_card(name);
    let cost = c
        .script
        .lines()
        .find_map(|s| s.strip_prefix("ManaCost:"))
        .unwrap();
    c.no_mana_cost = cost == "no cost";
    if !c.no_mana_cost {
        c.cost = cost.parse().unwrap();
    }
    c
}

fn board(hand: &[&str], battlefield: &[&str], lands: &[(&str, usize)]) -> Game<'static> {
    let mut ai = player();
    ai.library = vec![installed_card("Plains"); 20];
    ai.hand.extend(hand.iter().map(|n| planning_card(n)));
    for &(land, copies) in lands {
        let c = installed_card(land);
        for _ in 0..copies {
            ai.put_in_play(c.clone());
        }
    }
    for n in battlefield {
        ai.put_in_play(planning_card(n));
    }
    let mut g = Game::with_starting_player([player(), ai], Two);
    g.phase = Phase::Main1;
    g
}

fn basics(copies: usize) -> [(&'static str, usize); 5] {
    ["Plains", "Island", "Swamp", "Mountain", "Forest"].map(|land| (land, copies))
}

fn next(g: &Game<'static>) -> Option<CastFrom> {
    let candidates: Vec<_> = (0..g.player(Two).hand.len()).map(CastFrom::Hand).collect();
    g.assemble_combo(Two, &candidates, |_| Some(Target::None))
        .map(|(s, _)| s)
}

#[test]
fn theCheapestPieceIsCastFirst() {
    let g = board(
        &["Rings of Brighthearth", "Basalt Monolith"],
        &[],
        &basics(5),
    );
    assert_eq!(next(&g), Some(CastFrom::Hand(1)));
}
#[test]
fn thePiecesAreHeldWithoutTheManaForAll() {
    let g = board(
        &["Rings of Brighthearth", "Basalt Monolith"],
        &[],
        &[("Plains", 3)],
    );
    assert_eq!(next(&g), None);
}
#[test]
fn thePieceInPlayCountsForTheSlot() {
    let g = board(&["Rings of Brighthearth"], &["Basalt Monolith"], &basics(2));
    assert_eq!(next(&g), Some(CastFrom::Hand(0)));
}
#[test]
fn aComboWithItsOwnPlayIsLeftToIt() {
    let g = board(&["Channel", "Fireball"], &[], &basics(5));
    assert_eq!(next(&g), None);
}
#[test]
fn aPieceIsHeldWhenTheOthersAreNotThere() {
    let catalog = forge_native::combo_catalog::Catalog::bundled();
    for e in catalog
        .entries
        .iter()
        .filter(|e| !e.has_dedicated_play() && e.specs.len() >= 2)
    {
        let name = e.specs[0].split(" / ").next().unwrap();
        let g = board(&[name], &[], &basics(5));
        if !g.player(Two).hand[0].is_land() {
            assert_eq!(next(&g), None, "{} with just {name}", e.name);
        }
    }
}

#[test]
fn theComboIsPutTogetherWhenAllItsCardsAreInHand() {
    let catalog = forge_native::combo_catalog::Catalog::bundled();
    let basics = basics(5).map(|(name, _)| installed_card(name));
    for entry in catalog
        .entries
        .iter()
        .filter(|entry| !entry.has_dedicated_play())
    {
        let pieces: Vec<_> = entry
            .specs
            .iter()
            .map(|spec| installed_card(spec.split(" / ").next().unwrap()))
            .collect();
        full_turn::play(entry, &pieces, &basics)
            .unwrap_or_else(|error| panic!("{}: {error}", entry.name));
    }
}

#[test]
fn scapeshiftIsHeldUntilItKills() {
    use forge_native::game::card_identity::PlayerZone;
    let mut g = board(
        &["Scapeshift"],
        &["Valakut, the Molten Pinnacle"],
        &basics(5),
    );
    assert_eq!(next(&g), None);
    for _ in 0..10 {
        g.add_card_to_zone(Two, PlayerZone::Library, installed_card("Mountain"));
    }
    assert_eq!(next(&g), Some(CastFrom::Hand(0)));
}

#[test]
fn walkingBallistaIsNotCastForNothing() {
    let g = board(&["Walking Ballista"], &["Heliod, Sun-Crowned"], &basics(5));
    assert!(
        g.player(Two)
            .battlefield
            .iter()
            .any(|b| b.card.name == "Heliod, Sun-Crowned")
    );
    assert_eq!(
        g.ai_x(CastFrom::Hand(0), Target::None),
        12,
        "two X symbols share 25 mana"
    );
    let choice = next(&g).expect("Heliod in play and enough mana for both X symbols");
    assert_eq!(choice, CastFrom::Hand(0));
    assert!(g.ai_x(choice, Target::None) > 0);
}

pub(super) fn commander_pair_choice(hand: &[&str]) -> Option<CastFrom> {
    next(&board(hand, &[], &basics(5)))
}
