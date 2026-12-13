use super::sticker_fixture::*;
#[test]
fn testAiStickersTheCreatureTheStickerDoesMostFor() {
    let mut g = game(&["Sol Ring", "Grizzly Bears", "Colossal Dreadmaw"]);
    g.gain_tickets(One, 3);
    g.resolve_put_sticker(One, put(Choices::Nonland, None))
        .unwrap();
    let p = g.player(One);
    assert!(
        p.battlefield[0].card.stickers().is_empty() && p.battlefield[2].card.stickers().is_empty()
    );
    let stickers = p.battlefield[1].card.stickers();
    assert_eq!(stickers.len(), 1);
    assert_eq!(stickers[0].sticker.kind, Kind::Pt);
    assert_eq!(stickers[0].sticker.stats.0, 5);
    assert_eq!(p.tickets, 0);
}
#[test]
fn testAiDeclinesRatherThanShrinkItsCreature() {
    let mut g = game(&["Colossal Dreadmaw"]);
    g.gain_tickets(One, 2);
    g.resolve_put_sticker(One, put(Choices::Creature, Some(Kind::Pt)))
        .unwrap();
    assert!(g.player(One).battlefield[0].card.stickers().is_empty());
    assert_eq!(g.player(One).tickets, 2);
}

#[test]
fn testAiKeepsAPowerAndToughnessBiggerThanItsStickers() {
    let mut p = Player::default();
    p.put_in_play(super::installed_card("Ambassador Blorpityblorpboop"));
    let mut g = Game::new([p, Player::default()]);
    g.phase = Phase::Main1;
    assert_eq!(g.player(One).battlefield[0].power_toughness(), Some((3, 3)));
    g.advance().unwrap();
    assert_eq!(g.phase, Phase::Combat);
    assert_eq!(g.stack_size(), 1);
    g.resolve_stack().unwrap();
    assert_eq!(g.player(One).battlefield.len(), 1);
    assert_eq!(g.player(One).battlefield[0].power_toughness(), Some((3, 3)));
}

#[test]
fn testAiCastsASpellWhoseStickerHasNowhereToGo() {
    use forge_native::game::{Seat::Two, Target};
    let mut p = Player::default();
    p.put_in_play(super::installed_card("Colossal Dreadmaw"));
    p.hand.push(super::installed_card("Finishing Move"));
    let mut q = Player::default();
    q.put_in_play(super::installed_card("Grizzly Bears"));
    let mut g = Game::new([p, q]);
    g.phase = Phase::Main1;
    assert!(g.available_stickers(One, u16::MAX).is_empty());
    let choices = g
        .choose_hand_modes(One, 0)
        .expect("the damage makes the AI willing to play");
    assert_eq!(
        choices[0].targets,
        [(
            Target::Creature {
                controller: One,
                id: 0
            },
            1
        )]
    );
    assert_eq!(
        choices[1].targets,
        [(
            Target::Creature {
                controller: Two,
                id: 0
            },
            1
        )]
    );
}
