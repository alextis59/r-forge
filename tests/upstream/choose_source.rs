use forge_native::{
    duel::parse_card,
    game::{
        Game, Phase, Player,
        Seat::One,
        board_ability,
        depths::PermanentRef,
        source_choice::{Row, Section},
    },
};
use std::cell::Cell;

#[test]
fn stopAskingOnceOnlySectionHeadersAreLeftInThePool() {
    let script = "Name:Lone Source\nManaCost:0\nTypes:Artifact\n\
                  A:AB$ ChooseSource | Cost$ 0 | Defined$ You | Amount$ 2 | Choices$ Card.Self";
    let mut human = Player::default();
    human.put_in_play(parse_card(script).unwrap());
    let mut game = Game::new([human, Player::default()]);
    game.phase = Phase::Main1;
    let body = &game.player(One).battlefield[0];
    let card = body.card.game_id.unwrap();
    let reference = PermanentRef {
        controller: One,
        id: body.id,
    };
    game.activate_board_ability(board_ability::Play {
        source: reference,
        ability: 0,
        targets: board_ability::Targets::All,
    })
    .unwrap();

    let asked = Cell::new(0);
    game.resolve_source_choices_with(|seat, rows| {
        asked.set(asked.get() + 1);
        assert!(asked.get() <= 25, "source chooser is not ending");
        assert_eq!(seat, One);
        assert_eq!(rows.first(), Some(&Row::Heading(Section::Battlefield)));
        rows.iter().find_map(|row| match row {
            Row::Card { id, .. } => Some(*id),
            Row::Heading(_) => None,
        })
    })
    .unwrap();
    assert_eq!(game.player(One).battlefield[0].chosen_sources(), &[card]);
    assert_eq!(asked.get(), 1);
}
