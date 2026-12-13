use forge_native::{
    catalog::Catalog,
    duel::{AiPolicy, PriorityPlay, choose_priority_play, parse_card},
    game::{
        Attack, Card, CastFrom, Destination, Game, Phase, Player, Seat,
        Seat::{One, Two},
        depths::{BasicSearch, PermanentRef},
    },
};
use std::sync::OnceLock;
fn card(name: &str) -> Card<'static> {
    static DB: OnceLock<Catalog> = OnceLock::new();
    parse_card(
        DB.get_or_init(|| Catalog::installed().unwrap())
            .get(name)
            .unwrap(),
    )
    .unwrap()
}
fn player(board: &[&str], hand: &[&str]) -> Player<'static> {
    let mut p = Player::default();
    for name in board {
        p.put_in_play(card(name));
    }
    p.hand = hand.iter().map(|s| card(s)).collect();
    p
}
fn game(p: Player<'static>, q: Player<'static>) -> Game<'static> {
    let mut g = Game::new([p, q]);
    g.phase = Phase::Main1;
    g
}
fn body(g: &Game, s: Seat, i: usize) -> PermanentRef {
    PermanentRef {
        controller: s,
        id: g.player(s).battlefield[i].id,
    }
}
#[test]
fn boseiju_reduces_only_generic_cost_and_offers_a_typed_land_even_after_indestructible() {
    let mut q = player(&["Darksteel Citadel"], &[]);
    q.library = vec![card("Tropical Island"), card("Wastes")];
    let mut g = game(
        player(
            &["Forest", "Isamaru, Hound of Konda"],
            &["Boseiju, Who Endures"],
        ),
        q,
    );
    let target = body(&g, Two, 0);
    g.activate_channel(One, 0, Some(target)).unwrap();
    assert!(g.player(One).battlefield[0].tapped);
    assert_eq!(g.player(One).graveyard[0].name, "Boseiju, Who Endures");
    assert!(
        g.resolve_channel_search(BasicSearch::Search(Some(0)))
            .is_err()
    );
    assert_eq!(g.stack_size(), 1);
    g.resolve_channel_search(BasicSearch::Search(Some(1)))
        .unwrap();
    assert_eq!(g.player(Two).battlefield.len(), 2);
    assert_eq!(g.player(Two).battlefield[1].card.name, "Tropical Island");
    assert!(!g.player(Two).battlefield[1].tapped);
}
#[test]
fn a_target_leaving_play_prevents_boseijus_land_search_and_stifle_keeps_the_discard() {
    for counter in [true, false] {
        let mut q = player(&["Mutavault", "Island"], &["Stifle"]);
        q.library.push(card("Forest"));
        let mut g = game(player(&["Forest", "Forest"], &["Boseiju, Who Endures"]), q);
        let land = body(&g, Two, 0);
        assert!(g.activate_channel(One, 0, Some(body(&g, One, 0))).is_err());
        assert!(g.activate_channel(One, 0, Some(body(&g, Two, 1))).is_err());
        g.activate_channel(One, 0, Some(land)).unwrap();
        if counter {
            let pending = g.stack_targets().next_back().unwrap().1;
            g.cast_with_priority(Two, CastFrom::Hand(0), pending, 0)
                .unwrap();
        } else {
            g.move_from_battlefield(Two, land.id, Destination::Hand)
                .unwrap();
        }
        g.resolve_stack().unwrap();
        assert_eq!(g.player(Two).library.len(), 1);
        assert_eq!(g.player(One).graveyard.len(), 1);
        assert_eq!(
            g.player(Two)
                .battlefield
                .iter()
                .any(|b| b.card.name == "Mutavault"),
            counter
        );
    }
}
#[test]
fn channeling_otawara_can_return_ones_own_artifact_and_remains_distinct_from_playing_the_land() {
    let mut g = game(
        player(
            &["Island", "Island", "Island", "Island", "Juggernaut"],
            &["Otawara, Soaring City", "Otawara, Soaring City"],
        ),
        Player::default(),
    );
    let target = body(&g, One, 4);
    g.activate_channel(One, 0, Some(target)).unwrap();
    g.resolve_stack().unwrap();
    assert_eq!(g.player(One).hand[1].name, "Juggernaut");
    g.play_land(0).unwrap();
    assert_eq!(
        g.player(One).battlefield.last().unwrap().card.name,
        "Otawara, Soaring City"
    );
    assert!(
        g.player(One)
            .battlefield
            .last()
            .unwrap()
            .card
            .mana_production()
            .is_some()
    );
}
#[test]
fn eiganjo_targets_an_actual_attacker_or_blocker() {
    let mut g = game(
        player(
            &["Grizzly Bears", "Plains", "Plains", "Plains"],
            &["Eiganjo, Seat of the Empire"],
        ),
        player(&["Hill Giant", "Grizzly Bears"], &[]),
    );
    let blocker = body(&g, Two, 0);
    assert!(g.activate_channel(One, 0, Some(blocker)).is_err());
    g.phase = Phase::Combat;
    g.begin_attacks(&[0], |_| true).unwrap();
    g.declare_blocks(&[Attack {
        attacker: 0,
        blockers: vec![0],
    }])
    .unwrap();
    assert!(g.activate_channel(One, 0, Some(body(&g, Two, 1))).is_err());
    g.activate_channel(One, 0, Some(blocker)).unwrap();
    g.resolve_stack().unwrap();
    assert_eq!(g.player(Two).graveyard[0].name, "Hill Giant");
    g.pass_blocker_priority().unwrap();
    assert_eq!(g.player(Two).life, 20);
}
#[test]
fn takenuma_chooses_after_milling_and_recovers_from_an_illegal_choice() {
    let mut p = player(
        &["Swamp", "Swamp", "Swamp", "Swamp"],
        &["Takenuma, Abandoned Mire"],
    );
    p.library = vec![card("Hill Giant"), card("Forest"), card("Llanowar Elves")];
    let mut g = game(p, Player::default());
    g.activate_channel(One, 0, None).unwrap();
    assert!(g.resolve_channel_return(|_| None).is_err());
    assert_eq!(g.player(One).library.len(), 3);
    assert_eq!(g.stack_size(), 1);
    g.resolve_channel_return(|yard| yard.iter().position(|c| c.name == "Llanowar Elves"))
        .unwrap();
    assert!(g.player(One).library.is_empty());
    assert_eq!(g.player(One).hand[0].name, "Llanowar Elves");
}
#[test]
fn sokenzan_applies_token_doubling_and_haste_expires_at_cleanup() {
    let mut g = game(
        player(
            &[
                "Mountain",
                "Mountain",
                "Mountain",
                "Mountain",
                "Doubling Season",
            ],
            &["Sokenzan, Crucible of Defiance"],
        ),
        Player::default(),
    );
    g.activate_channel(One, 0, None).unwrap();
    g.resolve_stack().unwrap();
    let spirits = &g.player(One).battlefield[5..];
    assert_eq!(spirits.len(), 4);
    assert!(
        spirits
            .iter()
            .all(|b| b.has_haste() && b.summoning_sick && b.card.colors == 0)
    );
    g.phase = Phase::End;
    g.advance().unwrap();
    assert!(
        g.player(One).battlefield[5..]
            .iter()
            .all(|b| !b.has_haste())
    );
}
#[test]
fn boseiju_is_considered_for_removal_before_the_ai_uses_it_as_a_land() {
    let mut g = game(
        player(&["Forest", "Forest"], &["Boseiju, Who Endures"]),
        player(&["Juggernaut"], &[]),
    );
    let target = body(&g, Two, 0);
    assert_eq!(
        choose_priority_play(&mut g, One, AiPolicy::default()),
        Some(PriorityPlay::Channel {
            index: 0,
            target: Some(target)
        })
    );
    forge_native::duel::main_phase_with_limit(&mut g, AiPolicy::default(), 1).unwrap();
    assert_eq!(g.player(One).graveyard[0].name, "Boseiju, Who Endures");
    assert_eq!(g.player(Two).graveyard[0].name, "Juggernaut");
    assert_eq!(g.player(One).battlefield.len(), 2);
}
#[test]
fn channel_payment_can_exile_a_spirit_guide_before_the_land_in_hand() {
    let mut g = game(
        player(
            &["Mountain", "Mountain", "Mountain"],
            &["Simian Spirit Guide", "Sokenzan, Crucible of Defiance"],
        ),
        Player::default(),
    );
    g.activate_channel(One, 1, None).unwrap();
    assert_eq!(g.player(One).exile[0].name, "Simian Spirit Guide");
    assert_eq!(
        g.player(One).graveyard[0].name,
        "Sokenzan, Crucible of Defiance"
    );
    assert!(g.player(One).hand.is_empty());
    g.resolve_stack().unwrap();
    assert_eq!(
        g.player(One)
            .battlefield
            .iter()
            .filter(|p| p.card.has_type("Spirit") && p.has_haste())
            .count(),
        2
    );
}
