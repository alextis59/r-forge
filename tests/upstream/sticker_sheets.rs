use super::{card_database, sticker_fixture::*};
use forge_native::{
    deck::{GamePieceType, Printed},
    recognizer::Section,
};
use std::sync::Arc;
#[test]
fn testAllSheetsLoad() {
    let sheets = card_database()
        .sticker_sheets()
        .collect::<Result<Vec<_>, _>>()
        .unwrap();
    assert_eq!(sheets.len(), 48);
    for sheet in sheets {
        let rules = Printed::read(sheet.script).unwrap();
        assert_eq!(Section::natural(rules), Section::Stickers);
        assert!(rules.is_variant());
        assert_eq!(rules.game_piece_type(), GamePieceType::StickerSheet);
    }
}
#[test]
fn testThreeSheetsAreRevealed() {
    let pool: Vec<_> = card_database()
        .sticker_sheets()
        .take(10)
        .map(|s| Arc::new(s.unwrap()))
        .collect();
    let mut p = Player::default();
    p.reveal_sticker_sheets(pool.clone(), 42);
    let g = Game::new([p, Player::default()]);
    assert_eq!(g.player(One).sticker_sheets.len(), 3);
    for (i, s) in g.player(One).sticker_sheets.iter().enumerate() {
        assert!(pool.iter().any(|entry| s.name == entry.name));
        assert!(
            g.sheet_details(One, i)
                .unwrap()
                .contains(&s.stickers[0].description())
        );
    }
}
