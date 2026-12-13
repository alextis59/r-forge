use super::{installed_card as card, player};
use forge_native::{
    duel::{AiPolicy, PriorityPlay, choose_priority_play},
    game::{
        CastFrom, Game, Phase, Player,
        Seat::{One, Two},
    },
};

const ILLUSIONS: &str = "Illusions of Grandeur";
const INCOMPLETE: Option<&str> = Some("donate-combo-incomplete");

fn board(islands: usize, hand: &[&str], battlefield: &[&str]) -> Player<'static> {
    let mut p = player();
    for _ in 0..islands {
        p.put_in_play(card("Island"));
    }
    for name in battlefield {
        p.put_in_play(card(name));
    }
    p.hand.extend(hand.iter().map(|n| card(n)));
    p
}
fn verdict(p: &Player, name: &str) -> Option<&'static str> {
    p.donate_cast_problem(p.hand.iter().find(|c| c.name == name).unwrap())
}
fn main_game(mut ai: Player<'static>) -> Game<'static> {
    let mut opp = board(0, &[], &["Hill Giant"]);
    for p in [&mut ai, &mut opp] {
        p.library = vec![card("Runeclaw Bear"); 20];
    }
    let mut g = Game::before_first_upkeep([opp, ai], Two);
    g.phase = Phase::Main1;
    g.check_state_effects();
    g
}
fn chosen(g: &mut Game) -> Option<PriorityPlay> {
    choose_priority_play(
        g,
        Two,
        AiPolicy {
            spell_search: Some(Default::default()),
            ..Default::default()
        },
    )
}
#[test]
fn illusionsAloneIsNotCast() {
    assert_eq!(verdict(&board(7, &[ILLUSIONS], &[]), ILLUSIONS), INCOMPLETE);
}
#[test]
fn illusionsIsCastWithDonateAndTheManaForBoth() {
    assert_eq!(
        verdict(&board(5, &[ILLUSIONS, "Donate"], &[]), ILLUSIONS),
        None
    );
}
#[test]
fn illusionsWaitsForCostReducersInHandToBeDeployed() {
    assert_eq!(
        verdict(
            &board(7, &[ILLUSIONS, "Donate", "Sapphire Medallion"], &[]),
            ILLUSIONS
        ),
        Some("donate-setup-first")
    );
}
#[test]
fn illusionsCanUseAnAlreadyDeployedMedallionForNextTurnDonate() {
    assert_eq!(
        verdict(
            &board(4, &[ILLUSIONS, "Donate"], &["Sapphire Medallion"]),
            ILLUSIONS
        ),
        None
    );
}
#[test]
fn flatMcCanDiscoverARemovedBlueCostReducer() {
    let p = board(0, &["Sapphire Medallion"], &[]);
    let source = &p.hand[0];
    assert!(source.ai_hints().random);
    assert!(source.discoverable_cost_reducer());
}
#[test]
fn channelDoesNotCountAsNextTurnManaForIllusions() {
    use forge_native::game::{Effect, player_effect::PlayerEffect};
    let mut p = board(4, &[ILLUSIONS, "Donate"], &[]);
    let mut channel = card("Channel");
    let [Effect::GrantChannelMana(floor)] = channel.spell.as_ref() else {
        panic!("missing Channel mana ability")
    };
    channel.player_effect = Some(PlayerEffect::ChannelMana(*floor));
    p.command_zone.push(channel);
    assert!(!p.next_turn_mana_sources().any(|b| b.card.name == "Channel"));
    assert_eq!(verdict(&p, ILLUSIONS), INCOMPLETE);
}
#[test]
fn illusionsWaitsForTheManaToPayTheUpkeepAndDonate() {
    assert_eq!(
        verdict(&board(3, &[ILLUSIONS, "Donate"], &[]), ILLUSIONS),
        INCOMPLETE
    );
}
#[test]
fn aLandInHandMakesTheFifthSource() {
    assert_eq!(
        verdict(&board(4, &["Island", ILLUSIONS, "Donate"], &[]), ILLUSIONS),
        None
    );
}
#[test]
fn aSecondIllusionsIsNotCast() {
    assert_eq!(
        verdict(&board(7, &[ILLUSIONS, "Donate"], &[ILLUSIONS]), ILLUSIONS),
        INCOMPLETE
    );
}
#[test]
fn illusionsIsCastWhenTheLifeIsLowEnoughToNeedTheTwenty() {
    let mut p = board(4, &[ILLUSIONS], &[]);
    p.life = 3;
    assert_eq!(verdict(&p, ILLUSIONS), None);
}
#[test]
fn embargoAlsoWantsItsDonate() {
    let mut p = board(5, &["Embargo"], &[]);
    assert_eq!(verdict(&p, "Embargo"), INCOMPLETE);
    p.hand.push(card("Donate"));
    assert_eq!(verdict(&p, "Embargo"), None);
}
#[test]
fn donateWithNothingToGiveIsNotCast() {
    assert_eq!(
        verdict(&board(5, &["Donate"], &[]), "Donate"),
        Some("donate-nothing-to-give")
    );
}
#[test]
fn donateIsCastWhenIllusionsIsInPlay() {
    assert_eq!(
        verdict(&board(5, &["Donate"], &[ILLUSIONS]), "Donate"),
        None
    );
}
#[test]
fn otherSpellsAreNotAffected() {
    let p = board(5, &["Lightning Bolt", "Grizzly Bears"], &[]);
    assert_eq!(verdict(&p, "Lightning Bolt"), None);
    assert_eq!(verdict(&p, "Grizzly Bears"), None);
}
#[test]
fn flatMcCastsDonateForIllusionsAlreadyOnTheBattlefield() {
    let mut g = main_game(board(3, &["Donate"], &[ILLUSIONS]));
    let Some(PriorityPlay::Cast(CastFrom::Hand(i), t)) = chosen(&mut g) else {
        panic!("expected Donate")
    };
    assert_eq!(g.player(Two).hand[i].name, "Donate");
    g.cast_from(CastFrom::Hand(i), t).unwrap();
    g.resolve_stack().unwrap();
    assert!(
        g.player(One)
            .battlefield
            .iter()
            .any(|b| b.card.name == ILLUSIONS && b.card.owner == Some(Two))
    );
}
#[test]
fn flatMcDoesNotCastIllusionsWithoutDonate() {
    let mut g = main_game(board(7, &[ILLUSIONS], &[]));
    assert!(
        !matches!(chosen(&mut g), Some(PriorityPlay::Cast(CastFrom::Hand(i), _)) if g.player(Two).hand[i].name == ILLUSIONS)
    );
}

fn gifted(islands: usize, hand: &[&str], life: i32) -> Game<'static> {
    let mut ai = board(islands, hand, &[]);
    let mut opp = board(0, &[], &[]);
    opp.life = life;
    let mut gift = card(ILLUSIONS);
    gift.owner = Some(Two);
    opp.put_in_play(gift);
    for p in [&mut ai, &mut opp] {
        p.library = vec![card("Runeclaw Bear"); 20];
    }
    let mut g = Game::before_first_upkeep([opp, ai], Two);
    g.phase = Phase::Main1;
    g.check_state_effects();
    g
}
#[test]
fn flatMcUsesLethalRemovalBeforeGushWhenIllusionsWasDonated() {
    verify_finish("Chain of Vapor", 2, 0);
}
#[test]
fn flatMcSetsRepealXToTheDonatedIllusionsManaValue() {
    verify_finish("Repeal", 5, 4);
}
fn verify_finish(spell: &str, lands: usize, x: u16) {
    use forge_native::game::{Outcome, Target};
    let mut g = gifted(lands, &[spell, "Gush"], 20);
    let wanted = Target::Creature {
        controller: One,
        id: g.player(One).battlefield[0].id,
    };
    let Some(PriorityPlay::Cast(src, target)) = chosen(&mut g) else {
        panic!("expected {spell}")
    };
    assert_eq!(src.card(g.player(Two)).unwrap().name, spell);
    assert_eq!(target, wanted);
    g.try_ai_cast(src, |_| target).unwrap();
    assert_eq!(
        g.spell_on_stack(g.top_spell_id().unwrap())
            .unwrap()
            .0
            .x_paid,
        x
    );
    g.resolve_stack().unwrap();
    assert_eq!(g.outcome, Outcome::Win(Two));
}
#[test]
fn donatedIllusionsAboveTwentyLifeIsNotAnImmediateWin() {
    let g = gifted(1, &["Chain of Vapor"], 21);
    assert_eq!(g.donated_finish(Two, [CastFrom::Hand(0)]), None);
}
