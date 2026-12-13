use super::*;
use forge_native::game::{Phase, card_identity::PlayerZone, depths::PermanentRef};

const GIFT: &str = "Illusions of Grandeur";
pub(super) fn bench_board(db: &Catalog) -> Result<Game<'_>, String> {
    let card = |n: &str| parse_card(db.get(n).ok_or("missing Donate benchmark card")?);
    let (mut p, mut q) = (Player::default(), Player::default());
    q.life = 30;
    p.library = vec![card("Runeclaw Bear")?; 12];
    q.library = p.library.clone();
    for _ in 0..12 {
        p.put_in_play(card("Island")?);
    }
    p.hand = vec![card(GIFT)?, card("Donate")?, card("Repeal")?];
    let mut g = Game::before_first_upkeep([q, p], Two);
    g.phase = Phase::Main1;
    Ok(g)
}
pub(super) fn benchmark(board: &Game) -> Result<u128, String> {
    let mut g = board.clone();
    let start = std::time::Instant::now();
    g.cast_from(CastFrom::Hand(0), Target::None)?;
    g.resolve_stack()?;
    let gift = g
        .player(Two)
        .battlefield
        .iter()
        .find(|b| b.card.name == GIFT)
        .ok_or("missing Illusions")?;
    g.cast_from(
        CastFrom::Hand(0),
        Target::Gift {
            recipient: One,
            permanent: PermanentRef {
                controller: Two,
                id: gift.id,
            },
        },
    )?;
    g.resolve_stack()?;
    let id = g
        .player(One)
        .battlefield
        .iter()
        .find(|b| b.card.name == GIFT)
        .ok_or("missing donated permanent")?
        .id;
    g.cast_from_x(
        CastFrom::Hand(0),
        Target::Creature {
            controller: One,
            id,
        },
        4,
    )?;
    g.resolve_stack()?;
    let duration = start.elapsed().as_nanos();
    let p = g.player(Two);
    if p.life != 40
        || g.player(One).life != 10
        || g.stack_size() != 0
        || p.library.len() != 11
        || zone(&p.hand) != "Illusions of Grandeur,Runeclaw Bear"
        || zone(&p.graveyard) != "Donate,Repeal"
        || p.battlefield
            .iter()
            .filter(|b| b.card.is_land() && b.tapped)
            .count()
            != 12
    {
        return Err("unexpected Donate benchmark result".into());
    }
    Ok(duration)
}
fn zone(cards: &[Card]) -> String {
    let mut names: Vec<_> = cards.iter().map(|c| c.name).collect();
    names.sort();
    names.join(",")
}
fn trace(mode: &str, step: &str, g: &Game) {
    let (p, q) = (g.player(Two), g.player(One));
    let gift = [("caster", Two, p), ("opponent", One, q)]
        .into_iter()
        .find_map(|(side, controller, owner)| {
            let b = owner.battlefield.iter().find(|b| b.card.name == GIFT)?;
            Some(format!(
                "{side}/{}/{}",
                b.card.owner.unwrap_or(controller) == Two,
                b.age_counters
            ))
        })
        .unwrap_or_else(|| "gone".into());
    println!(
        "TRACE donate-{mode}-{step}|{}|{},{}|{gift}|{}|{}|{}|{}",
        g.stack_size(),
        p.life,
        q.life,
        zone(&p.hand),
        zone(&q.hand),
        zone(&p.graveyard),
        zone(&q.graveyard)
    );
}
pub(super) fn run(db: &Catalog) -> Result<(), String> {
    let card = |n: &str| parse_card(db.get(n).ok_or("missing Donate card")?);
    for shield in ["lethal", "nonlethal", "Platinum Angel", "Platinum Emperion"] {
        let mut recipient = Player::default();
        recipient.life = if shield == "nonlethal" { 21 } else { 20 };
        let mut gift = card(GIFT)?;
        gift.owner = Some(Two);
        recipient.put_in_play(gift);
        if shield.starts_with("Platinum") {
            recipient.put_in_play(card(shield)?);
        }
        let mut g = Game::before_first_upkeep([recipient, Player::default()], Two);
        g.phase = Phase::Main1;
        g.check_state_effects();
        let c = &g.player(One).battlefield[0].card;
        println!(
            "TRACE donate-rank-{shield}|{}",
            forge_native::combo_catalog::Catalog::bundled().target_rank(&g, Two, One, c)
        );
    }
    let mut mana = Player::default();
    for n in ["Forest", "Forest", "Island"] {
        mana.put_in_play(card(n)?);
    }
    mana.hand = vec![card("Channel")?, card("Sapphire Medallion")?];
    let mut channel = Game::before_first_upkeep([Player::default(), mana], Two);
    channel.phase = Phase::Main1;
    channel.cast_from(CastFrom::Hand(0), Target::None)?;
    channel.resolve_stack()?;
    channel.activate_channel_mana(Two)?;
    println!(
        "TRACE donate-channel-activate|{}|{}|{}",
        channel.player(Two).life,
        channel
            .player(Two)
            .mana_pool
            .iter()
            .filter(|&&m| m == 32)
            .count(),
        channel.stack_size()
    );
    channel.cast_from(CastFrom::Hand(0), Target::None)?;
    channel.resolve_stack()?;
    println!(
        "TRACE donate-channel-spent|{}|{}|{}",
        channel.player(Two).life,
        channel.player(Two).mana_pool.len(),
        channel.player(Two).battlefield.len()
    );
    let (mut old, mut next) = (Player::default(), Player::default());
    old.put_in_play(card("Illusionary Forces")?);
    for _ in 0..5 {
        next.put_in_play(card("Mountain")?);
    }
    next.hand.push(card("Turn Against")?);
    let mut pending = Game::with_starting_player([next, old], Two);
    pending.cast_with_priority(
        One,
        CastFrom::Hand(0),
        Target::Creature {
            controller: Two,
            id: 0,
        },
        0,
    )?;
    for step in ["moved", "paid"] {
        pending.resolve_top()?;
        let host = pending
            .player(One)
            .battlefield
            .iter()
            .find(|b| b.card.name == "Illusionary Forces");
        println!(
            "TRACE donate-pending-{step}|{}|{}|{}",
            pending.stack_size(),
            host.is_some(),
            host.map_or(0, |b| b.age_counters)
        );
    }
    for mode in ["upkeep", "self", "removed", "countered", "repeal", "chain"] {
        let (mut p, mut q) = (Player::default(), Player::default());
        q.life = 30;
        p.library = vec![card("Runeclaw Bear")?; 12];
        q.library = p.library.clone();
        for _ in 0..12 {
            p.put_in_play(card("Island")?);
        }
        p.hand = vec![card(GIFT)?, card("Donate")?];
        if mode == "countered" {
            for _ in 0..2 {
                q.put_in_play(card("Island")?);
            }
        }
        if mode == "removed" {
            for _ in 0..2 {
                q.put_in_play(card("Plains")?);
            }
        }
        let mut g = Game::before_first_upkeep([q, p], Two);
        g.phase = Phase::Main1;
        g.cast_from(CastFrom::Hand(0), Target::None)?;
        g.resolve_top()?;
        trace(mode, "entered", &g);
        g.resolve_stack()?;
        trace(mode, "life", &g);
        let b = g
            .player(Two)
            .battlefield
            .iter()
            .find(|b| b.card.name == GIFT)
            .ok_or("missing gift")?;
        let gift = PermanentRef {
            controller: Two,
            id: b.id,
        };
        g.cast_from(
            CastFrom::Hand(0),
            Target::Gift {
                recipient: if mode == "self" { Two } else { One },
                permanent: gift,
            },
        )?;
        trace(mode, "announced", &g);
        if mode == "removed" {
            g.add_card_to_zone(One, PlayerZone::Hand, card("Disenchant")?);
            g.cast_with_priority(
                One,
                CastFrom::Hand(0),
                Target::Creature {
                    controller: Two,
                    id: gift.id,
                },
                0,
            )?;
        }
        if mode == "countered" {
            let target = Target::Spell(g.top_spell_id().ok_or("missing Donate on stack")?);
            g.add_card_to_zone(One, PlayerZone::Hand, card("Counterspell")?);
            g.cast_with_priority(One, CastFrom::Hand(0), target, 0)?;
        }
        g.resolve_stack()?;
        trace(mode, "gift", &g);
        if mode == "upkeep" {
            g.phase = Phase::End;
            g.advance()?;
            trace(mode, "upkeep", &g);
            g.resolve_top()?;
            trace(mode, "left", &g);
        } else if matches!(mode, "repeal" | "chain") {
            let exact = mode == "repeal";
            let id = g
                .player(One)
                .battlefield
                .iter()
                .find(|b| b.card.name == GIFT)
                .ok_or("missing donated permanent")?
                .id;
            g.add_card_to_zone(
                Two,
                PlayerZone::Hand,
                card(if exact { "Repeal" } else { "Chain of Vapor" })?,
            );
            g.cast_from_x(
                CastFrom::Hand(0),
                Target::Creature {
                    controller: One,
                    id,
                },
                if exact { 4 } else { 0 },
            )?;
            g.resolve_top()?;
            trace(mode, "left", &g);
        }
        g.resolve_stack()?;
        trace(mode, "done", &g);
    }
    Ok(())
}
