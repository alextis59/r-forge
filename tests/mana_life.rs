use forge_native::{
    catalog::Catalog,
    duel::parse_card,
    game::{
        Card, CastFrom, Destination, Game, Permanent, Phase, Player, Seat, Target,
        card_identity::PlayerZone, modal::ModeChoice,
    },
    mana::Color,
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
    .unwrap_or_else(|error| panic!("{name}: {error}"))
}

fn fixture(host: &str, own: &[&str], other: &[&str]) -> Game<'static> {
    let mut actor = Player::default();
    let mut opponent = Player::default();
    actor.put_in_play(card(host));
    for (player, cards) in [(&mut actor, own), (&mut opponent, other)] {
        for &name in cards {
            let support = if name == "Nissa, Voice of Zendikar" {
                let mut nissa = Card::plain("Nissa, Voice of Zendikar");
                // This fixture only supplies the printed type and starting loyalty.
                nissa.types = "Legendary Planeswalker Nissa";
                nissa.permanent = Permanent::Planeswalker {
                    starting_loyalty: 3,
                };
                nissa
            } else {
                card(name)
            };
            player.put_in_play(support);
            if name == "Chalice of the Void" {
                player.battlefield.last_mut().unwrap().charge_counters = 1;
            }
        }
        player.library = vec![card("Island"); 4];
    }
    let mut game = Game::new([actor, opponent]);
    game.phase = Phase::Main1;
    game
}

fn checkpoint(game: &Game, case: &str, stage: &str, host: &str) {
    use Seat::{One, Two};
    let actor = game.player(One);
    let source = actor
        .battlefield
        .iter()
        .find(|body| body.card.name == host)
        .unwrap();
    let counters = actor
        .battlefield
        .iter()
        .find(|body| body.card.name == "Ajani's Pridemate")
        .map_or(0, |body| body.plus_one_counters);
    let pool = [
        Color::White,
        Color::Blue,
        Color::Black,
        Color::Red,
        Color::Green,
        Color::Colorless,
    ]
    .map(|color| {
        actor
            .mana_pool
            .iter()
            .filter(|&&mana| mana & (1 << color as u8) != 0)
            .count()
            .to_string()
    })
    .join("/");
    println!(
        "TRACE mana-life|{case}|{stage}|{}|{}|{}|{}|{pool}|{counters}",
        game.stack_size(),
        actor.life,
        game.player(Two).life,
        source.tapped
    );
}

#[test]
fn the_chosen_ability_and_board_conditions_determine_the_life_effect() {
    use Color::{Blue, Colorless, Green, Red};
    use Seat::{One, Two};
    for (case, host, color, own, other, life, opposing_life) in [
        (
            "grove-colorless",
            "Grove of the Burnwillows",
            Colorless,
            &[][..],
            &[][..],
            20,
            20,
        ),
        (
            "grove-red",
            "Grove of the Burnwillows",
            Red,
            &[],
            &[],
            20,
            21,
        ),
        (
            "grove-green",
            "Grove of the Burnwillows",
            Green,
            &[],
            &[],
            20,
            21,
        ),
        (
            "talisman",
            "Pristine Talisman",
            Colorless,
            &["Ajani's Pridemate"],
            &[],
            21,
            20,
        ),
        ("tom-alone", "Black Tom Cassidy", Green, &[], &[], 20, 20),
        (
            "tom-mutant",
            "Black Tom Cassidy",
            Green,
            &["Universal Automaton"],
            &[],
            21,
            20,
        ),
        (
            "tom-opponent",
            "Black Tom Cassidy",
            Green,
            &[],
            &["Universal Automaton"],
            20,
            20,
        ),
        ("avid-none", "Avid Reclaimer", Blue, &[], &[], 20, 20),
        (
            "avid-nissa",
            "Avid Reclaimer",
            Blue,
            &["Nissa, Voice of Zendikar"],
            &[],
            22,
            20,
        ),
        ("elevator", "Temur Elevator", Blue, &[], &[], 19, 20),
        ("blessed", "Temur Elevator", Blue, &[], &[], 20, 20),
        (
            "altar-alone",
            "Altar of the Pantheon",
            Blue,
            &[],
            &[],
            20,
            20,
        ),
        (
            "altar-legendary",
            "Altar of the Pantheon",
            Blue,
            &["Day of Destiny"],
            &[],
            21,
            20,
        ),
    ] {
        let mut game = fixture(host, own, other);
        if case == "blessed" {
            game.set_city_blessing(One, true);
        }
        let source = game.player(One).battlefield[0].id;
        game.activate_mana(One, source, color, None).unwrap();
        checkpoint(&game, case, "produced", host);
        assert_eq!(game.player(One).mana_pool.as_slice(), [1 << color as u8]);
        assert_eq!(
            (game.player(One).life, game.player(Two).life),
            (life, opposing_life),
            "{case}"
        );
        game.resolve_stack().unwrap();
        checkpoint(&game, case, "settled", host);
        if case == "talisman" {
            assert_eq!(game.player(One).battlefield[1].plus_one_counters, 1);
        }
    }
}

#[test]
fn automatic_payment_commits_the_mana_effect_before_the_spell_resolves() {
    use Seat::{One, Two};
    for (case, host, name, own, recipient, after_payment, after_resolving) in [
        (
            "pay-grove-red",
            "Grove of the Burnwillows",
            "Lightning Bolt",
            &[][..],
            Target::Player(Two),
            (20, 21),
            (20, 18),
        ),
        (
            "pay-grove-generic",
            "Grove of the Burnwillows",
            "Sol Ring",
            &[],
            Target::None,
            (20, 20),
            (20, 20),
        ),
        (
            "pay-talisman",
            "Pristine Talisman",
            "Sol Ring",
            &["Ajani's Pridemate"],
            Target::None,
            (21, 20),
            (21, 20),
        ),
        (
            "pay-elevator",
            "Temur Elevator",
            "Lightning Bolt",
            &[],
            Target::Player(Two),
            (19, 20),
            (19, 17),
        ),
    ] {
        let mut game = fixture(host, own, &[]);
        game.add_card_to_zone(One, PlayerZone::Hand, card(name));
        game.cast_main(0, recipient).unwrap();
        checkpoint(&game, case, "paid", host);
        assert_eq!(
            (game.player(One).life, game.player(Two).life),
            after_payment,
            "{case}"
        );
        assert!(game.player(One).mana_pool.is_empty());
        game.resolve_stack().unwrap();
        checkpoint(&game, case, "resolved", host);
        assert_eq!(
            (game.player(One).life, game.player(Two).life),
            after_resolving,
            "{case}"
        );
        if case == "pay-talisman" {
            assert_eq!(game.player(One).battlefield[1].plus_one_counters, 1);
        }
    }
}

#[test]
fn the_opponents_cast_trigger_goes_above_the_active_players_life_gain_trigger() {
    use Seat::One;
    let host = "Pristine Talisman";
    let mut game = fixture(host, &["Ajani's Pridemate"], &["Chalice of the Void"]);
    game.add_card_to_zone(One, PlayerZone::Hand, card("Sol Ring"));
    game.cast_main(0, Target::None).unwrap();
    checkpoint(&game, "pay-with-chalice", "paid", host);
    assert_eq!(game.stack_size(), 3);
    game.resolve_top().unwrap();
    checkpoint(&game, "pay-with-chalice", "countered", host);
    assert_eq!(game.player(One).graveyard[0].name, "Sol Ring");
    assert_eq!(game.player(One).battlefield[1].plus_one_counters, 0);
    game.resolve_stack().unwrap();
    checkpoint(&game, "pay-with-chalice", "resolved", host);
    assert_eq!(game.player(One).battlefield[1].plus_one_counters, 1);
}

#[test]
fn two_mana_activations_during_one_payment_trigger_life_gain_twice() {
    use Seat::One;
    let mut game = fixture(
        "Pristine Talisman",
        &["Pristine Talisman", "Ajani's Pridemate"],
        &[],
    );
    game.add_card_to_zone(One, PlayerZone::Hand, card("Mind Stone"));
    game.cast_main(0, Target::None).unwrap();
    assert_eq!(game.player(One).life, 22);
    assert_eq!(game.stack_size(), 3);
    game.resolve_stack().unwrap();
    assert_eq!(game.player(One).battlefield[2].plus_one_counters, 2);
}

#[test]
fn prevention_shields_do_not_prevent_life_loss_from_mana() {
    use Seat::One;
    let mut game = fixture("Temur Elevator", &["Plains"], &[]);
    game.add_card_to_zone(One, PlayerZone::Hand, card("Healing Salve"));
    game.cast_modal(
        One,
        CastFrom::Hand(0),
        &[ModeChoice::targeted(1, Target::Player(One))],
    )
    .unwrap();
    game.resolve_top().unwrap();
    let elevator = game.player(One).battlefield[0].id;
    game.activate_mana(One, elevator, Color::Green, None)
        .unwrap();
    assert_eq!(game.player(One).life, 19);
}

#[test]
fn the_altars_devotion_bonus_changes_the_gods_creature_status() {
    use Seat::One;
    let mut game = fixture(
        "Altar of the Pantheon",
        &["Heliod, God of the Sun", "Serra Angel", "Savannah Lions"],
        &[],
    );
    let verify = |game: &Game, stage, expected| {
        let player = game.player(One);
        let heliod = player
            .battlefield
            .iter()
            .find(|body| body.card.name == "Heliod, God of the Sun")
            .unwrap();
        let observation = (
            player.devotion(Color::White),
            heliod.card.has_type("Creature"),
        );
        assert_eq!(observation, expected);
        println!(
            "TRACE mana-life|altar-devotion|{stage}|{}|{}",
            observation.0, observation.1
        );
    };
    verify(&game, "present", (5, true));
    let altar = game.player(One).battlefield[0].id;
    game.move_from_battlefield(One, altar, Destination::Hand)
        .unwrap();
    verify(&game, "removed", (4, false));
}
