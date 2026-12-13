use forge_native::{
    catalog::Catalog,
    duel::parse_card,
    game::{
        Card, CastFrom, Destination, Game, Phase, Player, Seat,
        Seat::{One, Two},
        Target,
        card_identity::{CardId, PlayerZone},
        depths::PermanentRef,
    },
};
use std::{collections::BTreeMap, sync::OnceLock};

const MOUSER: &str = "Big Mother Mouser";

fn card(name: &str) -> Card<'static> {
    static DB: OnceLock<Catalog> = OnceLock::new();
    parse_card(
        DB.get_or_init(|| Catalog::installed().unwrap())
            .get(name)
            .unwrap(),
    )
    .unwrap_or_else(|error| panic!("{name}: {error}"))
}

fn player(names: &[&str]) -> Player<'static> {
    let mut player = Player::default();
    for name in names {
        player.put_in_play(card(name));
    }
    player
}

fn game(p: Player<'static>, q: Player<'static>) -> Game<'static> {
    let mut g = Game::new([p, q]);
    g.phase = Phase::Main1;
    g
}

fn live(g: &Game, id: CardId) -> Option<(PermanentRef, usize)> {
    [One, Two].into_iter().find_map(|controller| {
        g.player(controller)
            .battlefield
            .iter()
            .enumerate()
            .find(|(_, body)| body.card.game_id == Some(id))
            .map(|(index, body)| {
                (
                    PermanentRef {
                        controller,
                        id: body.id,
                    },
                    index,
                )
            })
    })
}

fn cast(g: &mut Game<'static>, controller: Seat, name: &str, target: Target, x: u16) -> CardId {
    let index = g.player(controller).hand.len();
    let id = g.add_card_to_zone(controller, PlayerZone::Hand, card(name));
    g.cast_with_priority(controller, CastFrom::Hand(index), target, x)
        .unwrap();
    id
}

fn attack(g: &mut Game, id: CardId) {
    let (attacker, index) = live(g, id).unwrap();
    assert_eq!(attacker.controller, One);
    g.phase = Phase::Combat;
    assert_eq!(
        g.declare_attackers(&[index], |_| false).unwrap(),
        [attacker.id]
    );
}

fn destroy(g: &mut Game<'static>, target: PermanentRef) {
    for _ in 0..3 {
        g.add_card_to_zone(Two, PlayerZone::Battlefield, card("Swamp"));
    }
    cast(g, Two, "Murder", target.target(), 0);
    g.resolve_top().unwrap();
}

fn on_board(g: &Game, seat: Seat, name: &str) -> PermanentRef {
    let body = g
        .player(seat)
        .battlefield
        .iter()
        .find(|b| b.card.name == name)
        .unwrap();
    PermanentRef {
        controller: seat,
        id: body.id,
    }
}

fn trace(g: &Game, scenario: &str, step: &str, id: CardId) {
    let (zone, counters) = if let Some((target, index)) = live(g, id) {
        let body = &g.player(target.controller).battlefield[index];
        let plus = body.plus_one_counters;
        let minus = body.minus_one_counters;
        let total = plus + minus + body.stun_counters + body.age_counters;
        ("Battlefield", format!("{plus}/{minus}/{total}"))
    } else {
        let zone = [One, Two]
            .into_iter()
            .find_map(|seat| {
                let p = g.player(seat);
                [
                    ("Graveyard", &p.graveyard),
                    ("Exile", &p.exile),
                    ("Hand", &p.hand),
                ]
                .into_iter()
                .find_map(|(zone, cards)| {
                    cards.iter().any(|c| c.game_id == Some(id)).then_some(zone)
                })
            })
            .unwrap();
        (zone, "-".into())
    };
    let tokens = |seat| {
        let mut counts = BTreeMap::new();
        for token in g
            .player(seat)
            .battlefield
            .iter()
            .filter(|body| body.card.is_token)
        {
            *counts.entry(token.card.name).or_insert(0) += 1;
        }
        counts
            .into_iter()
            .map(|(name, count)| format!("{name}={count}"))
            .collect::<Vec<_>>()
            .join(",")
    };
    println!(
        "TRACE counter-lifecycle|{scenario}|{step}|{}|{zone}|{counters}|{}|{}",
        g.stack_size(),
        tokens(One),
        tokens(Two)
    );
}

#[test]
fn mouser_doubles_current_counters_and_remembers_the_dying_visit() {
    for (scenario, expected) in [
        ("normal", 4),
        ("doubled", 24),
        ("countered", 2),
        ("died", 2),
        ("blinked", 2),
        ("stolen", 8),
        ("exiled", 0),
    ] {
        let mut p = player(&["Plains", "Plains", "Plains", "Plains", "Fervor"]);
        if matches!(scenario, "doubled" | "stolen") {
            p.put_in_play(card("Doubling Season"));
        }
        let mut q = Player::default();
        if scenario == "exiled" {
            q.put_in_play(card("Rest in Peace"));
        }
        let mut g = game(p, q);
        let id = cast(&mut g, One, MOUSER, Target::None, 0);
        g.resolve_top().unwrap();
        let (mouser, _) = live(&g, id).unwrap();
        trace(&g, scenario, "entered", id);
        attack(&mut g, id);
        trace(&g, scenario, "attacking", id);
        assert_eq!(g.stack_size(), 1);
        match scenario {
            "countered" => {
                g.add_card_to_zone(Two, PlayerZone::Battlefield, card("Island"));
                let trigger = g.abilities_on_stack().next().unwrap();
                cast(&mut g, Two, "Stifle", Target::Ability(trigger.id), 0);
            }
            "died" => destroy(&mut g, mouser),
            "blinked" => {
                g.move_from_battlefield(One, mouser.id, Destination::Hand)
                    .unwrap();
                g.put_from_hand_onto_battlefield(One, 0).unwrap();
            }
            "stolen" => {
                for land in ["Island"; 4].into_iter().chain(["Vedalken Orrery"]) {
                    g.add_card_to_zone(Two, PlayerZone::Battlefield, card(land));
                }
                cast(&mut g, Two, "Steal Artifact", mouser.target(), 0);
            }
            _ => {}
        }
        g.resolve_stack().unwrap();
        trace(&g, scenario, "after-attack", id);
        if let Some((survivor, _)) = live(&g, id) {
            destroy(&mut g, survivor);
            trace(&g, scenario, "departed", id);
            g.resolve_stack().unwrap();
            trace(&g, scenario, "after-death", id);
        }
        let former_controller = if scenario == "stolen" { Two } else { One };
        let robots = g
            .player(former_controller)
            .battlefield
            .iter()
            .filter(|body| {
                body.card.is_token
                    && body.card.has_type("Robot")
                    && body.card.has_type("Artifact")
                    && body.power_toughness() == Some((1, 1))
            })
            .count();
        assert_eq!(robots, expected, "{scenario}");
    }
}

#[test]
fn death_tokens_can_count_one_kind_or_every_kind_of_counter() {
    let mut g = game(player(&["Plains"; 4]), Player::default());
    let walker = cast(&mut g, One, "Hangarback Walker", Target::None, 2);
    g.resolve_top().unwrap();
    trace(&g, "hangarback", "entered", walker);
    let target = live(&g, walker).unwrap().0;
    destroy(&mut g, target);
    g.resolve_stack().unwrap();
    trace(&g, "hangarback", "after-death", walker);

    let mut p = player(&["Jötun Owl Keeper"]);
    p.battlefield[0].age_counters = 2;
    let mut g = game(p, Player::default());
    let owl = g.player(One).battlefield[0].card.game_id.unwrap();
    let target = live(&g, owl).unwrap().0;
    destroy(&mut g, target);
    g.resolve_stack().unwrap();
    trace(&g, "owl", "after-death", owl);

    let mut p = player(&["Felisa, Fang of Silverquill", "Grizzly Bears"]);
    p.battlefield[1].plus_one_counters = 2;
    p.battlefield[1].stun_counters = 1;
    let mut g = game(p, Player::default());
    let bear = g.player(One).battlefield[1].card.game_id.unwrap();
    trace(&g, "felisa", "before-death", bear);
    let target = live(&g, bear).unwrap().0;
    destroy(&mut g, target);
    g.resolve_stack().unwrap();
    trace(&g, "felisa", "after-death", bear);
    let inklings = g
        .player(One)
        .battlefield
        .iter()
        .filter(|body| body.card.is_token && body.card.has_type("Inkling") && body.tapped)
        .count();
    assert_eq!(inklings, 3);
}

#[test]
fn seismic_tutelage_doubles_the_attacker_after_the_aura_leaves() {
    let p = player(&["Grizzly Bears"]);
    let q = player(&["Forest", "Forest", "Forest", "Forest", "Vedalken Orrery"]);
    let mut g = game(p, q);
    let bear = g.player(One).battlefield[0].card.game_id.unwrap();
    let target = on_board(&g, One, "Grizzly Bears").target();
    let aura = cast(&mut g, Two, "Seismic Tutelage", target, 0);
    g.resolve_top().unwrap();
    trace(&g, "seismic", "announced-entry", bear);
    g.resolve_top().unwrap();
    trace(&g, "seismic", "after-entry", bear);
    attack(&mut g, bear);
    trace(&g, "seismic", "announced-attack", bear);
    assert_eq!(g.abilities_on_stack().next().unwrap().controller, Two);
    g.move_from_battlefield(Two, live(&g, aura).unwrap().0.id, Destination::Hand)
        .unwrap();
    g.resolve_top().unwrap();
    trace(&g, "seismic", "after-aura-left", bear);
    assert_eq!(g.player(One).battlefield[0].plus_one_counters, 2);
}
