use super::{installed_card as card, player};
use forge_native::{
    duel::choose_main_cast,
    game::{CastFrom, Game, Phase, Seat::Two},
};

#[test]
fn printWhatTheAiThinksOfCabalTherapy() {
    let (mut opponent, mut ai) = (player(), player());
    ai.put_in_play(card("Swamp"));
    ai.hand.push(card("Cabal Therapy"));
    opponent
        .hand
        .extend(["Lightning Bolt", "Lightning Bolt", "Island"].map(card));
    let mut game = Game::with_starting_player([opponent, ai], Two);
    game.phase = Phase::Main1;
    let therapy = &game.player(Two).hand[0];
    let chain: Vec<_> = therapy
        .first_spell_abilities()
        .map(|(api, _)| api)
        .collect();
    let hints = therapy.ai_hints();
    let discoverable = therapy.discoverable_spell_effects(true);
    let decision = if choose_main_cast(&game) == Some(CastFrom::Hand(0)) {
        "WillPlay"
    } else {
        "CantPlayAi"
    };
    let report = format!(
        "DIAG Cabal Therapy: api={}, sub={}, removeDeckAll={}, isCardRemAIDeck={}, discoverableByFlatMc={}, canPlaySa={}",
        chain[0],
        chain[1],
        hints.ai,
        hints.removed_from_ai(therapy.name, false),
        discoverable,
        decision
    );
    println!("{report}");
    assert_eq!(
        report,
        "DIAG Cabal Therapy: api=NameCard, sub=Discard, removeDeckAll=false, isCardRemAIDeck=false, discoverableByFlatMc=false, canPlaySa=WillPlay"
    );
}

#[test]
fn printWhatTheAiSacrificesToWight() {
    let mut ai = player();
    for name in [
        "Wight of the Reliquary",
        "Griselbrand",
        "Llanowar Elves",
        "Elvish Mystic",
    ] {
        ai.put_in_play(card(name));
    }
    ai.library.push(card("Forest"));
    let mut game = Game::with_starting_player([player(), ai], Two);
    game.phase = Phase::Main1;
    let source = &game.player(Two).battlefield[0];
    let id = source.id;
    assert!(source.card.sacrifice_creature_for_land);
    let cost_type = source
        .card
        .script
        .lines()
        .filter_map(|line| line.strip_prefix("A:"))
        .find_map(|line| {
            line.split_once("Sac<1/")?
                .1
                .split_once('/')
                .map(|(ty, _)| ty)
        })
        .unwrap();
    let victim = game.land_tutor_fodder(Two, id).unwrap();
    let decision = if game.sacrifice_land_search_play(Two).is_some() {
        "WillPlay"
    } else {
        "CantPlayAi"
    };
    let report = format!(
        "DIAG Wight: type={cost_type}, canPlaySa={decision}, sacrifices=[{}]",
        victim.card.name
    );
    println!("{report}");
    assert_eq!(
        report,
        "DIAG Wight: type=Creature.Other, canPlaySa=CantPlayAi, sacrifices=[Llanowar Elves]"
    );
    let victim_id = victim.id;
    game.phase = Phase::Main2;
    assert_eq!(game.sacrifice_land_search_play(Two), Some((id, victim_id)));
}
