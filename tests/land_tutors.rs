use forge_native::{
    catalog::Catalog,
    deck_plan::{DeckPlan, Setting},
    duel::{AiPolicy, PriorityPlay, choose_priority_play, parse_card},
    game::{Card, Game, Phase, Player, Seat::One},
};
use std::sync::OnceLock;

fn card(name: &str) -> Card<'static> {
    static CATALOG: OnceLock<Catalog> = OnceLock::new();
    parse_card(
        CATALOG
            .get_or_init(|| Catalog::installed().unwrap())
            .get(name)
            .unwrap(),
    )
    .unwrap()
}

#[test]
fn protected_sacrifices_are_legal_for_the_player_and_search_choices_can_be_retried() {
    let mut p = Player::default();
    for (name, count) in [
        ("Dark Depths", 4),
        ("Vampire Hexmage", 4),
        ("Thespian's Stage", 4),
        ("Swamp", 12),
        ("Lightning Bolt", 8),
        ("Dark Ritual", 4),
    ] {
        p.library.extend(std::iter::repeat_n(card(name), count));
    }
    p.deck_plan = DeckPlan::read(p.library.iter(), Setting::Auto);
    p.put_in_play(card("Wight of the Reliquary"));
    p.put_in_play(card("Vampire Hexmage"));
    let mut g = Game::with_starting_player([p, Player::default()], One);
    g.phase = Phase::Main1;
    let (source, creature) = (
        g.player(One).battlefield[0].id,
        g.player(One).battlefield[1].id,
    );
    assert_eq!(
        g.land_tutor_sacrifice_problem(One, source),
        Some("sacrifice-key")
    );
    assert!(!matches!(
        choose_priority_play(&mut g, One, AiPolicy::default()),
        Some(PriorityPlay::SacrificeForLand { .. })
    ));
    assert!(
        g.activate_sacrifice_land_search(One, source, source)
            .is_err()
    );
    assert!(!g.player(One).battlefield[0].tapped);
    g.activate_sacrifice_land_search(One, source, creature)
        .unwrap();
    assert!(g.resolve_land_tutor(Some(0)).is_err());
    assert_eq!(g.stack_size(), 1);
    let mut declined = g.clone();
    declined.resolve_land_tutor(None).unwrap();
    assert_eq!(declined.player(One).library.len(), 36);
    let depth = g
        .player(One)
        .library
        .iter()
        .rev()
        .position(|c| c.name == "Dark Depths")
        .unwrap();
    g.resolve_land_tutor(Some(depth)).unwrap();
    let depths = g.player(One).battlefield.last().unwrap();
    assert!(depths.tapped && depths.card.name == "Dark Depths");
    assert_eq!(depths.ice_counters, 10);
}

#[test]
fn summoning_sickness_prevents_paying_and_a_sacrificed_token_gives_no_graveyard_bonus() {
    let mut p = Player::default();
    let mut token = card("Grizzly Bears");
    token.is_token = true;
    p.put_in_play(token);
    p.hand.push(card("Wight of the Reliquary"));
    p.library = vec![card("Island"); 4];
    let mut opponent = Player::default();
    opponent.library = vec![card("Swamp"); 4];
    let mut g = Game::with_starting_player([p, opponent], One);
    g.phase = Phase::Main1;
    g.put_from_hand_onto_battlefield(One, 0).unwrap();
    let source = g.player(One).battlefield[1].id;
    let token = g.player(One).battlefield[0].id;
    assert!(
        g.activate_sacrifice_land_search(One, source, token)
            .is_err()
    );
    assert_eq!(g.stack_size(), 0);
    assert_eq!(g.player(One).battlefield.len(), 2);
    let entered_turn = g.turn;
    while g.active != One || g.turn == entered_turn || g.phase != Phase::Main1 {
        g.advance().unwrap();
    }
    // The AI plays its land and holds Wight through the first main phase.
    let Some(PriorityPlay::Land(i)) = choose_priority_play(&mut g, One, AiPolicy::default()) else {
        panic!("expected the land drop first");
    };
    assert_eq!(g.player(One).hand[i].name, "Island");
    g.play_land(i).unwrap();
    assert!(g.sacrifice_land_search_play(One).is_none());
    while g.phase != Phase::Main2 {
        g.advance().unwrap();
    }
    assert!(
        matches!(choose_priority_play(&mut g,One,AiPolicy::default()),Some(PriorityPlay::SacrificeForLand {source: host,creature}) if host == source && creature == token)
    );
    g.activate_sacrifice_land_search(One, source, token)
        .unwrap();
    g.resolve_stack().unwrap();
    assert!(g.player(One).graveyard.is_empty());
    assert_eq!(g.player(One).battlefield[0].power_toughness(), Some((2, 2)));
    assert!(g.player(One).battlefield.last().unwrap().tapped);
}
