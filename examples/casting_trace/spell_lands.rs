use super::{Catalog, Game, One, Player, Target, Two, parse_card};
use forge_native::{
    duel::{AiPolicy, PriorityPlay, choose_priority_play, simulation_candidates},
    game::{
        Card, CardFace, CastFrom, Destination, Phase,
        card_identity::{CardId, PlayerZone},
    },
};

fn zone(g: &Game, id: CardId) -> Result<PlayerZone, &'static str> {
    for z in [
        PlayerZone::Hand,
        PlayerZone::Battlefield,
        PlayerZone::Graveyard,
        PlayerZone::Exile,
        PlayerZone::Library,
    ] {
        if [One, Two]
            .iter()
            .any(|&s| g.player(s).card_ids_in_zone(z).contains(&id))
        {
            return Ok(z);
        }
    }
    Err("missing spell-land zone")
}

fn load<'a>(db: &'a Catalog, name: &str) -> Result<Card<'a>, String> {
    parse_card(db.get(name).ok_or_else(|| format!("missing {name}"))?)
}

fn land(db: &Catalog, name: &str, from: &str, hosts: u8) -> Result<(), String> {
    let mut g = Game::new([Player::default(), Player::default()]);
    g.phase = Phase::Main1;
    for (flag, seat, creature) in [(1, One, "Grizzly Bears"), (2, Two, "Hill Giant")] {
        if hosts & flag != 0 {
            g.add_card_to_zone(seat, PlayerZone::Battlefield, load(db, creature)?);
        }
    }
    let initial = match from {
        "graveyard" => {
            g.add_card_to_zone(
                One,
                PlayerZone::Battlefield,
                load(db, "Crucible of Worlds")?,
            );
            PlayerZone::Graveyard
        }
        "exile" => {
            for _ in 0..2 {
                g.add_card_to_zone(One, PlayerZone::Battlefield, load(db, "Mountain")?);
            }
            PlayerZone::Library
        }
        _ => PlayerZone::Hand,
    };
    let id = g.add_card_to_zone(One, initial, load(db, name)?);
    if from == "exile" {
        g.add_card_to_zone(One, PlayerZone::Hand, load(db, "Abbot of Keral Keep")?);
        g.cast_main(0, Target::None)?;
        g.resolve_stack()?;
    }
    let actions: Vec<_> = simulation_candidates(&g, One)
        .into_iter()
        .filter(|a| a.card == id && a.action.land_play().is_some())
        .collect();
    let mut labels = Vec::new();
    for a in &actions {
        let label = a
            .description(&g, false)
            .ok_or("missing spell-land description")?;
        labels.push(
            label
                .rsplit_once(" (")
                .filter(|(_, s)| {
                    s.strip_suffix(')')
                        .is_some_and(|s| s.parse::<u64>().is_ok())
                })
                .map_or(label.as_str(), |(s, _)| s)
                .to_string(),
        );
    }
    labels.sort();
    let mut key = format!("{name}-{from}");
    if hosts != 0 {
        key.push_str(&format!("-hosts-{hosts}"));
    }
    let card = g.card_by_id(id).ok_or("missing spell land")?;
    println!(
        "TRACE spell-land-{key}-choices|{}|{}|{}",
        labels.join(";"),
        card.printed_mana_value(),
        card.is_land()
    );
    let action = actions.first().ok_or("no available spell-land play")?;
    let preview = action.simulate(&g, One)?;
    let simulated = preview.card_by_id(id).ok_or("missing preview card")?;
    println!(
        "TRACE spell-land-{key}-preview|{}|{:?}|{}|{}|{}",
        simulated.name,
        zone(&preview, id)?,
        simulated.printed_mana_value(),
        1 - preview.player(One).remaining_land_plays(),
        preview.player(One).life
    );
    let (origin, face) = action.action.land_play().unwrap();
    g.play_land_face(origin, face)?;
    let p = g.player(One);
    let body = p
        .battlefield
        .iter()
        .find(|b| b.card.game_id == Some(id))
        .ok_or("missing played land")?;
    let mut colors: Vec<_> = body
        .card
        .mana_abilities()
        .map(|a| {
            "WUBRGC"
                .chars()
                .enumerate()
                .filter(|(i, _)| a.colors & (1 << i) != 0)
                .map(|(_, c)| c.to_string())
                .collect::<Vec<_>>()
                .join(" ")
        })
        .collect();
    colors.sort();
    println!(
        "TRACE spell-land-{key}-board|{}|{}|{}|{}|{}|{}|{}|{}",
        body.card.name,
        body.card.printed_mana_value(),
        colors.join(";"),
        body.tapped,
        body.card.is_transformed(),
        body.can_transform(),
        1 - p.remaining_land_plays(),
        p.life
    );
    let source = body.id;
    g.move_from_battlefield(One, source, Destination::Hand)?;
    let returned = g.player(One).hand.last().ok_or("missing bounced card")?;
    println!(
        "TRACE spell-land-{key}-hand|{}|{}|{}|{}",
        returned.name,
        if returned.displayed_face() == CardFace::Front {
            "Original"
        } else {
            "Backside"
        },
        returned.printed_mana_value(),
        returned.game_id == Some(id)
    );
    Ok(())
}

fn front(db: &Catalog, name: &str) -> Result<(), String> {
    let mut g = Game::new([Player::default(), Player::default()]);
    g.phase = Phase::Main1;
    for basic in ["Plains", "Island", "Swamp", "Mountain", "Forest"] {
        for _ in 0..2 {
            g.add_card_to_zone(One, PlayerZone::Battlefield, load(db, basic)?);
        }
    }
    g.add_card_to_zone(Two, PlayerZone::Battlefield, load(db, "Mountain")?);
    g.add_card_to_zone(One, PlayerZone::Battlefield, load(db, "Grizzly Bears")?);
    g.add_card_to_zone(Two, PlayerZone::Battlefield, load(db, "Hill Giant")?);
    let bear = Target::Creature {
        controller: One,
        id: g.player(One).battlefield.last().unwrap().id,
    };
    let giant = Target::Creature {
        controller: Two,
        id: g.player(Two).battlefield.last().unwrap().id,
    };
    g.add_card_to_zone(One, PlayerZone::Graveyard, load(db, "Forest")?);
    let id = g.add_card_to_zone(One, PlayerZone::Hand, load(db, name)?);
    let target = match name {
        "Bala Ged Recovery" => Target::Graveyard {
            owner: One,
            first: g.player(One).graveyard[0].graveyard_id.unwrap(),
            second: None,
        },
        "Fell the Profane" | "Sink into Stupor" | "Song-Mad Treachery" => giant,
        "Glasswing Grace" | "Vastwood Fortification" => bear,
        "Jwari Disruption" => {
            g.add_card_to_zone(Two, PlayerZone::Hand, load(db, "Lightning Bolt")?);
            g.cast_with_priority(Two, CastFrom::Hand(0), Target::Player(One), 0)?;
            g.stack_targets().next_back().ok_or("missing Bolt")?.1
        }
        _ => Target::None,
    };
    if matches!(name, "Bridgeworks Battle" | "Khalni Ambush" | "Stump Stomp") {
        g.cast_target_clauses(One, CastFrom::Hand(0), &[&[bear], &[giant]])?;
    } else {
        g.cast_with_priority(One, CastFrom::Hand(0), target, 0)?;
    }
    let cast = g.stack_cards_of(One).last().ok_or("missing stack spell")?;
    println!(
        "TRACE spell-land-{name}-cast|{}|{}|{}",
        cast.name,
        cast.printed_mana_value(),
        g.stack_size()
    );
    g.resolve_stack()?;
    if name == "Kazandu Mammoth" {
        g.add_card_to_zone(One, PlayerZone::Hand, load(db, "Forest")?);
        g.play_land(0)?;
        g.resolve_stack()?;
    }
    let end = g.card_by_id(id).ok_or("missing resolved spell")?;
    let mut board = Vec::new();
    for (seat, label) in [(One, "A"), (Two, "B")] {
        for body in &g.player(seat).battlefield {
            if let Some((p, t)) = body.power_toughness() {
                board.push(format!(
                    "{label} {} {p}/{t} {} {} {} {}",
                    body.card.name,
                    body.marked_damage(),
                    body.has_haste(),
                    body.keywords().flying,
                    body.lifelink_instances() > 0
                ));
            }
        }
    }
    board.sort();
    println!(
        "TRACE spell-land-{name}-resolve|{}|{:?}|{}|{}|{}",
        end.name,
        zone(&g, id)?,
        g.player(One).life,
        board.join(";"),
        g.player(One).hand.len()
    );
    Ok(())
}
pub(super) fn run(db: &Catalog) -> Result<(), String> {
    for name in include_str!("../../fixtures/spell-lands.txt").lines() {
        for origin in ["hand", "graveyard", "exile"] {
            let last = if name == "Glasswing Grace" { 3 } else { 0 };
            for hosts in 0..=last {
                land(db, name, origin, hosts).map_err(|e| format!("{name} from {origin}: {e}"))?;
            }
        }
        front(db, name).map_err(|e| format!("casting {name}: {e}"))?;
    }
    for spell in ["Bridgeworks Battle", "Khalni Ambush"] {
        for event in [
            "source-leaves",
            "opponent-leaves",
            "deathtouch",
            "indestructible",
        ] {
            fight(db, spell, event)?;
        }
    }
    fight(db, "Bridgeworks Battle", "no-opponent")?;
    for spell in [
        "Chelonian Tackle",
        "Epic Confrontation",
        "Go for Blood",
        "Kapow!",
        "Pounce",
        "Prey Upon",
        "Ruthless Predation",
        "Savage Smash",
        "Wild Instincts",
    ] {
        fight(db, spell, "resolve")?;
    }
    for row in include_str!("../../fixtures/fight-spells.tsv").lines() {
        let fields: Vec<_> = row.split('\t').collect();
        let [spell, event, mine, other] = fields.as_slice() else {
            return Err(format!("invalid fight scenario {row}"));
        };
        fight_board(db, spell, event, mine, other)?;
    }
    for spell in [
        "Khalni Ambush",
        "Bridgeworks Battle",
        "Epic Confrontation",
        "Hunt the Weak",
    ] {
        for phase in [Phase::Main1, Phase::Main2] {
            for (mine, other) in [
                ("Hill Giant", "Grizzly Bears"),
                ("Grizzly Bears", "Hill Giant"),
                ("Grizzly Bears", "Grizzly Bears"),
                ("Grizzly Bears", ""),
                ("", "Hill Giant"),
                ("Grizzly Bears", "Darksteel Myr"),
            ] {
                for ready in [false, true] {
                    fight_decision(db, spell, phase, mine, other, ready, false)?;
                }
            }
        }
    }
    fight_decision(
        db,
        "Hunt the Weak",
        Phase::Main1,
        "Grizzly Bears",
        "Hill Giant",
        true,
        true,
    )?;
    for from in ["hand", "graveyard", "will"] {
        for plains in [0, 5, 6, 7] {
            for extra in ["", "Island", "Vizzerdrix"] {
                decision(db, plains, extra, from)?;
            }
        }
    }
    Ok(())
}

fn fight(db: &Catalog, spell: &str, event: &str) -> Result<(), String> {
    let source = if event == "deathtouch" {
        "Vampire Nighthawk"
    } else {
        "Grizzly Bears"
    };
    let victim = if event == "indestructible" {
        "Darksteel Myr"
    } else {
        "Hill Giant"
    };
    fight_board(db, spell, event, source, victim)
}

fn fight_board(
    db: &Catalog,
    spell: &str,
    event: &str,
    source: &str,
    victim: &str,
) -> Result<(), String> {
    let mut g = Game::new([Player::default(), Player::default()]);
    g.phase = Phase::Main1;
    for basic in ["Plains", "Island", "Swamp", "Mountain", "Forest"] {
        for _ in 0..2 {
            g.add_card_to_zone(One, PlayerZone::Battlefield, load(db, basic)?);
        }
    }
    let source_id = g.add_card_to_zone(One, PlayerZone::Battlefield, load(db, source)?);
    let source_visit = g.player(One).battlefield.last().unwrap().id;
    let source_target = Target::Creature {
        controller: One,
        id: source_visit,
    };
    let mut victims = Vec::new();
    let victim_id = if event == "no-opponent" {
        None
    } else {
        let controller = if event == "both-controlled" { One } else { Two };
        let id = g.add_card_to_zone(controller, PlayerZone::Battlefield, load(db, victim)?);
        victims.push(Target::Creature {
            controller,
            id: g.player(controller).battlefield.last().unwrap().id,
        });
        Some(id)
    };
    if matches!(event, "ferocious" | "witness-leaves") {
        g.add_card_to_zone(One, PlayerZone::Battlefield, load(db, "Rumbling Baloth")?);
    }
    g.add_card_to_zone(One, PlayerZone::Hand, load(db, spell)?);
    g.cast_target_clauses(One, CastFrom::Hand(0), &[&[source_target], &victims])?;
    if event == "witness-leaves" {
        let witness = g.player(One).battlefield.last().unwrap().id;
        g.move_from_battlefield(One, witness, Destination::Hand)?;
    }
    if event == "source-leaves" {
        g.move_from_battlefield(One, source_visit, Destination::Hand)?;
    }
    if event == "opponent-leaves" {
        g.move_from_battlefield(Two, g.player(Two).battlefield[0].id, Destination::Hand)?;
    }
    g.resolve_stack()?;
    let body = |id: CardId| -> Result<String, String> {
        let current = zone(&g, id)?;
        if current == PlayerZone::Battlefield {
            let b = [One, Two]
                .into_iter()
                .flat_map(|seat| &g.player(seat).battlefield)
                .find(|b| b.card.game_id == Some(id))
                .ok_or("missing fight creature")?;
            let (power, toughness) = b.power_toughness().ok_or("missing creature stats")?;
            Ok(format!(
                "{current:?}/{power}/{toughness}/{}/{}",
                b.marked_damage(),
                b.plus_one_counters
            ))
        } else {
            Ok(format!("{current:?}"))
        }
    };
    println!(
        "TRACE spell-land-fight-{spell}-{event}|{}|{}|{}",
        body(source_id)?,
        victim_id
            .map(body)
            .transpose()?
            .unwrap_or_else(|| "none".into()),
        g.player(One).life
    );
    Ok(())
}

fn fight_decision(
    db: &Catalog,
    spell: &str,
    phase: Phase,
    mine: &str,
    other: &str,
    ready: bool,
    accept_trade: bool,
) -> Result<(), String> {
    let mut players = [Player::default(), Player::default()];
    for _ in 0..7 {
        players[0].put_in_play(load(db, "Forest")?);
    }
    for (index, (player, name)) in players.iter_mut().zip([mine, other]).enumerate() {
        if !name.is_empty() {
            player.put_in_play(load(db, name)?);
            player.battlefield.last_mut().unwrap().summoning_sick = index != 0 || !ready;
        }
    }
    let mut g = Game::new(players);
    // Use a seed for each outcome of the optional trade. Java uses its own seeded generator.
    g.set_random_seed(if accept_trade { 29 } else { 17 });
    g.phase = phase;
    g.add_card_to_zone(One, PlayerZone::Hand, load(db, spell)?);
    for _ in 0..10 {
        g.add_card_to_zone(One, PlayerZone::Library, load(db, "Plains")?);
        g.add_card_to_zone(Two, PlayerZone::Library, load(db, "Forest")?);
    }
    let decision = match choose_priority_play(&mut g, One, AiPolicy::default()) {
        None => "pass",
        Some(
            PriorityPlay::Cast(CastFrom::Hand(i), _)
            | PriorityPlay::TargetClauses(CastFrom::Hand(i), _),
        ) => g.player(One).hand[i].name,
        Some(action) => return Err(format!("unexpected fight choice {action:?}")),
    };
    let main = if phase == Phase::Main1 { 1 } else { 2 };
    let readiness = if ready { "-ready" } else { "" };
    let trade = if accept_trade { "-trade" } else { "" };
    println!(
        "TRACE spell-land-fight-choice-{spell}-{main}-{mine}-{other}{readiness}{trade}|{decision}"
    );
    Ok(())
}

fn decision(db: &Catalog, plains: usize, extra: &str, from: &str) -> Result<(), String> {
    let mut g = Game::new([Player::default(), Player::default()]);
    g.phase = Phase::Main2;
    for _ in 0..plains {
        g.add_card_to_zone(One, PlayerZone::Battlefield, load(db, "Plains")?);
    }
    if from == "graveyard" {
        g.add_card_to_zone(
            One,
            PlayerZone::Battlefield,
            load(db, "Crucible of Worlds")?,
        );
    }
    let zone = if from == "hand" {
        PlayerZone::Hand
    } else {
        PlayerZone::Graveyard
    };
    g.add_card_to_zone(One, zone, load(db, "Skyclave Cleric")?);
    if !extra.is_empty() {
        g.add_card_to_zone(One, PlayerZone::Hand, load(db, extra)?);
    }
    for _ in 0..10 {
        g.add_card_to_zone(One, PlayerZone::Library, load(db, "Plains")?);
        g.add_card_to_zone(Two, PlayerZone::Library, load(db, "Forest")?);
    }
    if from == "will" {
        for _ in 0..3 {
            g.add_card_to_zone(One, PlayerZone::Battlefield, load(db, "Swamp")?);
        }
        let index = g.player(One).hand.len();
        g.add_card_to_zone(One, PlayerZone::Hand, load(db, "Yawgmoth's Will")?);
        g.cast_main(index, Target::None)?;
        g.resolve_stack()?;
    }
    let chosen = choose_priority_play(&mut g, One, AiPolicy::default());
    let action = match chosen {
        None => "pass".to_string(),
        Some(PriorityPlay::Cast(source, _)) => format!(
            "{}/spell",
            source.card_in(&g, One).ok_or("missing spell choice")?.name
        ),
        Some(play) => {
            let (origin, _) = play
                .land_play()
                .ok_or_else(|| format!("unexpected spell-land choice {play:?}"))?;
            let name = match origin {
                forge_native::game::LandOrigin::Hand(i) => g.player(One).hand[i].name,
                forge_native::game::LandOrigin::Graveyard { owner, id, .. } => {
                    g.player(owner)
                        .graveyard
                        .iter()
                        .find(|c| c.graveyard_id == Some(id))
                        .ok_or("missing graveyard choice")?
                        .name
                }
                _ => return Err("unavailable spell-land origin".into()),
            };
            format!("{name}/land")
        }
    };
    println!("TRACE spell-land-decision-{from}-{plains}-{extra}|{action}");
    Ok(())
}
