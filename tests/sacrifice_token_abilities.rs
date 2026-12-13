use forge_native::{
    catalog::Catalog,
    duel::{AiPolicy, PriorityPlay, choose_priority_play, parse_card},
    game::{Card, Game, Phase, Player, Seat::One, depths::PermanentRef, tap_creatures::Activation},
};
use std::sync::OnceLock;

fn card(name: &str) -> Card<'static> {
    static CATALOG: OnceLock<Catalog> = OnceLock::new();
    parse_card(
        CATALOG
            .get_or_init(|| Catalog::installed().unwrap())
            .get(name)
            .unwrap_or_else(|| panic!("missing card {name}")),
    )
    .unwrap_or_else(|error| panic!("{name}: {error}"))
}

fn board(names: impl IntoIterator<Item = &'static str>) -> Player<'static> {
    let mut player = Player::default();
    for name in names {
        player.put_in_play(card(name));
        let last = player.battlefield.last_mut().unwrap();
        last.tapped = false;
        last.summoning_sick = false;
    }
    player
}

fn position(player: Player<'static>) -> Game<'static> {
    let mut game = Game::new([player, Player::default()]);
    game.phase = Phase::Main1;
    game
}

fn trace(game: &Game, name: &str, step: &str, id: u64, subtype: &str) {
    let p = game.player(One);
    let battlefield = p.battlefield.iter().any(|b| b.id == id);
    let graveyard = p.graveyard.iter().any(|c| c.name == name);
    let tapped_lands = p
        .battlefield
        .iter()
        .filter(|b| b.tapped && b.card.is_land() && b.id != id)
        .count();
    let tokens = p
        .battlefield
        .iter()
        .filter(|b| b.card.is_token && b.card.has_type(subtype))
        .count();
    println!(
        "TRACE sacrifice-token|{name}|{step}|{battlefield}|{graveyard}|{tapped_lands}|{}|{tokens}",
        game.stack_size()
    );
}

#[test]
fn token_sources_are_sacrificed_during_payment() {
    for row in include_str!("../fixtures/sacrifice-token-abilities.tsv").lines() {
        let [name, land, count, x, subtype, tokens] =
            row.split('\t').collect::<Vec<_>>().try_into().unwrap();
        let count = count.parse().unwrap();
        let x = x.parse().unwrap();
        let tokens: usize = tokens.parse().unwrap();
        let p = board(std::iter::repeat_n(land, count).chain([name]));
        let id = p.battlefield.last().unwrap().id;
        let mut game = position(p);
        trace(&game, name, "before", id, subtype);
        game.activate_tokens_with_x(One, id, x)
            .unwrap_or_else(|error| panic!("{name}: {error}"));
        trace(&game, name, "paid", id, subtype);
        assert_eq!(game.player(One).graveyard.last().unwrap().name, name);
        assert_eq!(game.player(One).battlefield.len(), count, "{name}");
        assert_eq!(game.stack_size(), 1, "{name}");
        game.resolve_stack().unwrap();
        trace(&game, name, "resolved", id, subtype);
        assert_eq!(game.player(One).battlefield.len(), count + tokens);
        assert!(
            game.player(One).battlefield[count..]
                .iter()
                .all(|b| b.card.is_token && b.card.has_type(subtype))
        );
    }
}

#[test]
fn token_payment_respects_timing_and_cannot_reuse_the_tap_cost() {
    let p = board(["Island", "Island", "Cradle of the Accursed"]);
    let cradle = p.battlefield[2].id;
    let mut game = position(p);
    assert!(game.activate_tokens(One, cradle).is_err());
    assert!(game.player(One).battlefield.iter().all(|b| !b.tapped));
    assert!(game.player(One).graveyard.is_empty());

    let p = board(["Island", "Island", "Island", "Cradle of the Accursed"]);
    let cradle = p.battlefield[3].id;
    let mut game = position(p);
    game.phase = Phase::End;
    assert!(game.activate_tokens(One, cradle).is_err());
    game.phase = Phase::Main1;
    game.activate_tokens(One, cradle).unwrap();
}

#[test]
fn treasure_vault_uses_the_chosen_value_for_both_mana_symbols() {
    let p = board(["Island", "Island", "Island", "Treasure Vault"]);
    let vault = p.battlefield[3].id;
    let mut game = position(p);
    assert!(game.activate_tokens_with_x(One, vault, 2).is_err());
    assert!(game.player(One).battlefield.iter().all(|b| !b.tapped));
    assert!(game.player(One).graveyard.is_empty());
    assert_eq!(game.stack_size(), 0);

    let mut zero = game.clone();
    zero.activate_tokens_with_x(One, vault, 0).unwrap();
    zero.resolve_stack().unwrap();
    assert_eq!(zero.player(One).graveyard[0].name, "Treasure Vault");
    assert_eq!(zero.player(One).battlefield.len(), 3);
    assert!(zero.player(One).battlefield.iter().all(|b| !b.tapped));

    // The automatic action can pay two mana for X = 1, leaving the third land untapped.
    game.activate_tokens(One, vault).unwrap();
    game.resolve_stack().unwrap();
    assert_eq!(game.player(One).battlefield.len(), 4);
    assert_eq!(
        game.player(One)
            .battlefield
            .iter()
            .filter(|b| b.tapped)
            .count(),
        2
    );
    assert!(game.player(One).battlefield[3].card.has_type("Treasure"));
}

#[test]
fn a_pilot_can_crew_and_saddle_by_itself() {
    for host in ["Irontread Crusher", "Bridled Bighorn"] {
        let p = board(["Plains", "Plains", "Country Roads", host]);
        let land = p.battlefield[2].id;
        let vehicle = p.battlefield[3].id;
        let mut game = position(p);
        game.activate_tokens(One, land).unwrap();
        game.resolve_stack().unwrap();
        let pilot = game.player(One).battlefield.last().unwrap();
        assert_eq!(pilot.power_toughness(), Some((1, 1)));
        let action = Activation {
            source: PermanentRef {
                controller: One,
                id: vehicle,
            },
            creatures: vec![pilot.id],
        };
        assert!(pilot.summoning_sick);
        game.activate_tapping_creatures(&action).unwrap();
        game.resolve_stack().unwrap();
        let p = game.player(One);
        let tapped = p.battlefield.last().unwrap().tapped;
        assert!(tapped);
        let active = if host == "Irontread Crusher" {
            p.battlefield[2].power_toughness() == Some((6, 6))
        } else {
            p.battlefield[2].saddled
        };
        assert!(active, "{host}");
        println!("TRACE sacrifice-token|pilot|{host}|{active}|{tapped}");
    }
}

#[test]
fn ai_can_discover_a_cost_paid_with_toughness() {
    let p = board(["Irontread Crusher", "Giant Ox"]);
    let vehicle = p.battlefield[0].id;
    let ox = p.battlefield[1].id;
    let mut game = position(p);
    assert_eq!(
        game.player(One).battlefield[1].power_toughness(),
        Some((0, 6))
    );
    assert!(matches!(
        choose_priority_play(&mut game, One, AiPolicy::default()),
        Some(PriorityPlay::TapCreatures(a))
            if a.source.id == vehicle && a.creatures == [ox]
    ));
}

#[test]
fn station_uses_sulus_modified_power_to_add_counters() {
    let p = board(["Wurmwall Sweeper", "Sulu, Heroic Helmsman"]);
    let ship = p.battlefield[0].id;
    let sulu = p.battlefield[1].id;
    let mut game = position(p);
    let action = Activation {
        source: PermanentRef {
            controller: One,
            id: ship,
        },
        creatures: vec![sulu],
    };
    game.activate_tapping_creatures(&action).unwrap();
    game.resolve_stack().unwrap();
    let p = game.player(One);
    let counters = p.battlefield[0].charge_counters;
    let tapped = p.battlefield[1].tapped;
    assert_eq!(counters, 6);
    assert!(tapped);
    println!("TRACE sacrifice-token|station|{counters}|{tapped}");
}
