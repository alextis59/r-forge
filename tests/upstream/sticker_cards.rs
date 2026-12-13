use super::sticker_fixture::*;
#[test]
fn testAvailableStickersExcludePlacedOnes() {
    let mut g = game(&["Grizzly Bears"]);
    let free = available(&g);
    assert_eq!(free.len(), 6);
    let taken = free[0].0;
    g.place_sticker(One, taken, body(0), 0, false).unwrap();
    let after = available(&g);
    assert_eq!(after.len(), 5);
    assert!(!after.iter().any(|&(id, _)| id == taken));
}
#[test]
fn testTicketCostGatesAvailability() {
    let mut g = game(&[]);
    let cost = g.player(One).sticker_sheets[0]
        .stickers
        .iter()
        .filter(|s| s.kind == Kind::Pt)
        .map(|s| s.tickets)
        .min()
        .unwrap();
    assert!(cost > 0);
    assert!(!available(&g).iter().any(|(_, s)| s.kind == Kind::Pt));
    g.gain_tickets(One, cost);
    assert!(available(&g).iter().any(|(_, s)| s.kind == Kind::Pt));
}
#[test]
fn testStickerReturnsToThePoolFromAHiddenZone() {
    let mut g = game(&["Grizzly Bears"]);
    let taken = available(&g)[0].0;
    g.place_sticker(One, taken, body(0), 0, false).unwrap();
    assert_eq!(available(&g).len(), 5);
    g.move_from_battlefield(One, 0, Destination::Hand).unwrap();
    assert_eq!(available(&g).len(), 6);
}
