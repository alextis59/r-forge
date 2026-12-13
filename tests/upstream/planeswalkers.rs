use super::*;
use forge_native::game::{
    card_identity::PlayerZone,
    depths::PermanentRef,
    loyalty::{Cost, Effect, Targets},
};

fn walker(name: &str, loyalty: u16) -> (Game<'static>, u64) {
    let mut p = player();
    p.put_in_play(installed_card(name));
    p.battlefield[0].loyalty_counters = loyalty;
    let host = p.battlefield[0].id;
    let mut game = Game::with_starting_player([player(), p], Two);
    game.phase = Phase::Main1;
    (game, host)
}

fn add(game: &mut Game<'static>, seat: Seat, name: &str) -> PermanentRef {
    game.add_card_to_zone(seat, PlayerZone::Battlefield, installed_card(name));
    PermanentRef {
        controller: seat,
        id: game.player(seat).battlefield.last().unwrap().id,
    }
}

fn minus_x(loyalty: u16) -> (Game<'static>, u64, usize) {
    let (game, host) = walker("Chandra Nalaar", loyalty);
    let i = game.player(Two).battlefield[0]
        .card
        .loyalty_abilities
        .iter()
        .position(|a| a.cost == Cost::RemoveX)
        .unwrap();
    (game, host, i)
}

fn torch_ability(
    loyalty: u16,
    select: impl Fn(Effect, Cost) -> bool,
) -> (Game<'static>, u64, usize) {
    let (game, host) = walker("Chandra, Torch of Defiance", loyalty);
    let index = game.player(Two).battlefield[0]
        .card
        .loyalty_abilities
        .iter()
        .position(|a| select(a.effect.clone(), a.cost))
        .unwrap();
    (game, host, index)
}

fn torch_removal() -> (Game<'static>, u64, usize) {
    torch_ability(4, |e, _| matches!(e, Effect::Damage { .. }))
}

#[test]
fn aRemovalAbilityIsAimedAtTheirCreature() {
    let (mut g, host, i) = torch_removal();
    add(&mut g, Two, "Vampire Nighthawk");
    let giant = add(&mut g, One, "Hill Giant");
    assert!(g.discovers_loyalty(Two, host, i));
    assert_eq!(
        g.loyalty_target(Two, host, i),
        Some(Targets::Permanent(giant))
    );
}

#[test]
fn aRemovalAbilityWithOnlyItsOwnCreaturesHasNoTarget() {
    let (mut g, host, i) = torch_removal();
    add(&mut g, Two, "Vampire Nighthawk");
    assert_eq!(g.loyalty_target(Two, host, i), None);
}

#[test]
fn aRemovalAbilityWithNoCreatureAtAllIsIdle() {
    let (mut g, host, i) = torch_removal();
    assert_eq!(
        g.loyalty_activation_problem(Two, host, i),
        Some("no-valid-targets")
    );
    add(&mut g, One, "Hill Giant");
    assert_eq!(g.loyalty_activation_problem(Two, host, i), None);
}

#[test]
fn aDiggingPlusAbilityIsDiscoverable() {
    let (g, host, i) = torch_ability(4, |e, _| matches!(e, Effect::ExileCastOrDamage(_)));
    assert!(g.discovers_loyalty(Two, host, i));
}

#[test]
fn anEmblemUltimateIsAPlayForTheRollouts() {
    let (g, host, i) = torch_ability(7, |_, cost| cost == Cost::Remove(7));
    assert!(g.discovers_loyalty(Two, host, i));
    assert_eq!(g.loyalty_activation_problem(Two, host, i), None);
}

#[test]
fn anAbilityWithTwoTargetsIsNotAimedHere() {
    let (mut game, host) = walker("Garruk Wildspeaker", 3);
    add(&mut game, Two, "Forest");
    add(&mut game, Two, "Forest");
    let i = game.player(Two).battlefield[0]
        .card
        .loyalty_abilities
        .iter()
        .position(|a| a.effect == Effect::UntapTwoLands)
        .unwrap();
    assert!(game.discovers_loyalty(Two, host, i));
    assert_eq!(game.loyalty_target(Two, host, i), None);
    assert!(
        game.loyalty_plays(Two)
            .iter()
            .any(|(_, p)| p.ability == i && matches!(p.targets, Targets::TwoLands(a,b) if a != b))
    );
}

#[test]
fn aMinusTokenMakerIsDiscoverable() {
    let (game, host) = walker("Garruk Wildspeaker", 3);
    let i = game.player(Two).battlefield[0]
        .card
        .loyalty_abilities
        .iter()
        .position(|a| matches!(a.effect, Effect::Tokens(_)))
        .unwrap();
    assert!(game.discovers_loyalty(Two, host, i));
}

#[test]
fn xDamageIsExactlyWhatKillsTheBestCreatureItCan() {
    let (mut g, host, i) = minus_x(6);
    let giant = add(&mut g, One, "Hill Giant");
    add(&mut g, One, "Grizzly Bears");
    let plan = g.loyalty_x_plan(Two, host, i).unwrap();
    assert_eq!((plan.x, plan.targets), (3, Targets::Permanent(giant)));
    assert!(g.discovers_loyalty(Two, host, i));
}

#[test]
fn xDamageNeverKillsThePlaneswalker() {
    let (mut g, host, i) = minus_x(2);
    add(&mut g, One, "Grizzly Bears");
    assert_eq!(g.loyalty_x_plan(Two, host, i), None);
    assert!(!g.discovers_loyalty(Two, host, i));
}

#[test]
fn xDamageIsNeverAimedAtItsOwnCreature() {
    let (mut g, host, i) = minus_x(6);
    add(&mut g, Two, "Grizzly Bears");
    assert_eq!(g.loyalty_x_plan(Two, host, i), None);
}

#[test]
fn xDamageIgnoresACreatureTooBigToKill() {
    let (mut g, host, i) = minus_x(4);
    add(&mut g, One, "Craw Wurm");
    assert_eq!(g.loyalty_x_plan(Two, host, i), None);
}

fn flamecaller() -> (Game<'static>, u64, usize) {
    let (game, host) = walker("Chandra, Flamecaller", 4);
    let i = game.player(Two).battlefield[0]
        .card
        .loyalty_abilities
        .iter()
        .position(|a| a.cost == Cost::RemoveX)
        .unwrap();
    (game, host, i)
}

#[test]
fn anAbilityWithXInItsLoyaltyCostIsNotDiscovered() {
    let (g, host, i) = flamecaller();
    assert!(!g.discovers_loyalty(Two, host, i));
}

#[test]
fn aSweepTakesTheSmallestXThatKillsTheirs() {
    let (mut g, host, i) = flamecaller();
    add(&mut g, One, "Grizzly Bears");
    add(&mut g, One, "Grizzly Bears");
    let plan = g.loyalty_x_plan(Two, host, i).unwrap();
    assert_eq!((plan.x, plan.targets), (2, Targets::None));
    assert!(g.discovers_loyalty(Two, host, i));
}

#[test]
fn aSweepThatKillsMoreOfTheAisThanOfTheirsIsNotPlayed() {
    let (mut g, host, i) = flamecaller();
    add(&mut g, One, "Grizzly Bears");
    add(&mut g, Two, "Grizzly Bears");
    add(&mut g, Two, "Grizzly Bears");
    assert_eq!(g.loyalty_x_plan(Two, host, i), None);
    assert!(!g.discovers_loyalty(Two, host, i));
}

#[test]
fn aSweepWithNothingToKillIsNotPlayed() {
    let (mut g, host, i) = flamecaller();
    add(&mut g, One, "Craw Wurm");
    assert_eq!(g.loyalty_x_plan(Two, host, i), None);
}

fn sorin() -> (Game<'static>, u64) {
    walker("Sorin, Imperious Bloodlord", 4)
}

#[test]
fn sorinsPumpIsDiscoverable() {
    let (g, source) = sorin();
    assert!(matches!(
        g.player(Two).battlefield[0].card.loyalty_abilities[0].effect,
        Effect::TribalPump(_)
    ));
    assert!(g.discovers_loyalty(Two, source, 0));
}

#[test]
fn sorinsSacrificeIsDiscoverable() {
    let (g, source) = sorin();
    assert!(matches!(
        g.player(Two).battlefield[0].card.loyalty_abilities[1].effect,
        Effect::SacrificeForDrain { .. }
    ));
    assert!(g.discovers_loyalty(Two, source, 1));
}

#[test]
fn sorinsPumpIsAimedAtTheAisBestCreature() {
    let (mut g, source) = sorin();
    add(&mut g, Two, "Grizzly Bears");
    let best = add(&mut g, Two, "Vampire Nighthawk");
    add(&mut g, One, "Hill Giant");
    assert_eq!(
        g.loyalty_target(Two, source, 0),
        Some(Targets::Permanent(best))
    );
}

#[test]
fn sorinsPumpWithoutACreatureHasNoTarget() {
    let (mut g, source) = sorin();
    add(&mut g, One, "Hill Giant");
    assert_eq!(g.loyalty_target(Two, source, 0), None);
}

#[test]
fn aPutFromHandAbilityNeedsTheCardInHand() {
    let (mut g, source) = sorin();
    assert_eq!(
        g.loyalty_activation_problem(Two, source, 2),
        Some("nothing-to-affect")
    );
    g.add_card_to_zone(Two, PlayerZone::Hand, installed_card("Vampire Nighthawk"));
    assert_eq!(g.loyalty_activation_problem(Two, source, 2), None);
    assert!(g.discovers_loyalty(Two, source, 2));
}

fn first_play_host(mut g: Game<'static>) -> Option<&'static str> {
    use forge_native::duel::{AiPolicy, PriorityPlay, choose_priority_play};
    for seat in [One, Two] {
        for _ in 0..20 {
            g.add_card_to_zone(seat, PlayerZone::Library, installed_card("Forest"));
        }
    }
    g.check_state_effects();
    let policy = AiPolicy {
        spell_search: Some(forge_native::monte_carlo::Config {
            budget: std::time::Duration::from_secs(10),
            ..Default::default()
        }),
        ..Default::default()
    };
    let PriorityPlay::Loyalty(play) = choose_priority_play(&mut g, Two, policy)? else {
        return None;
    };
    g.player(Two)
        .battlefield
        .iter()
        .find(|b| b.id == play.source)
        .map(|b| b.card.name)
}

#[test]
fn flatMcActivatesSorinWithAVampireInPlay() {
    let (mut g, _) = sorin();
    add(&mut g, Two, "Vampire Nighthawk");
    assert_eq!(first_play_host(g), Some("Sorin, Imperious Bloodlord"));
}

#[test]
fn flatMcActivatesSorinEvenWithoutACreature() {
    let (g, _) = sorin();
    assert_eq!(first_play_host(g), Some("Sorin, Imperious Bloodlord"));
}

#[test]
fn anAbilityThatIsNotAPlaneswalkerIsNotDiscoveredByThisRule() {
    let mut g = Game::with_starting_player([player(), player()], Two);
    let bears = add(&mut g, Two, "Grizzly Bears");
    g.phase = Phase::Main1;
    assert!(!g.discovers_loyalty(Two, bears.id, 0));
    assert!(g.loyalty_plays(Two).is_empty());
}

#[test]
fn anEncouragingAbilityIsAimedAtTheAisOwnCreature() {
    let (mut g, host) = walker("Elspeth, Knight-Errant", 4);
    add(&mut g, One, "Hill Giant");
    let best = add(&mut g, Two, "Vampire Nighthawk");
    let i = g.player(Two).battlefield[0]
        .card
        .loyalty_abilities
        .iter()
        .position(|a| matches!(a.effect, Effect::FlyingPump { .. }))
        .unwrap();
    assert!(g.discovers_loyalty(Two, host, i));
    assert_eq!(
        g.loyalty_target(Two, host, i),
        Some(Targets::Permanent(best))
    );
}

#[test]
fn anEncouragingAbilityWithOnlyTheirCreaturesHasNoTarget() {
    let (mut g, host) = walker("Elspeth, Knight-Errant", 4);
    add(&mut g, One, "Hill Giant");
    assert_eq!(g.loyalty_target(Two, host, 1), None);
}

#[test]
fn flatMcActivatesElspethWithACreatureToEncourage() {
    let (mut g, _) = walker("Elspeth, Knight-Errant", 4);
    add(&mut g, Two, "Vampire Nighthawk");
    assert_eq!(first_play_host(g), Some("Elspeth, Knight-Errant"));
}

#[test]
fn aDrawingPlusAbilityIsDiscoverable() {
    let (game, host) = walker("Teferi, Hero of Dominaria", 4);
    let i = game.player(Two).battlefield[0]
        .card
        .loyalty_abilities
        .iter()
        .position(|a| matches!(a.effect, Effect::DrawThenUntapAtEnd { .. }))
        .unwrap();
    assert!(game.discovers_loyalty(Two, host, i));
}

#[test]
fn flatMcActivatesTeferi() {
    let (g, _) = walker("Teferi, Hero of Dominaria", 4);
    assert_eq!(first_play_host(g), Some("Teferi, Hero of Dominaria"));
}

#[test]
fn otherXAbilitiesAreLeftToTheHeuristics() {
    let (mut g, host) = walker("Ugin, the Spirit Dragon", 7);
    add(&mut g, One, "Grizzly Bears");
    let i = g.player(Two).battlefield[0]
        .card
        .loyalty_abilities
        .iter()
        .position(|a| a.effect == Effect::ExileColoredUpToX)
        .unwrap();
    assert_eq!(g.loyalty_x_plan(Two, host, i), None);
    assert!(!g.discovers_loyalty(Two, host, i));
}

#[test]
fn aTokenMakingZeroAbilityIsDiscoverableAndNotIdle() {
    let (g, host) = walker("Gideon, Ally of Zendikar", 4);
    let i = g.player(Two).battlefield[0]
        .card
        .loyalty_abilities
        .iter()
        .position(|a| matches!(a.effect, Effect::Tokens(_)) && a.cost == Cost::Add(0))
        .unwrap();
    assert!(g.discovers_loyalty(Two, host, i));
    assert_eq!(g.loyalty_activation_problem(Two, host, i), None);
}

#[test]
fn anAnimatingPlusAbilityIsDiscoverable() {
    let (g, host) = walker("Gideon, Ally of Zendikar", 4);
    let i = g.player(Two).battlefield[0]
        .card
        .loyalty_abilities
        .iter()
        .position(|a| matches!(a.effect, Effect::Animate { .. }))
        .unwrap();
    assert!(g.discovers_loyalty(Two, host, i));
    assert_eq!(g.loyalty_activation_problem(Two, host, i), None);
}

#[test]
fn aDiscardPlusAbilityIsDiscoverable() {
    let (game, host) = walker("Liliana of the Veil", 3);
    let ability = game.player(Two).battlefield[0]
        .card
        .loyalty_abilities
        .iter()
        .position(|a| a.effect == Effect::EachDiscardsOne)
        .unwrap();
    assert!(game.discovers_loyalty(Two, host, ability));
}

#[test]
fn aPlayerTargetingAbilityIsAimedAtTheOpponent() {
    let (mut game, host) = walker("Liliana of the Veil", 3);
    let ability = game.player(Two).battlefield[0]
        .card
        .loyalty_abilities
        .iter()
        .position(|a| a.effect == Effect::TargetSacrificesCreature)
        .unwrap();
    add(&mut game, One, "Hill Giant");
    assert_eq!(
        game.loyalty_target(Two, host, ability),
        Some(Targets::Player(One))
    );
}
