use forge_native::{
    ai_timeout::Sessions,
    catalog::Catalog,
    duel::{AiPolicy, parse_card, play_ai_phase},
    game::{
        Card, CastFrom, Game, Outcome, Phase, Player,
        Seat::{One, Two},
        Target,
        board_ability::{Play, Targets},
        card_identity::PlayerZone,
        depths::PermanentRef,
    },
    mana::Color,
};
use std::sync::OnceLock;

const ARCHITECT: &str = "Grand Architect";
const PILI: &str = "Pili-Pala";
const BLUE: u8 = 1 << Color::Blue as u8;

fn card(name: &str) -> Card<'static> {
    static CATALOG: OnceLock<Catalog> = OnceLock::new();
    let catalog = CATALOG.get_or_init(|| Catalog::installed().unwrap());
    parse_card(catalog.get(name).unwrap()).unwrap_or_else(|error| panic!("{name}: {error}"))
}

fn player(board: &[&str], hand: &[&str]) -> Player<'static> {
    let mut p = Player::default();
    p.library = vec![card("Island"); 10];
    p.hand = hand.iter().map(|name| card(name)).collect();
    for &name in board {
        p.put_in_play(card(name));
    }
    p
}

fn game(hand: &[&str]) -> Game<'static> {
    let mut g = Game::new([
        player(&[ARCHITECT, PILI, "Island"], hand),
        player(&["Grizzly Bears"], &[]),
    ]);
    g.phase = Phase::Main1;
    g
}

fn id(game: &Game, name: &str) -> u64 {
    game.player(One)
        .battlefield
        .iter()
        .find(|b| b.card.name == name)
        .unwrap()
        .id
}

fn paint_pili_blue(game: &mut Game) {
    game.activate_board_ability(Play {
        source: PermanentRef {
            controller: One,
            id: id(game, ARCHITECT),
        },
        ability: 0,
        targets: Targets::One(PermanentRef {
            controller: One,
            id: id(game, PILI),
        }),
    })
    .unwrap();
    game.resolve_top().unwrap();
}

fn tap_for_architect(game: &mut Game, name: &str) -> Result<(), &'static str> {
    game.activate_mana_tapping_creature(One, id(game, ARCHITECT), Color::Colorless, id(game, name))
}

fn trace(game: &Game, label: &str) {
    let p = game.player(One);
    let arch = p
        .battlefield
        .iter()
        .find(|b| b.card.name == ARCHITECT)
        .unwrap();
    let pili = p.battlefield.iter().find(|b| b.card.name == PILI).unwrap();
    let (power, toughness) = pili.power_toughness().unwrap();
    println!(
        "TRACE architect-pili|{label}|{}|{}|{}|{}|{power}|{toughness}|{}|{}|{}",
        arch.tapped,
        pili.tapped,
        pili.card.colors == BLUE,
        game.stack_size(),
        p.mana_pool.len(),
        p.mana_pool
            .iter()
            .filter(|&&m| m & 63 == 1 << Color::Red as u8)
            .count(),
        p.restricted_mana_pool.len(),
    );
}

#[test]
fn architect_pili_trace() {
    let mut g = game(&[]);
    assert!(tap_for_architect(&mut g, PILI).is_err());
    trace(&g, "colorless");
    paint_pili_blue(&mut g);
    assert_eq!(g.player(One).battlefield[1].power_toughness(), Some((2, 2)));
    trace(&g, "blue");
    tap_for_architect(&mut g, PILI).unwrap();
    assert_eq!(g.player(One).restricted_mana_pool.len(), 2);
    trace(&g, "tap");
    g.activate_mana_filter(One, id(&g, PILI), 0, &[Color::Red])
        .unwrap();
    assert_eq!(g.player(One).mana_pool, [8]);
    assert!(g.player(One).restricted_mana_pool.is_empty());
    trace(&g, "untap");
    tap_for_architect(&mut g, ARCHITECT).unwrap();
    assert!(g.player(One).battlefield[0].tapped);
    trace(&g, "self");

    g.phase = Phase::End;
    g.advance().unwrap();
    assert_eq!(g.active, Two);
    assert_eq!(g.player(One).battlefield[1].card.colors, 0);
    trace(&g, "next-turn");

    let mut actor = player(&[ARCHITECT, PILI], &[]);
    actor.battlefield[0].summoning_sick = true;
    actor.battlefield[1].summoning_sick = true;
    actor.battlefield[1].tapped = true;
    let mut sick = Game::new([actor, Player::default()]);
    sick.phase = Phase::Main1;
    tap_for_architect(&mut sick, ARCHITECT).unwrap();
    assert!(
        sick.activate_mana_filter(One, id(&sick, PILI), 0, &[Color::Red])
            .is_err()
    );
    trace(&sick, "summoning-sick");

    let mut actor = player(&[ARCHITECT, PILI], &[]);
    actor.battlefield[1].tapped = true;
    actor.battlefield[1].stun_counters = 1;
    let mut stunned = Game::new([actor, Player::default()]);
    stunned.phase = Phase::Main1;
    tap_for_architect(&mut stunned, ARCHITECT).unwrap();
    stunned
        .activate_mana_filter(One, id(&stunned, PILI), 0, &[Color::Red])
        .unwrap();
    assert!(stunned.player(One).battlefield[1].tapped);
    assert_eq!(stunned.player(One).battlefield[1].stun_counters, 0);
    trace(&stunned, "stun");
}

#[test]
fn announced_spells_can_use_repeated_mana_cycles() {
    for start_tapped in [false, true] {
        let mut g = game(&["Walking Ballista"]);
        paint_pili_blue(&mut g);
        if start_tapped {
            tap_for_architect(&mut g, PILI).unwrap();
        }
        let x = 68;
        g.cast_from_x(CastFrom::Hand(0), Target::None, x).unwrap();
        assert_eq!(g.stack_size(), 1);
        assert!(g.player(One).restricted_mana_pool.is_empty());
        assert!(!g.player(One).battlefield[1].tapped);
        g.resolve_top().unwrap();
        assert_eq!(
            g.player(One).battlefield.last().unwrap().plus_one_counters,
            x
        );
    }
    let mut g = game(&["Lightning Bolt"]);
    paint_pili_blue(&mut g);
    g.cast_main(0, Target::Player(Two)).unwrap();
    g.resolve_top().unwrap();
    assert_eq!(g.player(Two).life, 17);
}

#[test]
fn architect_mana_pays_artifact_spells_and_battlefield_abilities_only() {
    let mut g = game(&["Mind Stone", "Divination", "Opt"]);
    tap_for_architect(&mut g, ARCHITECT).unwrap();
    // Pay the blue shard with Island and try to fill the generic shard with restricted mana.
    assert!(g.cast_main(1, Target::None).is_err());
    assert_eq!(g.player(One).restricted_mana_pool.len(), 2);
    g.cast_main(0, Target::None).unwrap();
    g.resolve_top().unwrap();
    assert!(g.player(One).restricted_mana_pool.is_empty());

    let mut g = Game::new([
        player(&[ARCHITECT, "Mind Stone"], &["Opt"]),
        Player::default(),
    ]);
    g.phase = Phase::Main1;
    tap_for_architect(&mut g, ARCHITECT).unwrap();
    assert!(g.cast_main(0, Target::None).is_err());
    g.activate_draw(One, id(&g, "Mind Stone")).unwrap();
    g.resolve_top().unwrap();
    assert_eq!(g.player(One).hand.len(), 2);
}

#[test]
fn manual_payment_tracks_the_restricted_fee_and_refunds_the_untap() {
    let mut g = game(&["Lightning Bolt"]);
    paint_pili_blue(&mut g);
    let arch = id(&g, ARCHITECT);
    let pili = id(&g, PILI);
    let mut p = g.begin_spell_payment(One, 0).unwrap();
    let restricted = p
        .activate_tapping_creature(One, arch, Color::Colorless, pili)
        .unwrap();
    assert_eq!(restricted.len(), 2);
    p.pay(&restricted[..1]).unwrap();
    assert!(!p.can_cast(Target::Player(Two), 0));
    p.cancel();
    assert!(g.player(One).battlefield[1].tapped);

    let mut p = g.begin_spell_payment(One, 0).unwrap();
    let red = p.activate(One, pili, Color::Red, None).unwrap();
    assert_eq!(red.len(), 1);
    assert!(p.from_undoable_ability(red[0]));
    p.pay(&red).unwrap();
    assert!(p.can_cast(Target::Player(Two), 0));
    p.cancel();
    assert!(g.player(One).battlefield[1].tapped);
    assert_eq!(g.player(One).restricted_mana_pool.len(), 2);
    assert!(g.player(One).mana_pool.is_empty());
}

#[test]
fn missing_a_legal_helper_or_having_a_locked_source_prevents_the_loop() {
    let mut g = game(&["Lightning Bolt"]);
    assert!(
        g.activate_mana_tapping_creature(
            One,
            id(&g, ARCHITECT),
            Color::Colorless,
            g.player(Two).battlefield[0].id + 100
        )
        .is_err()
    );
    paint_pili_blue(&mut g);
    g.add_card_to_zone(Two, PlayerZone::Battlefield, card("Null Rod"));
    tap_for_architect(&mut g, PILI).unwrap();
    assert!(
        g.activate_mana_filter(One, id(&g, PILI), 0, &[Color::Red])
            .is_err()
    );
    assert!(g.cast_main(0, Target::Player(Two)).is_err());
}

#[test]
fn ai_colors_pili_pala_and_uses_the_mana_to_win() {
    let mut g = game(&["Walking Ballista"]);
    play_ai_phase(&mut g, &Sessions::default(), &[AiPolicy::default(); 2], 42).unwrap();
    assert_eq!(g.outcome, Outcome::Win(One));
}

#[test]
#[ignore = "local warmed benchmark"]
fn architect_pili_benchmark() {
    for batch in 0..9 {
        let mut g = game(&["Lightning Bolt"; 100]);
        g.set_life_total(Two, 1000);
        paint_pili_blue(&mut g);
        let start = std::time::Instant::now();
        for _ in 0..100 {
            tap_for_architect(&mut g, PILI).unwrap();
            g.activate_mana_filter(One, id(&g, PILI), 0, &[Color::Red])
                .unwrap();
            g.cast_main(0, Target::Player(Two)).unwrap();
            g.resolve_top().unwrap();
        }
        let elapsed = start.elapsed().as_nanos();
        let p = g.player(One);
        assert_eq!(g.player(Two).life, 700);
        assert_eq!(p.graveyard.len(), 100);
        assert!(p.hand.is_empty() && p.mana_pool.is_empty() && p.restricted_mana_pool.is_empty());
        assert_eq!(g.stack_size(), 0);
        assert!(!p.battlefield[0].tapped && !p.battlefield[1].tapped);
        if batch >= 2 {
            println!("BENCH {elapsed}");
        }
    }
}
