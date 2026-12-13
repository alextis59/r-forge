use forge_native::{
    catalog::Catalog,
    duel::{PriorityPlay, parse_card, simulation_candidates},
    game::{
        Card, CardFace, CastFrom, Destination, Game, LandOrigin, Phase, Player, Seat,
        Seat::{One, Two},
        Target,
        card_identity::PlayerZone,
        cast_restriction::EntryChoice,
        cauldron::GraveyardCard,
    },
};
use std::sync::OnceLock;

const SPELL: &str = "Agadeem's Awakening";
const LAND: &str = "Agadeem, the Undercrypt";

fn card(name: &str) -> Card<'static> {
    static DB: OnceLock<Catalog> = OnceLock::new();
    parse_card(
        DB.get_or_init(|| Catalog::installed().unwrap())
            .get(name)
            .unwrap(),
    )
    .unwrap_or_else(|error| panic!("{name}: {error}"))
}

fn game(swamps: usize) -> Game<'static> {
    game_at_life(swamps, 20)
}

fn game_at_life(swamps: usize, life: i32) -> Game<'static> {
    let (mut player, mut opponent) = (Player::default(), Player::default());
    player.life = life;
    for _ in 0..swamps {
        player.put_in_play(card("Swamp"));
    }
    player.hand.push(card(SPELL));
    opponent.library = vec![card("Island"); 4];
    let mut game = Game::new([player, opponent]);
    game.phase = Phase::Main1;
    game
}

fn put_in_graveyard(game: &mut Game, owner: Seat, name: &str) -> GraveyardCard {
    let physical = game.add_card_to_zone(owner, PlayerZone::Graveyard, card(name));
    GraveyardCard {
        owner,
        id: game.card_by_id(physical).unwrap().graveyard_id.unwrap(),
    }
}

fn names<'a>(cards: impl Iterator<Item = &'a str>) -> String {
    let mut names: Vec<_> = cards.collect();
    names.sort_unstable();
    names.join(",")
}

fn trace_spell(game: &Game, mode: &str, step: &str) {
    let p = game.player(One);
    let id = game.top_spell_id();
    let x = id
        .and_then(|id| game.spell_on_stack(id))
        .map_or(0, |(card, _)| card.x_paid);
    let targets = id
        .and_then(|id| game.spell_graveyard_targets(id))
        .map_or(0, Iterator::count);
    println!(
        "TRACE distinct-reanimation|spell-{mode}|{step}|{}|{x}|{targets}|{}|{}|{}",
        game.stack_size(),
        p.life,
        names(
            p.battlefield
                .iter()
                .filter(|b| b.card.has_type("Creature"))
                .map(|b| b.card.name)
        ),
        names(p.graveyard.iter().map(|c| c.name)),
    );
}

#[test]
fn any_number_of_distinct_creatures_enter_together_and_share_their_entry_triggers() {
    for mode in ["all", "partial", "none", "lost"] {
        let mut game = game(6);
        let chosen = ["Memnite", "Soul Warden", "Grizzly Bears", "Benalish Knight"]
            .map(|name| put_in_graveyard(&mut game, One, name));
        let bears = put_in_graveyard(&mut game, One, "Runeclaw Bear");
        let giant = put_in_graveyard(&mut game, One, "Hill Giant");
        let island = put_in_graveyard(&mut game, One, "Island");
        let other = put_in_graveyard(&mut game, Two, "Grizzly Bears");
        let source = CastFrom::Hand(0);
        for bad in [
            [chosen[2], bears],
            [chosen[0], giant],
            [chosen[2], other],
            [chosen[1], island],
        ] {
            assert!(game.cast_reanimating_up_to_x(One, source, 3, &bad).is_err());
            assert_eq!(game.stack_size(), 0);
            assert_eq!(game.player(One).hand[0].name, SPELL);
            assert!(game.player(One).battlefield.iter().all(|body| !body.tapped));
        }
        let targets = match mode {
            "none" => &[][..],
            "lost" => &chosen[2..3],
            _ => &chosen,
        };
        game.cast_reanimating_up_to_x(One, source, 3, targets)
            .unwrap();
        let id = game.top_spell_id().unwrap();
        assert_eq!(game.targeted_spell_mana_value(Target::Spell(id)), Some(6));
        assert!(
            game.spell_graveyard_targets(id)
                .unwrap()
                .eq(targets.iter().copied())
        );
        trace_spell(&game, mode, "stack");
        if matches!(mode, "partial" | "lost") {
            game.add_card_to_zone(Two, PlayerZone::Battlefield, card("Swamp"));
            game.add_card_to_zone(Two, PlayerZone::Hand, card("Cremate"));
            game.cast_with_priority(
                Two,
                CastFrom::Hand(0),
                Target::Graveyard {
                    owner: One,
                    first: chosen[2].id,
                    second: None,
                },
                0,
            )
            .unwrap();
            game.resolve_top().unwrap();
        }
        game.resolve_top().unwrap();
        trace_spell(&game, mode, "after-return");
        game.resolve_stack().unwrap();
        trace_spell(&game, mode, "settled");
        assert_eq!(
            game.player(One).life,
            match mode {
                "all" => 23,
                "partial" => 22,
                _ => 20,
            }
        );
        assert_eq!(
            names(
                game.player(One)
                    .battlefield
                    .iter()
                    .filter(|b| b.card.has_type("Creature"))
                    .map(|b| b.card.name)
            ),
            match mode {
                "all" => "Benalish Knight,Grizzly Bears,Memnite,Soul Warden",
                "partial" => "Benalish Knight,Memnite,Soul Warden",
                _ => "",
            },
        );
        assert_eq!(game.player(One).graveyard.last().unwrap().name, SPELL);
    }
}

#[test]
fn x_zero_can_return_a_creature_with_zero_mana_value() {
    let mut game = game(3);
    let free = put_in_graveyard(&mut game, One, "Memnite");
    let one = put_in_graveyard(&mut game, One, "Soul Warden");
    let source = CastFrom::Hand(0);
    assert!(
        game.cast_reanimating_up_to_x(One, source, 0, &[one])
            .is_err()
    );
    game.cast_reanimating_up_to_x(One, source, 0, &[free])
        .unwrap();
    game.resolve_top().unwrap();
    assert_eq!(
        game.player(One).battlefield.last().unwrap().card.name,
        "Memnite"
    );
    assert_eq!(game.player(One).graveyard[0].name, "Soul Warden");
}

#[test]
fn copies_keep_x_and_target_count_while_their_controller_can_choose_new_graves() {
    let mut game = game(5);
    let chosen = [
        put_in_graveyard(&mut game, One, "Soul Warden"),
        put_in_graveyard(&mut game, One, "Grizzly Bears"),
    ];
    let extra = [
        put_in_graveyard(&mut game, Two, "Memnite"),
        put_in_graveyard(&mut game, Two, "Runeclaw Bear"),
        put_in_graveyard(&mut game, Two, "Grizzly Bears"),
        put_in_graveyard(&mut game, Two, "Hill Giant"),
    ]
    .map(|target| Target::Graveyard {
        owner: target.owner,
        first: target.id,
        second: None,
    });
    for _ in 0..2 {
        game.add_card_to_zone(Two, PlayerZone::Battlefield, card("Island"));
    }
    game.add_card_to_zone(Two, PlayerZone::Hand, card("Twincast"));
    game.cast_reanimating_up_to_x(One, CastFrom::Hand(0), 2, &chosen)
        .unwrap();
    let cast = game.top_spell_id().unwrap();
    game.cast_with_priority(Two, CastFrom::Hand(0), Target::Spell(cast), 0)
        .unwrap();
    assert!(game.resolve_copy_spell_targets(&extra[..1]).is_err());
    assert!(game.resolve_copy_spell_targets(&extra[1..3]).is_err());
    assert!(
        game.resolve_copy_spell_targets(&[extra[0], extra[3]])
            .is_err()
    );
    game.resolve_copy_spell_targets(&extra[..2]).unwrap();
    assert_eq!(
        game.targeted_spell_mana_value(Target::Spell(game.top_spell_id().unwrap())),
        Some(5)
    );
    assert!(game.spell_graveyard_targets(cast).unwrap().eq(chosen));
    game.resolve_stack().unwrap();
    assert_eq!(
        names(
            game.player(Two)
                .battlefield
                .iter()
                .filter(|b| b.card.has_type("Creature"))
                .map(|b| b.card.name)
        ),
        "Memnite,Runeclaw Bear",
    );
    assert_eq!(
        names(
            game.player(One)
                .battlefield
                .iter()
                .filter(|b| b.card.has_type("Creature"))
                .map(|b| b.card.name)
        ),
        "Grizzly Bears,Soul Warden",
    );
}

#[test]
fn the_simulator_chooses_affordable_x_without_paying_for_unused_mana_values() {
    let mut game = game(9);
    for name in [
        "Memnite",
        "Soul Warden",
        "Grizzly Bears",
        "Runeclaw Bear",
        "Hill Giant",
    ] {
        put_in_graveyard(&mut game, One, name);
    }
    assert_eq!(game.ai_x(CastFrom::Hand(0), Target::None), 4);
    let choice = simulation_candidates(&game, One)
        .into_iter()
        .find(|play| {
            matches!(
                play.action,
                PriorityPlay::Cast(CastFrom::Hand(0), Target::None)
            )
        })
        .unwrap();
    let copy = choice.simulate(&game, One).unwrap();
    assert_eq!(
        copy.player(One)
            .battlefield
            .iter()
            .filter(|b| b.card.has_type("Creature"))
            .count(),
        4
    );
    assert_eq!(
        copy.player(One)
            .battlefield
            .iter()
            .filter(|b| b.card.is_land() && b.tapped)
            .count(),
        7
    );
    assert_eq!(game.player(One).graveyard.len(), 5);
}

#[test]
fn the_undercrypt_may_enter_untapped_and_restores_the_sorcery_face_when_it_leaves() {
    for (mode, pay, life) in [
        ("pay", true, 20),
        ("decline", false, 20),
        ("short", true, 2),
    ] {
        let mut game = game_at_life(0, life);
        let result = game.with_entry_choices(&[(One, EntryChoice::PayLife(pay))], |game| {
            game.play_land_face(LandOrigin::Hand(0), CardFace::Back)
        });
        if mode == "short" {
            assert!(result.is_err());
            assert_eq!(game.player(One).hand[0].name, SPELL);
            game.play_land_face(LandOrigin::Hand(0), CardFace::Back)
                .unwrap();
        } else {
            result.unwrap();
        }
        let body = &game.player(One).battlefield[0];
        assert_eq!(body.card.name, LAND);
        assert!(body.card.is_land());
        assert_eq!(body.card.printed_mana_value(), 0);
        assert_eq!(game.player(One).life, if mode == "pay" { 17 } else { life });
        assert_eq!(body.tapped, mode != "pay");
        println!(
            "TRACE distinct-reanimation|land-{mode}|played|{}|{}|{}|{}",
            game.player(One).life,
            body.card.name,
            body.card.printed_mana_value(),
            body.tapped,
        );
        let host = body.id;
        game.move_from_battlefield(One, host, Destination::Hand)
            .unwrap();
        let front = &game.player(One).hand[0];
        assert_eq!(front.name, SPELL);
        assert_eq!(front.printed_mana_value(), 3);
        assert!(front.has_type("Sorcery"));
        println!(
            "TRACE distinct-reanimation|land-{mode}|returned|{}|{}|{}|false",
            game.player(One).life,
            front.name,
            front.printed_mana_value(),
        );
    }
}
