use forge_native::{
    catalog::Catalog,
    duel::{AiPolicy, main_phase_with_limit, parse_card},
    game::{
        Card, CastFrom, Destination, Game, LibraryChoice, Outcome, Phase, Player,
        Seat::{One, Two},
        Target,
    },
};
use std::sync::OnceLock;

const REDCAP: &str = "Murderous Redcap";
const SEER: &str = "Viscera Seer";
const MELIRA: &str = "Melira, Sylvok Outcast";
fn card(name: &str) -> Card<'static> {
    static DB: OnceLock<Catalog> = OnceLock::new();
    parse_card(
        DB.get_or_init(|| Catalog::installed().unwrap())
            .get(name)
            .unwrap(),
    )
    .unwrap()
}
fn game(board: &[&str], hand: &[&str], opponent: &[&str]) -> Game<'static> {
    let (mut me, mut foe) = (Player::default(), Player::default());
    for name in board {
        me.put_in_play(card(name));
    }
    for name in opponent {
        foe.put_in_play(card(name));
    }
    for name in [
        "Swamp", "Swamp", "Swamp", "Swamp", "Island", "Forest", "Mountain",
    ] {
        me.put_in_play(card(name));
    }
    me.hand = hand.iter().map(|n| card(n)).collect();
    me.library = vec![card("Island"), card("Forest")];
    let mut g = Game::before_first_upkeep([me, foe], One);
    g.phase = Phase::Main1;
    g.check_state_effects();
    g
}
fn object(g: &Game, who: forge_native::game::Seat, name: &str) -> u64 {
    g.player(who)
        .battlefield
        .iter()
        .find(|b| b.card.name == name)
        .unwrap()
        .id
}
fn target(g: &Game, who: forge_native::game::Seat, name: &str) -> Target {
    Target::Creature {
        controller: who,
        id: object(g, who, name),
    }
}
fn cast(g: &mut Game, name: &str, t: Target) {
    let i = g
        .player(One)
        .hand
        .iter()
        .position(|c| c.name == name)
        .unwrap();
    g.cast_with_priority(One, CastFrom::Hand(i), t, 0).unwrap();
}
#[test]
fn the_sacrifice_is_paid_now_and_persist_resolves_above_the_scry() {
    for melira in [false, true] {
        let board = if melira {
            vec![SEER, REDCAP, MELIRA]
        } else {
            vec![SEER, REDCAP]
        };
        let mut g = game(&board, &[], &[]);
        let seer = object(&g, One, SEER);
        let first = object(&g, One, REDCAP);
        g.sacrifice_for_scry(One, seer, first).unwrap();
        assert_eq!(
            (
                g.stack_size(),
                g.player(One).graveyard[0].name,
                g.player(One).scry_this_turn
            ),
            (2, REDCAP, 0)
        );
        g.resolve_top().unwrap();
        let body = g
            .player(One)
            .battlefield
            .iter()
            .find(|b| b.card.name == REDCAP)
            .unwrap();
        assert_ne!(body.id, first);
        assert_eq!(body.minus_one_counters, u16::from(!melira));
        assert_eq!(g.stack_size(), 2);
        g.resolve_top().unwrap();
        assert_eq!(g.player(Two).life, if melira { 18 } else { 19 });
        assert!(
            g.resolve_top_with_library_choices(&[LibraryChoice {
                keep: vec![0],
                rest: vec![0]
            }])
            .is_err()
        );
        assert_eq!((g.stack_size(), g.player(One).scry_this_turn), (1, 0));
        g.resolve_top_with_library_choices(&[LibraryChoice {
            keep: vec![],
            rest: vec![0],
        }])
        .unwrap();
        assert_eq!(g.player(One).library.last().unwrap().name, "Island");
        g.sacrifice_for_scry(One, seer, object(&g, One, REDCAP))
            .unwrap();
        assert_eq!(g.stack_size(), if melira { 2 } else { 1 });
        g.resolve_stack().unwrap();
        assert_eq!(g.player(One).scry_this_turn, 2);
        assert_eq!(g.player(Two).life, if melira { 16 } else { 19 });
    }
}
#[test]
fn an_entry_trigger_uses_current_power_or_last_known_power_from_the_same_visit() {
    for leaves in [false, true] {
        let mut g = game(&[], &[REDCAP, "Giant Growth", "Unsummon"], &[]);
        cast(&mut g, REDCAP, Target::None);
        g.resolve_top().unwrap();
        let src = target(&g, One, REDCAP);
        cast(&mut g, "Giant Growth", src);
        g.resolve_top().unwrap();
        if leaves {
            cast(&mut g, "Unsummon", src);
            g.resolve_top().unwrap();
        }
        g.resolve_stack().unwrap();
        assert_eq!(g.player(Two).life, 15);
    }
}
#[test]
fn a_mandatory_creature_target_can_be_friendly_and_must_still_be_legal() {
    let mut g = game(&[], &["Flametongue Kavu"], &["Grizzly Bears"]);
    cast(&mut g, "Flametongue Kavu", Target::None);
    g.resolve_top().unwrap();
    assert!(g.choose_entry_damage_target(Target::Player(Two)).is_err());
    let victim = object(&g, Two, "Grizzly Bears");
    g.choose_entry_damage_target(Target::Creature {
        controller: Two,
        id: victim,
    })
    .unwrap();
    g.move_from_battlefield(Two, victim, Destination::Hand)
        .unwrap();
    g.resolve_stack().unwrap();
    assert_eq!(g.player(Two).life, 20);
    assert_eq!(g.player(Two).hand[0].name, "Grizzly Bears");
    let mut g = game(&[], &["Flametongue Kavu"], &[]);
    cast(&mut g, "Flametongue Kavu", Target::None);
    g.resolve_stack().unwrap();
    assert_eq!(g.player(One).graveyard[0].name, "Flametongue Kavu");
}
#[test]
fn the_seer_can_sacrifice_itself_and_its_ability_can_be_countered() {
    let mut g = game(&[SEER], &["Stifle"], &[]);
    let seer = object(&g, One, SEER);
    let land = object(&g, One, "Island");
    assert!(g.sacrifice_for_scry(One, seer, land).is_err());
    assert_eq!(g.stack_size(), 0);
    g.sacrifice_for_scry(One, seer, seer).unwrap();
    assert_eq!(g.player(One).graveyard[0].name, SEER);
    let id = g.abilities_on_stack().last().unwrap().id;
    cast(&mut g, "Stifle", Target::Ability(id));
    g.resolve_stack().unwrap();
    assert_eq!(g.player(One).scry_this_turn, 0);
}
#[test]
fn the_main_phase_ai_can_assemble_and_finish_the_persist_combo_from_hand() {
    let mut g = game(&["Swamp", "Forest"], &[REDCAP, SEER, MELIRA], &[]);
    main_phase_with_limit(&mut g, AiPolicy::default(), 60).unwrap();
    assert_eq!(g.player(One).hand.len(), 3);
    g.phase = Phase::Main2;
    main_phase_with_limit(&mut g, AiPolicy::default(), 60).unwrap();
    assert_eq!(g.outcome, Outcome::Win(One));
    assert!(g.player(One).hand.is_empty());
    assert!(
        g.player(One)
            .battlefield
            .iter()
            .any(|b| b.card.name == REDCAP && b.minus_one_counters == 0)
    );
}

#[test]
fn an_enchantment_pays_its_printed_cost_and_scries_after_it_leaves() {
    let mut g = game(&["Omen of the Forge", "Grizzly Bears"], &[], &[]);
    let omen = object(&g, One, "Omen of the Forge");
    let other = object(&g, One, "Grizzly Bears");
    assert!(g.sacrifice_for_scry(One, omen, other).is_err());
    let tapped = |g: &Game| {
        g.player(One)
            .battlefield
            .iter()
            .filter(|b| b.tapped)
            .count()
    };
    assert_eq!(tapped(&g), 0);
    g.sacrifice_for_scry(One, omen, omen).unwrap();
    assert_eq!(tapped(&g), 3);
    assert_eq!(g.player(One).graveyard[0].name, "Omen of the Forge");
    g.resolve_top_with_library_choices(&[LibraryChoice {
        keep: vec![1, 0],
        rest: vec![],
    }])
    .unwrap();
    assert_eq!(g.player(One).library.last().unwrap().name, "Island");
    assert_eq!(g.player(One).scry_this_turn, 1);
}

#[test]
fn an_ooze_can_use_a_seers_ability_from_either_graveyard() {
    use forge_native::game::card_identity::PlayerZone;
    let mut g = game(&["Necrotic Ooze", MELIRA, REDCAP], &[], &[]);
    let ooze = object(&g, One, "Necrotic Ooze");
    g.add_card_to_zone(Two, PlayerZone::Graveyard, card(SEER));
    g.check_state_effects();
    g.sacrifice_for_scry(One, ooze, object(&g, One, REDCAP))
        .unwrap();
    g.resolve_stack().unwrap();
    assert_eq!(g.player(Two).life, 18);
    g.exile_from_graveyard(Two, 0).unwrap();
    g.check_state_effects();
    assert!(
        g.sacrifice_for_scry(One, ooze, object(&g, One, REDCAP))
            .is_err()
    );
}
