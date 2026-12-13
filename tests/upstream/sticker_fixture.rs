use super::{card_database, installed_card};
pub(super) use forge_native::{
    game::{
        Destination, Game, Phase, Player,
        Seat::One,
        depths::PermanentRef,
        stickers::{Choices, Id, Put},
    },
    sticker::{Kind, Sheet},
};
use std::sync::Arc;
pub(super) const ELDRAZI: &str = "Eldrazi Guacamole Tightrope";
pub(super) fn game(cards: &[&str]) -> Game<'static> {
    let mut p = Player::default();
    p.reveal_sticker_sheets(
        vec![Arc::new(
            Sheet::parse(card_database().get(ELDRAZI).unwrap()).unwrap(),
        )],
        42,
    );
    for name in cards {
        p.put_in_play(installed_card(name));
    }
    let mut g = Game::new([p, Player::default()]);
    g.phase = Phase::Main1;
    g
}
pub(super) fn body(id: u64) -> PermanentRef {
    PermanentRef {
        controller: One,
        id,
    }
}
pub(super) fn available<'a>(g: &Game<'a>) -> Vec<(Id, forge_native::sticker::Sticker<'a>)> {
    g.available_stickers(One, g.player(One).tickets)
}
pub(super) fn nth(g: &Game, kind: Kind, n: usize) -> Id {
    g.available_stickers(One, u16::MAX)
        .into_iter()
        .filter(|(_, s)| s.kind == kind)
        .nth(n)
        .unwrap()
        .0
}
pub(super) fn put(choices: Choices, kind: Option<Kind>) -> Put {
    Put {
        choices,
        kind,
        optional: true,
        no_ticket_cost: false,
        max_tickets: None,
    }
}
