use forge_native::{
    catalog::Catalog,
    duel::{AiPolicy, PriorityPlay, choose_priority_play, parse_card},
    game::{
        Card, CastFrom, CommanderId, Destination, Game, Outcome, Phase, Player,
        Seat::{One, Two},
        SpellMana, Target,
    },
};
use std::sync::OnceLock;
fn card(n: &str) -> Card<'static> {
    static DB: OnceLock<Catalog> = OnceLock::new();
    parse_card(
        DB.get_or_init(|| Catalog::installed().unwrap())
            .get(n)
            .unwrap(),
    )
    .unwrap()
}
fn player(lands: &[&str], hand: &[&str]) -> Player<'static> {
    let mut p = Player::default();
    for &land in lands {
        p.put_in_play(card(land));
    }
    p.hand.extend(hand.iter().map(|n| card(n)));
    p.library = vec![card("Island"); 12];
    p
}
fn bolt(g: &mut Game, seat: forge_native::game::Seat) -> Target {
    g.cast_with_priority(seat, CastFrom::Hand(0), Target::Player(seat.opponent()), 0)
        .unwrap();
    Target::Spell(g.top_spell_id().unwrap())
}
#[test]
fn pitched_cards_must_be_other_eligible_cards_and_a_failed_payment_is_atomic() {
    let mut g = Game::new([
        player(&["Mountain"], &["Lightning Bolt"]),
        player(&[], &["Force of Will", "Plains", "Brainstorm"]),
    ]);
    g.phase = Phase::Main1;
    let incoming = bolt(&mut g, One);
    let ids: Vec<_> = g
        .player(Two)
        .hand
        .iter()
        .map(|c| c.game_id.unwrap().get())
        .collect();
    let src = CastFrom::Hand(0);
    for invalid in [vec![], vec![ids[0]], vec![ids[1]], vec![ids[2], ids[2]]] {
        assert!(
            g.cast_paying_alternative(Two, src, incoming, 0, 0, &invalid)
                .is_err()
        );
    }
    assert!(
        g.cast_paying_alternative(Two, src, Target::None, 0, 0, &[ids[2]])
            .is_err()
    );
    assert_eq!(
        (g.player(Two).life, g.player(Two).hand.len(), g.stack_size()),
        (20, 3, 1)
    );
    g.cast_paying_alternative(Two, src, incoming, 0, 0, &[ids[2]])
        .unwrap();
    assert_eq!(
        (
            g.player(Two).life,
            g.player(Two).hand[0].name,
            g.player(Two).exile[0].name
        ),
        (19, "Plains", "Brainstorm")
    );
    g.resolve_stack().unwrap();
    assert_eq!(g.player(One).graveyard[0].name, "Lightning Bolt");
}
#[test]
fn the_printed_counterspell_is_available_even_with_no_other_blue_card() {
    // At lethal damage the search can override the spell's usual minimum mana value.
    let mut defender = player(&["Island"; 5], &["Force of Will"]);
    defender.life = 3;
    let mut g = Game::new([player(&["Mountain"], &["Lightning Bolt"]), defender]);
    g.phase = Phase::Main1;
    let incoming = bolt(&mut g, One);
    assert_eq!(
        choose_priority_play(
            &mut g,
            Two,
            AiPolicy {
                spell_search: Some(Default::default()),
                ..Default::default()
            }
        ),
        Some(PriorityPlay::Cast(CastFrom::Hand(0), incoming))
    );
    g.set_rollout_override(Two, Some(true));
    g.resolve_with_responses().unwrap();
    assert_eq!(g.player(Two).life, 3);
    assert!(g.player(Two).exile.is_empty());
}

#[test]
fn a_pitch_card_cannot_also_pay_a_mana_tax() {
    let text = card("Force of Will")
        .script
        .replace("Card.Blue+Other", "Card.Red+Other");
    for guides in [1, 2] {
        let mut p = player(&[], &[]);
        p.hand
            .extend(std::iter::repeat_n(card("Simian Spirit Guide"), guides));
        p.hand.push(parse_card(&text).unwrap());
        let mut g = Game::new([
            player(
                &["Mountain", "Mountain", "Sphere of Resistance"],
                &["Lightning Bolt"],
            ),
            p,
        ]);
        g.phase = Phase::Main1;
        let incoming = bolt(&mut g, One);
        let id = g.player(Two).hand[0].game_id.unwrap().get();
        let paid = g.cast_paying_alternative(Two, CastFrom::Hand(guides), incoming, 0, 0, &[id]);
        assert_eq!(paid.is_ok(), guides == 2);
        if guides == 1 {
            assert_eq!(g.player(Two).life, 20);
            assert!(g.player(Two).exile.is_empty());
        } else {
            assert_eq!(g.player(Two).exile.len(), 2);
            assert!(g.player(Two).hand.is_empty());
        }
    }
}
#[test]
fn paying_your_last_life_loses_before_resolution_and_frozen_life_cannot_pay() {
    for frozen in [false, true] {
        let mut p = player(
            if frozen { &["Platinum Emperion"] } else { &[] },
            &["Force of Will", "Opt"],
        );
        p.life = 1;
        let mut g = Game::new([player(&["Mountain"], &["Lightning Bolt"]), p]);
        g.phase = Phase::Main1;
        let incoming = bolt(&mut g, One);
        let paid = g.cast_hand_with_mana(Two, 0, incoming, 0, SpellMana::Alternative(0));
        assert_eq!(paid.is_ok(), !frozen);
        assert_eq!(
            g.outcome,
            if frozen {
                Outcome::InProgress
            } else {
                Outcome::Win(One)
            }
        );
        assert_eq!(g.player(Two).exile.len(), usize::from(!frozen));
    }
}
#[test]
fn returning_lands_uses_distinct_current_permanents_and_their_owners() {
    let mut p = player(&["Island", "Volcanic Island", "Forest"], &["Gush"]);
    p.battlefield[0].card.owner = Some(Two);
    p.battlefield[1].tapped = true;
    let mut g = Game::new([p, player(&[], &[])]);
    g.phase = Phase::Main1;
    let ids: Vec<_> = g.player(One).battlefield.iter().map(|b| b.id).collect();
    for invalid in [[ids[0], ids[0]], [ids[0], ids[2]]] {
        assert!(
            g.cast_paying_alternative(One, CastFrom::Hand(0), Target::None, 0, 0, &invalid)
                .is_err()
        );
        assert_eq!(g.player(One).battlefield.len(), 3);
    }
    g.cast_paying_alternative(One, CastFrom::Hand(0), Target::None, 0, 0, &ids[..2])
        .unwrap();
    assert_eq!(g.player(Two).hand[0].name, "Island");
    assert_eq!(g.player(One).hand[0].name, "Volcanic Island");
    g.resolve_top().unwrap();
    assert_eq!(g.player(One).hand.len(), 3);
}
#[test]
fn alternative_costs_follow_the_turn_and_the_current_controllers_lands_and_commander() {
    let p = player(
        &["Volcanic Island", "Grizzly Bears"],
        &[
            "Submerge",
            "Force of Negation",
            "Fierce Guardianship",
            "Opt",
        ],
    );
    let mut g = Game::new([p, player(&[], &[])]);
    g.phase = Phase::Main1;
    let allowed = |g: &Game, i| {
        g.spell_mana_options(One, One, CastFrom::Hand(i))
            .contains(&SpellMana::Alternative(0))
    };
    assert!(!allowed(&g, 0));
    assert!(!allowed(&g, 1));
    assert!(!allowed(&g, 2));
    g.add_card_to_zone(
        Two,
        forge_native::game::card_identity::PlayerZone::Battlefield,
        card("Forest"),
    );
    g.active = Two;
    let mut leader = card("Isamaru, Hound of Konda");
    leader.commander = Some(CommanderId {
        owner: Two,
        index: 0,
    });
    g.add_card_to_zone(
        One,
        forge_native::game::card_identity::PlayerZone::Battlefield,
        leader,
    );
    assert!(allowed(&g, 0));
    assert!(allowed(&g, 1));
    assert!(allowed(&g, 2));
    let target = Target::Creature {
        controller: One,
        id: g.player(One).battlefield[1].id,
    };
    let forest = g.player(Two).battlefield[0].id;
    g.move_from_battlefield(Two, forest, Destination::Hand)
        .unwrap();
    assert!(!allowed(&g, 0));
    assert!(
        g.cast_hand_with_mana(One, 0, target, 0, SpellMana::Alternative(0))
            .is_err()
    );
}
#[test]
fn a_tapped_swamp_enables_snuff_out_but_lethal_life_payment_does_not_save_a_defender() {
    for (life, expected) in [(3, false), (4, false), (5, true)] {
        let mut a = player(&["Air Elemental"], &[]);
        a.battlefield[0].plus_one_counters = 1;
        for b in &mut a.battlefield {
            b.summoning_sick = false;
        }
        let mut d = player(&["Swamp"], &["Snuff Out"]);
        d.life = life;
        d.battlefield[0].tapped = true;
        let mut g = Game::new([a, d]);
        g.phase = Phase::Combat;
        // A 5/5 attacker makes all three positions lethal without a response.
        g.declare_attackers(&[0], |_| true).unwrap();
        let choice = choose_priority_play(&mut g, Two, AiPolicy::default());
        assert_eq!(
            matches!(
                choice,
                Some(PriorityPlay::CastAlternative {
                    source: CastFrom::Hand(0),
                    ..
                })
            ),
            expected,
            "life {life}"
        );
    }
}

#[test]
fn force_of_will_preserves_a_registered_living_end_cascade_spell() {
    use forge_native::deck_plan::{DeckPlan, Setting};
    use forge_native::duel::read_deck_list_with;

    let deck = read_deck_list_with(include_str!("../fixtures/decks/living_end.dck"), |name| {
        Ok(card(name))
    })
    .unwrap();
    let plan = DeckPlan::read(deck.main.iter(), Setting::Auto);
    for spare in [false, true] {
        let mut defender = player(&[], &["Force of Will", "Shardless Agent"]);
        defender.life = 4;
        defender.deck_plan = plan.clone();
        if spare {
            defender.hand.push(card("Air Elemental"));
        }
        let mut g = Game::new([player(&["Mountain"; 5], &["Lava Axe"]), defender]);
        g.phase = Phase::Main1;
        let incoming = bolt(&mut g, One);
        let mut manual = g.clone();
        let id = manual.player(Two).hand[1].game_id.unwrap().get();
        manual
            .cast_paying_alternative(Two, CastFrom::Hand(0), incoming, 0, 0, &[id])
            .unwrap();
        assert_eq!(manual.player(Two).exile[0].name, "Shardless Agent");

        g.resolve_with_responses().unwrap();
        assert!(
            g.player(Two)
                .hand
                .iter()
                .any(|c| c.name == "Shardless Agent")
        );
        if spare {
            assert_eq!(g.player(Two).exile[0].name, "Air Elemental");
            assert_eq!(g.player(Two).life, 3);
        } else {
            assert!(g.player(Two).exile.is_empty());
            assert_eq!(g.outcome, Outcome::Win(One));
        }
    }
}
