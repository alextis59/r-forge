use forge_native::{
    catalog::Catalog,
    duel::parse_card,
    game::{
        Card, Destination, Game, Phase, Player, Seat,
        Seat::{One, Two},
        Target,
        card_identity::PlayerZone,
        cauldron::GraveyardCard,
        depths::PermanentRef,
        loyalty::{Play, Targets},
    },
    mana::Color,
};
use std::sync::OnceLock;

const IRONWORKS: &str = "Krark-Clan Ironworks";
const TRAWLER: &str = "Scrap Trawler";
const RETRIEVER: &str = "Myr Retriever";
const FREE: &str = "Memnite";
const SPELL: &str = "Sol Ring";

fn card(name: &str) -> Card<'static> {
    static CATALOG: OnceLock<Catalog> = OnceLock::new();
    let catalog = CATALOG.get_or_init(|| Catalog::installed().unwrap());
    parse_card(catalog.get(name).unwrap()).unwrap_or_else(|error| panic!("{name}: {error}"))
}

fn player(board: &[&str]) -> Player<'static> {
    let mut p = Player::default();
    for &name in board {
        p.put_in_play(card(name));
    }
    p.library = vec![card("Forest"); 10];
    p
}

fn game(board: &[&str], hand: Vec<Card<'static>>, opposing_board: &[&str]) -> Game<'static> {
    let mut actor = player(board);
    actor.hand = hand;
    let mut game = Game::new([actor, player(opposing_board)]);
    game.phase = Phase::Main1;
    game
}

fn body(game: &Game, seat: Seat, name: &str) -> u64 {
    game.player(seat)
        .battlefield
        .iter()
        .find(|b| b.card.name == name)
        .unwrap()
        .id
}

fn grave(game: &Game, owner: Seat, name: &str) -> GraveyardCard {
    let id = game
        .player(owner)
        .graveyard
        .iter()
        .find(|c| c.name == name)
        .unwrap()
        .graveyard_id
        .unwrap();
    GraveyardCard { owner, id }
}

fn add_grave(game: &mut Game, owner: Seat, name: &str) -> GraveyardCard {
    game.add_card_to_zone(owner, PlayerZone::Graveyard, card(name));
    grave(game, owner, name)
}

fn sacrifice(game: &mut Game, name: &str) -> Result<(), &'static str> {
    game.activate_mana(
        One,
        body(game, One, IRONWORKS),
        Color::Colorless,
        Some(body(game, One, name)),
    )
}

fn resolve(game: &mut Game) {
    loop {
        if let Some(prompt) = game.pending_trigger_order() {
            let entries: Vec<_> = (0..prompt.entries.len()).collect();
            game.order_priority_triggers(prompt.chooser, &entries)
                .unwrap();
        } else if game.stack_size() == 0 {
            return;
        } else {
            game.resolve_top().unwrap();
        }
    }
}

fn cast_by_name(game: &mut Game, name: &str) {
    let index = game
        .player(One)
        .hand
        .iter()
        .position(|c| c.name == name)
        .unwrap();
    game.cast_main(index, Target::None).unwrap();
    resolve(game);
}

fn pay_spell_with_loop(game: &mut Game) {
    let source = body(game, One, IRONWORKS);
    let fodder = [FREE, RETRIEVER, TRAWLER].map(|name| body(game, One, name));
    let index = game
        .player(One)
        .hand
        .iter()
        .position(|c| c.name == SPELL)
        .unwrap();
    let mut payment = game.begin_spell_payment(One, index).unwrap();
    let mut units = Vec::new();
    for id in fodder {
        units.extend(
            payment
                .activate(One, source, Color::Colorless, Some(id))
                .unwrap(),
        );
        assert_eq!(payment.game().stack_size(), 0);
        assert!(payment.game().pending_trigger_order().is_none());
    }
    assert_eq!(units.len(), 6);
    assert!(units.iter().all(|&unit| {
        payment.color(unit) == Some(Color::Colorless) && !payment.from_undoable_ability(unit)
    }));
    payment.pay(&units[..1]).unwrap();
    payment.cast(Target::None, 0).unwrap();
}

fn rebuild_loop(game: &mut Game) {
    for name in [TRAWLER, RETRIEVER, FREE] {
        cast_by_name(game, name);
    }
}

fn trace(game: &Game, label: &str) {
    let p = game.player(One);
    let present = |name| p.battlefield.iter().any(|b| b.card.name == name);
    let hand = |name| p.hand.iter().filter(|c| c.name == name).count();
    println!(
        "TRACE ironworks|{label}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}",
        p.mana_pool.len(),
        game.stack_size(),
        present(IRONWORKS),
        present(TRAWLER),
        present(RETRIEVER),
        present(FREE),
        hand(TRAWLER),
        hand(RETRIEVER),
        hand(FREE),
        p.graveyard.len()
    );
}

#[test]
fn ironworks_trace() {
    // The battlefield's storage order differs from mana activation order.
    let mut g = game(
        &[IRONWORKS, RETRIEVER, FREE, TRAWLER],
        vec![card(SPELL)],
        &[],
    );
    pay_spell_with_loop(&mut g);
    assert_eq!(g.stack_size(), 4);
    trace(&g, "spell-paid");
    resolve(&mut g);
    assert_eq!(g.player(One).mana_pool.len(), 5);
    assert!(g.player(One).graveyard.is_empty());
    assert_eq!(g.player(One).hand.len(), 3);
    trace(&g, "recovered");
    rebuild_loop(&mut g);
    assert_eq!(g.player(One).battlefield.len(), 5);
    assert!(g.player(One).mana_pool.is_empty());
    trace(&g, "rebuilt");

    let mut single = game(&[IRONWORKS, TRAWLER, "Mind Stone"], vec![], &[]);
    let own = add_grave(&mut single, One, "Sol Ring");
    let equal = add_grave(&mut single, One, RETRIEVER);
    let opponent = add_grave(&mut single, Two, FREE);
    sacrifice(&mut single, "Mind Stone").unwrap();
    assert_eq!(single.stack_size(), 1);
    assert!(
        single
            .choose_triggered_recovery_target(Some(equal))
            .is_err()
    );
    assert!(
        single
            .choose_triggered_recovery_target(Some(opponent))
            .is_err()
    );
    single.choose_triggered_recovery_target(Some(own)).unwrap();
    resolve(&mut single);
    assert_eq!(single.player(One).hand[0].name, "Sol Ring");
    trace(&single, "strictly-lower");
}

#[test]
fn automatic_payment_preserves_earlier_trawler_triggers() {
    let lattice = "Mycosynth Lattice";
    let karn = "Karn, the Great Creator";
    let mut g = game(
        &[FREE, RETRIEVER, TRAWLER, IRONWORKS, karn],
        vec![card(lattice)],
        &[],
    );
    // The activated Ironworks is a 4/4. The planner can pay by sacrificing the
    // three cheaper objects, so the Trawler must see the earlier sacrifices.
    g.activate_loyalty(
        One,
        Play {
            source: body(&g, One, karn),
            ability: 0,
            x: 0,
            targets: Targets::Permanent(PermanentRef {
                controller: One,
                id: body(&g, One, IRONWORKS),
            }),
        },
    )
    .unwrap();
    resolve(&mut g);
    g.cast_main(0, Target::None).unwrap();
    assert_eq!(g.stack_size(), 4);
    assert_eq!(
        g.left_battlefield_this_turn()
            .next_back()
            .map(|(_, b)| b.card.name),
        Some(TRAWLER)
    );
    resolve(&mut g);
    assert!(g.player(One).graveyard.is_empty());
    assert_eq!(g.player(One).hand.len(), 3);
    for name in [FREE, RETRIEVER, TRAWLER] {
        assert!(g.player(One).hand.iter().any(|c| c.name == name));
    }
    assert!(
        g.player(One)
            .battlefield
            .iter()
            .any(|b| b.card.name == IRONWORKS)
    );
}

#[test]
fn ironworks_can_sacrifice_itself_but_requires_an_artifact() {
    let mut g = game(&[IRONWORKS, "Grizzly Bears"], vec![], &[]);
    assert!(sacrifice(&mut g, "Grizzly Bears").is_err());
    assert!(g.player(One).mana_pool.is_empty());
    sacrifice(&mut g, IRONWORKS).unwrap();
    assert_eq!(g.player(One).mana_pool, [32, 32]);
    assert_eq!(g.player(One).graveyard[0].name, IRONWORKS);
}

#[test]
fn departing_trawler_sees_artifacts_dying_at_the_same_time() {
    let mut g = game(
        &[IRONWORKS, TRAWLER, RETRIEVER],
        vec![card("Wrath of God")],
        &[],
    );
    add_grave(&mut g, One, FREE);
    g.cast_without_paying(One, 0, Target::None).unwrap();
    g.resolve_top().unwrap();
    assert_eq!(g.stack_size(), 3);
    resolve(&mut g);
    assert_eq!(g.player(One).hand.len(), 3);
}

#[test]
fn exiled_departures_and_opposing_artifacts_do_not_trigger_trawler() {
    let mut g = game(&[IRONWORKS, TRAWLER], vec![], &[RETRIEVER]);
    add_grave(&mut g, One, FREE);
    g.move_from_battlefield(Two, body(&g, Two, RETRIEVER), Destination::Graveyard)
        .unwrap();
    assert_eq!(g.stack_size(), 0);
    g.add_card_to_zone(Two, PlayerZone::Battlefield, card("Rest in Peace"));
    sacrifice(&mut g, IRONWORKS).unwrap();
    assert_eq!(g.stack_size(), 0);
    assert!(g.player(One).exile.iter().any(|c| c.name == IRONWORKS));
}

#[test]
#[ignore = "local warmed benchmark"]
fn ironworks_benchmark() {
    for batch in 0..9 {
        let mut g = game(
            &[IRONWORKS, TRAWLER, RETRIEVER, FREE],
            vec![card(SPELL); 100],
            &[],
        );
        let start = std::time::Instant::now();
        for _ in 0..100 {
            pay_spell_with_loop(&mut g);
            resolve(&mut g);
            rebuild_loop(&mut g);
        }
        let elapsed = start.elapsed().as_nanos();
        let p = g.player(One);
        assert_eq!(p.battlefield.len(), 104);
        assert!(p.hand.is_empty() && p.graveyard.is_empty() && p.mana_pool.is_empty());
        assert_eq!(g.stack_size(), 0);
        if batch >= 2 {
            println!("BENCH {elapsed}");
        }
    }
}
