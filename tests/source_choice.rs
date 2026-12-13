use forge_native::{
    catalog::Catalog,
    duel::parse_card,
    game::{
        Card, Game, Phase, Player,
        Seat::{One, Two},
        Target, board_ability,
        card_identity::PlayerZone,
        depths::PermanentRef,
        player_effect::PlayerEffect,
        source_choice::{Row, Section},
    },
};
use std::{cell::RefCell, sync::OnceLock};

fn card(name: &str) -> Card<'static> {
    static DB: OnceLock<Catalog> = OnceLock::new();
    parse_card(
        DB.get_or_init(|| Catalog::installed().unwrap())
            .get(name)
            .unwrap(),
    )
    .unwrap_or_else(|e| panic!("{name}: {e}"))
}

#[test]
fn choices_include_stack_references_and_command_cards_and_are_removed_after_selection() {
    let script = "Name:Selector\nManaCost:0\nTypes:Artifact\n\
                  A:AB$ ChooseSource | Cost$ 0 | Amount$ 8 | Choices$ Card.Self,Creature,Sorcery,Emblem | RememberChosen$ True";
    let mut p = Player::default();
    p.put_in_play(parse_card(script).unwrap());
    for _ in 0..5 {
        p.put_in_play(card("Swamp"));
    }
    p.hand.push(card("Rise from the Grave"));
    let mut q = Player::default();
    q.graveyard.push(card("Runeclaw Bear"));
    let mut game = Game::new([p, q]);
    game.phase = Phase::Main1;
    let emblem = game.add_card_to_zone(
        One,
        PlayerZone::Command,
        Card {
            types: "Emblem",
            player_effect: Some(PlayerEffect::Emblem {
                trigger: None,
                prevent_all_but_one: false,
                timestamp: 0,
            }),
            ..Card::plain("Source Emblem")
        },
    );
    let board = &game.player(One).battlefield;
    let selector = board[0].card.game_id.unwrap();
    let reference = PermanentRef {
        controller: One,
        id: board[0].id,
    };
    let bear = &game.player(Two).graveyard[0];
    let referenced = bear.game_id.unwrap();
    let spell = game.player(One).hand[0].game_id.unwrap();
    game.cast_main(
        0,
        Target::Graveyard {
            owner: Two,
            first: bear.graveyard_id.unwrap(),
            second: None,
        },
    )
    .unwrap();
    game.activate_board_ability(board_ability::Play {
        source: reference,
        ability: 0,
        targets: board_ability::Targets::All,
    })
    .unwrap();

    assert!(game.resolve_source_choices_with(|_, _| None).is_err());
    assert_eq!(game.stack_size(), 2);
    let asked = RefCell::new(Vec::new());
    game.resolve_source_choices_with(|_, rows| {
        let mut asked = asked.borrow_mut();
        if asked.is_empty() {
            let sections: Vec<_> = rows
                .iter()
                .filter_map(|row| match row {
                    Row::Heading(group) => Some(*group),
                    _ => None,
                })
                .collect();
            assert_eq!(
                sections,
                [
                    Section::Battlefield,
                    Section::Stack,
                    Section::Referenced,
                    Section::Command
                ]
            );
        }
        let id = rows
            .iter()
            .find_map(|row| match row {
                Row::Card { id, .. } => Some(*id),
                _ => None,
            })
            .expect("only prompt when a source remains");
        assert!(!asked.contains(&id));
        asked.push(id);
        Some(id)
    })
    .unwrap();
    assert_eq!(*asked.borrow(), [selector, spell, referenced, emblem]);
    assert_eq!(
        game.player(One).battlefield[0].chosen_sources(),
        asked.borrow().as_slice()
    );
    assert_eq!(
        game.player(One).battlefield[0].remembered_sources(),
        asked.borrow().as_slice()
    );
    game.resolve_stack().unwrap();
    assert!(
        game.player(One)
            .battlefield
            .iter()
            .any(|b| b.card.game_id == Some(referenced))
    );
}

#[test]
fn circle_of_protection_prevents_only_the_chosen_red_source_once() {
    let mut p = Player::default();
    p.put_in_play(card("Circle of Protection: Red"));
    p.put_in_play(card("Plains"));
    let mut q = Player::default();
    q.put_in_play(card("Mountain"));
    q.put_in_play(card("Mountain"));
    q.hand = vec![card("Lightning Bolt"), card("Shock")];
    let mut game = Game::with_starting_player([p, q], Two);
    game.phase = Phase::Main1;
    let circle = PermanentRef {
        controller: One,
        id: game.player(One).battlefield[0].id,
    };
    let bolt = game.player(Two).hand[0].game_id.unwrap();
    game.cast_main(0, Target::Player(One)).unwrap();
    game.activate_board_ability(board_ability::Play {
        source: circle,
        ability: 0,
        targets: board_ability::Targets::All,
    })
    .unwrap();
    game.resolve_source_choices_with(|_, rows| {
        assert_eq!(
            rows,
            [
                Row::Heading(Section::Stack),
                Row::Card {
                    id: bolt,
                    name: "Lightning Bolt".into()
                },
            ]
        );
        Some(bolt)
    })
    .unwrap();
    assert_eq!(game.player(One).command_zone.len(), 1);
    assert!(game.player(One).battlefield[0].chosen_sources().is_empty());
    game.cast_main(0, Target::Player(One)).unwrap();
    game.resolve_top().unwrap();
    assert_eq!(game.player(One).life, 18);
    assert_eq!(game.player(One).command_zone.len(), 1);
    game.resolve_top().unwrap();
    assert_eq!(game.player(One).life, 18);
    assert!(game.player(One).command_zone.is_empty());
}
