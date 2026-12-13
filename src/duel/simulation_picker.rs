//! Score legal spell and land sequences on private boards using Forge's two-part position score.
use super::{Game, PositionScore, PriorityPlay};
use crate::{
    game::{
        Card, CardFace, CastFrom, LandOrigin, Outcome, Phase, Seat, Target, card_identity::CardId,
    },
    state_evaluator::game_position,
};
use std::collections::HashSet;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlannedPlay {
    pub action: PriorityPlay,
    pub card: CardId,
}
impl PlannedPlay {
    /// Reproduce the pinned GameSimulator's application of this candidate to a private board.
    pub fn simulate<'a>(&self, game: &Game<'a>, seat: Seat) -> Result<Game<'a>, &'static str> {
        game.simulate_play(true, |g| apply_in_simulator(g, seat, self.action.clone()))
    }
    /// Named card choices in decision order, including a sacrifice paid when announcing a tutor.
    pub fn land_search_choices<'g>(&self, game: &'g Game) -> Option<[&'g str; 2]> {
        let PriorityPlay::SearchForLand {
            sacrifice, find, ..
        } = self.action
        else {
            return None;
        };
        Some([
            game.card_by_id(sacrifice)?.name,
            game.card_by_id(find)?.name,
        ])
    }

    pub fn mode_description(&self, game: &Game) -> Option<String> {
        let PriorityPlay::Modal(_, choices) = &self.action else {
            return None;
        };
        let card = game.card_by_id(self.card)?;
        let spec = card.modal.as_ref()?;
        let text = choices
            .iter()
            .map(|c| {
                spec.modes[c.index]
                    .description
                    .replace("CARDNAME", card.name)
            })
            .collect::<Vec<_>>()
            .join(" ");
        Some(format!("{} -> {text}", card.name))
    }
    /// Render the chosen ability using the physical card's game-local identity.
    pub fn description(&self, game: &Game, include_host: bool) -> Option<String> {
        let card = game.card_by_id(self.card)?;
        self.description_of(game, card, include_host)
    }

    pub(super) fn description_of(
        &self,
        game: &Game,
        card: &Card,
        include_host: bool,
    ) -> Option<String> {
        let description = match self.action {
            PriorityPlay::Equip { .. } => "Equip".into(),
            PriorityPlay::TargetPlayer { .. } => match card.player_ability.as_ref()?.effect {
                crate::game::player_ability::Effect::LoseLife(n) => {
                    format!("Target player loses {n} life.")
                }
                crate::game::player_ability::Effect::Blight(n) => {
                    format!("Target opponent blights {n}.")
                }
                crate::game::player_ability::Effect::Discard(n) => {
                    format!("Target player discards {n}.")
                }
                crate::game::player_ability::Effect::Mill(n) => {
                    format!("Target player mills {n}.")
                }
                crate::game::player_ability::Effect::MillUntilCreature => return None,
            },
            PriorityPlay::TargetPlayerWithX { x, .. } => format!(
                "Target opponent mills until a creature card or {x} cards enter their graveyard."
            ),
            PriorityPlay::RecoverGraveyardCard(p) => {
                card.graveyard_recovery.get(p.ability)?.description.into()
            }
            PriorityPlay::HandEntry(_) => {
                "Put a creature card from your hand onto the battlefield.".to_owned()
            }
            PriorityPlay::GraveyardAbility(_) => {
                format!("{:?}", card.graveyard_ability.as_ref()?.kind)
            }
            PriorityPlay::PumpSelf(_) => format!(
                "Get +{}/+{} until end of turn.",
                card.self_pump?.power, card.self_pump?.toughness
            ),
            PriorityPlay::DiscardForGraveyardText(_) => "Discard a card.".to_owned(),
            PriorityPlay::Blitz { .. } => "Blitz".into(),
            PriorityPlay::Mutate { .. } => "Mutate".into(),
            PriorityPlay::Evoke { .. } => "Evoke".into(),
            PriorityPlay::CastWithAdditional { option, .. } => {
                format!("Additional cost option {}", option + 1)
            }
            PriorityPlay::CastAlternative { .. } => "Alternative cost".into(),
            PriorityPlay::Adventure { .. } => card.adventure_spell()?.name.to_string(),
            PriorityPlay::Omen { .. } => card.omen_spell()?.name.to_string(),
            PriorityPlay::ModalBack { .. } => card.modal_back_spell()?.name.to_string(),
            PriorityPlay::SplitSpell { half, .. } => card.split_half(half)?.name.to_string(),
            PriorityPlay::Warp { .. } => format!("Warp {}", card.warp_cost.as_ref()?.mana),
            PriorityPlay::Dash(_) => format!("Dash {}", card.dash_cost.as_ref()?),
            PriorityPlay::CastMorph(_) => "Cast face down".into(),
            PriorityPlay::TurnFaceUp { .. } => "Turn face up".into(),
            PriorityPlay::Forecast { .. } => "Forecast".into(),
            PriorityPlay::SacrificeForScry { .. } => {
                card.sacrifice_scry.as_ref()?.description.into()
            }
            PriorityPlay::SacrificeForDamage { .. } => {
                "Sacrifice a creature to deal damage.".into()
            }
            PriorityPlay::SacrificeTutor(_) => "Sacrifice to search the library.".into(),
            PriorityPlay::SacrificeForLand { .. } => {
                "Sacrifice another creature to search for a land.".into()
            }
            PriorityPlay::DamageX { x, .. } => format!("Deal {x} damage."),
            PriorityPlay::DiscardCounter { .. } => "Discard a card to counter target spell.".into(),
            PriorityPlay::CounterDamage { .. } => format!(
                "Remove a +1/+1 counter to deal {} damage.",
                card.counter_damage?
            ),
            PriorityPlay::TapDamage { .. } => {
                format!("Deal {} damage to any target.", card.tap_damage?)
            }
            PriorityPlay::CreateTokens(_) => card
                .script
                .lines()
                .filter_map(|line| line.strip_prefix("A:"))
                .find(|a| crate::ability::field(a, "AB") == Some("Token"))
                .and_then(|a| crate::ability::field(a, "SpellDescription"))
                .unwrap_or("Create tokens.")
                .replace("CARDNAME", card.name),
            PriorityPlay::DiscardToCopy(_, _) => "Create a token copy.".to_owned(),
            PriorityPlay::TapCreatures(_) => format!("{:?}", card.tap_creatures.as_ref()?.kind),
            PriorityPlay::ArtifactControl(play) => match play.action {
                crate::game::artifact_control::Action::MakeArtifact => {
                    "Target permanent becomes an artifact."
                }
                crate::game::artifact_control::Action::GainControl => {
                    "Gain control of target artifact."
                }
            }
            .into(),
            PriorityPlay::Animate(_) => "Become a creature until end of turn.".to_owned(),
            PriorityPlay::PermanentAbility { action, .. } => {
                use crate::game::depths::Action;
                match action {
                    Action::CopyLand(_) => format!(
                        "{{{}}}, {{T}}: {} becomes a copy of target land, except it has this ability.",
                        card.copy_land_cost?, card.name
                    ),
                    Action::RemoveIce => format!(
                        "{{{}}}: Remove an ice counter from {}.",
                        card.remove_ice_cost?, card.name
                    ),
                    Action::Wipe(_) => format!(
                        "Sacrifice {}: Remove all counters from target permanent.",
                        card.name
                    ),
                    Action::DestroyLand(_) => {
                        let description = card
                            .script
                            .lines()
                            .filter_map(|line| line.strip_prefix("A:"))
                            .find(|a| crate::ability::field(a, "AB") == Some("Destroy"))
                            .and_then(|a| crate::ability::field(a, "SpellDescription"))?;
                        let rule = card.destroy_land?;
                        let cost = if rule.mana() == 0 {
                            String::new()
                        } else {
                            format!("{{{}}}, ", rule.mana())
                        };
                        let sacrifice = if matches!(
                            rule,
                            crate::game::depths::LandDestruction::SacrificeLand(_)
                        ) {
                            "a land"
                        } else {
                            card.name
                        };
                        format!(
                            "{cost}{{T}}, Sacrifice {sacrifice}: {}",
                            description.replace("CARDNAME", card.name)
                        )
                    }
                }
            }
            ref play @ (PriorityPlay::ExileLand(_)
            | PriorityPlay::Land(_)
            | PriorityPlay::GraveyardLand { .. }
            | PriorityPlay::LandFace { .. }) => {
                let (origin, face) = play.land_play()?;
                let mut text = "Play land".to_owned();
                if card.is_modal_double_faced() {
                    text = format!("{text} ({})", card.land_face(face)?.name);
                }
                let grant = match origin {
                    LandOrigin::Exile(play) => Some(play.source),
                    LandOrigin::Graveyard { grant, .. } => grant,
                    LandOrigin::Hand(_) | LandOrigin::LibraryTop | LandOrigin::EffectLibrary(_) => {
                        None
                    }
                };
                if let Some(id) = grant {
                    let name = game.card_by_id(id).map(|c| c.name).or_else(|| {
                        [Seat::One, Seat::Two]
                            .into_iter()
                            .flat_map(|seat| &game.player(seat).command_zone)
                            .filter_map(|c| c.effect_source)
                            .find(|(_, source)| *source == id)
                            .map(|(name, _)| name)
                    })?;
                    text.push_str(&format!(" by {name} ({id})"));
                }
                text
            }
            PriorityPlay::RedirectDamage(p) => {
                format!("Redirect damage with {} activation(s).", p.activations)
            }
            PriorityPlay::Retaliation(_, _) => {
                "Destroy target creature that dealt damage to you this turn.".into()
            }
            PriorityPlay::Loyalty(play) => card
                .loyalty_abilities
                .get(play.ability)?
                .description
                .replace("CARDNAME", card.name),
            PriorityPlay::BoardAbility(play) => card
                .board_abilities
                .get(play.ability)?
                .description
                .replace("CARDNAME", card.name),
            PriorityPlay::Room(crate::game::rooms::Action::Unlock { door, .. }) => {
                format!("Unlock {}", card.room.as_ref()?.faces[door as usize].name)
            }
            PriorityPlay::Room(crate::game::rooms::Action::Key { .. }) => {
                "Lock or unlock a door of target Room you control.".into()
            }
            PriorityPlay::Outlast(_) => "Outlast".into(),
            PriorityPlay::ReturnNextSpell(_) => {
                "Return the next instant or sorcery to hand.".into()
            }
            PriorityPlay::SacrificeCounters { .. } => format!(
                "Put {} +1/+1 counters on {}.",
                card.sacrifice_counters.as_ref()?.count,
                card.name
            ),
            PriorityPlay::Monstrosity { x, .. } => format!(
                "Monstrosity {}.",
                card.monstrosity.as_ref()?.counters.unwrap_or(x)
            ),
            PriorityPlay::HandSearch { ability, .. } => {
                match card.hand_searches.get(ability)?.filter {
                    crate::game::hand_search::Filter::ManaValue(_) => "Transmute".into(),
                    crate::game::hand_search::Filter::BasicPlainsOrSmallCreature(_) => {
                        "Search".into()
                    }
                    crate::game::hand_search::Filter::Type(ty) => format!("{ty}cycling"),
                }
            }
            PriorityPlay::Scavenge { .. } => "Scavenge".into(),
            PriorityPlay::Channel { .. } => "Channel".into(),
            PriorityPlay::Ninjutsu { .. } => "Ninjutsu".into(),
            PriorityPlay::Bloodrush { .. } => "Bloodrush".into(),
            PriorityPlay::Reinforce { .. } => "Reinforce".into(),
            PriorityPlay::Suspend(_) => "Suspend".into(),
            PriorityPlay::Defer(_) => match card.deferral.as_deref()? {
                crate::game::deferral::Deferral::Foretell(_) => "Foretell".into(),
                crate::game::deferral::Deferral::Plot(_) => "Plot".into(),
            },
            PriorityPlay::ExileGraveyardCard(play) => card
                .graveyard_exilers
                .get(play.ability)?
                .description
                .replace("CARDNAME", card.name),
            PriorityPlay::ManaLoop(
                crate::game::mana_loops::Play::TapIsland { color, .. }
                | crate::game::mana_loops::Play::TapCreature { color, .. },
            ) => {
                format!(
                    "Add {{{}}}.",
                    ["W", "U", "B", "R", "G", "C"][color as usize]
                )
            }
            PriorityPlay::ManaLoop(crate::game::mana_loops::Play::Produce { .. }) => {
                "Add mana for each color among permanents you control.".into()
            }
            PriorityPlay::ManaLoop(crate::game::mana_loops::Play::TapMonolith { .. }) => {
                "Add {C}{C}{C}.".into()
            }
            PriorityPlay::ManaLoop(crate::game::mana_loops::Play::TapArtifactReveal { .. }) => {
                crate::game::runaway::Activation::from_script(card.name, card.script, "Reveal")?
                    .description
                    .into()
            }
            PriorityPlay::ManaLoop(crate::game::mana_loops::Play::StaffDraw { .. }) => {
                "Draw a card.".into()
            }
            PriorityPlay::ManaLoop(crate::game::mana_loops::Play::CastBallista { x, .. }) => {
                format!("Cast {} with X = {x}.", card.name)
            }
            PriorityPlay::ManaLoop(crate::game::mana_loops::Play::CreateSliver { .. }) => {
                "Create a 1/1 colorless Sliver creature token.".into()
            }
            PriorityPlay::ManaLoop(crate::game::mana_loops::Play::Untap(play)) => card
                .board_abilities
                .get(play.ability)?
                .description
                .replace("CARDNAME", card.name),
            PriorityPlay::FetchLand(_) => card
                .script
                .lines()
                .filter_map(|s| s.strip_prefix("A:"))
                .find(|a| crate::ability::field(a, "AB") == Some("ChangeZone"))
                .and_then(|a| crate::ability::field(a, "SpellDescription"))
                .unwrap_or("Search your library for a land.")
                .into(),
            PriorityPlay::LibraryMana(_) => card
                .script
                .lines()
                .filter_map(|l| l.strip_prefix("A:"))
                .filter(|a| {
                    crate::ability::mana::ActivatedMana::read(card.script, a)
                        .is_ok_and(|m| m.adds_mana && !m.is_mana_ability)
                })
                .find_map(|a| crate::ability::field(a, "SpellDescription"))?
                .replace("CARDNAME", card.name),
            PriorityPlay::Cast(..)
            | PriorityPlay::AssemblyCast(_)
            | PriorityPlay::SearchForLand { .. }
            | PriorityPlay::Modal(..)
            | PriorityPlay::TargetClauses(..) => {
                if card
                    .spell
                    .contains(&crate::game::Effect::SearchLandSacrificingLand)
                    && let Some(oracle) = card
                        .script
                        .lines()
                        .find_map(|line| line.strip_prefix("Oracle:"))
                {
                    oracle.replace("\\n", "\n")
                } else if let Some(description) = card
                    .script
                    .lines()
                    .filter_map(|l| l.strip_prefix("A:SP$"))
                    .find_map(|a| crate::ability::field(a, "SpellDescription"))
                {
                    description.replace("CARDNAME", card.name)
                } else if let crate::game::Permanent::Creature {
                    power, toughness, ..
                } = card.permanent
                {
                    format!("{} - Creature {power} / {toughness}", card.name)
                } else {
                    card.name.to_owned()
                }
            }
            PriorityPlay::DiscardPump { .. } | PriorityPlay::GraveyardPump { .. } => card
                .script
                .lines()
                .filter_map(|l| l.strip_prefix("A:"))
                .filter(|a| {
                    crate::ability::field(a, "AB") == Some("Pump")
                        && crate::ability::field(a, "Cost").is_some_and(|cost| {
                            cost.contains(
                                if matches!(self.action, PriorityPlay::GraveyardPump { .. }) {
                                    "ExileFromGrave<"
                                } else {
                                    "Discard<"
                                },
                            )
                        })
                })
                .find_map(|a| crate::ability::field(a, "SpellDescription"))?
                .replace("CARDNAME", card.name),
        };
        if !include_host {
            return Some(description);
        }
        let mut short = description.replace(card.name, "<$>");
        if short.chars().count() > 40 {
            short = short.chars().take(40).collect();
            short.push_str("...");
        }
        Some(format!("{} ({}) -> {short}", card.name, self.card))
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SimulationPlan {
    pub decisions: Vec<PlannedPlay>,
    pub score: PositionScore,
    pub simulations: usize,
}

fn land_candidate(origin: LandOrigin, face: CardFace, card: CardId) -> PlannedPlay {
    let action = PriorityPlay::for_land(origin, face);
    PlannedPlay { action, card }
}

fn granted_land_candidates(
    result: &mut Vec<PlannedPlay>,
    card: &Card,
    id: CardId,
    grants: &[LandOrigin],
) {
    for face in [CardFace::Front, CardFace::Back] {
        if card.land_face(face).is_none() {
            continue;
        }
        // Forge's picker takes each already-granted ability and expands its MayPlay
        // alternatives again. Their source and order are visible in simulation plans.
        for &origin in grants {
            result.push(land_candidate(origin, face, id));
            result.extend(grants.iter().map(|&grant| land_candidate(grant, face, id)));
        }
    }
}

fn add_spell_plays(
    game: &Game,
    seat: Seat,
    source: CastFrom,
    card: &Card,
    id: CardId,
    result: &mut Vec<PlannedPlay>,
) {
    if game.needless_combat_pump(seat, card) {
        return;
    }
    if card.instant_combat_pump()
        && game.stack_size() == 0
        && (game.phase == Phase::Main1
            || game.phase == Phase::Combat
                && matches!(
                    game.combat_step,
                    crate::game::CombatStep::Begin | crate::game::CombatStep::DeclareAttackers
                ))
    {
        return;
    }
    if let Some(modal) = card.choice_spec() {
        result.extend(
            game.payable_alternatives(seat, source, card, Target::None)
                .into_iter()
                .map(|cost| PlannedPlay {
                    action: PriorityPlay::CastAlternative {
                        source,
                        target: Target::None,
                        cost,
                    },
                    card: id,
                }),
        );
        if modal.prefers_ranked_group() {
            let x = game.ai_x_for(seat, source, Target::None);
            if game.can_attempt_modal_cast(seat, source)
                && let Some(choice) = modal.preferred_ranked_group(game, seat, card, x)
            {
                result.push(PlannedPlay {
                    action: PriorityPlay::TargetClauses(source, [choice].into()),
                    card: id,
                });
            }
            return;
        }
        if game.can_attempt_modal_cast(seat, source) {
            let start = result.len();
            let x = game.ai_x_for(seat, source, Target::None);
            modal.visit_choices(game, seat, card.colors, x, |choices| {
                if crate::ai_timeout::check().is_err() {
                    return false;
                }
                result.push(PlannedPlay {
                    action: if modal.fixed_order {
                        PriorityPlay::TargetClauses(source, choices.into())
                    } else {
                        PriorityPlay::Modal(source, choices.into())
                    },
                    card: id,
                });
                true
            });
            if result.len() == start {
                result.push(PlannedPlay {
                    action: PriorityPlay::Cast(source, Target::None),
                    card: id,
                });
            }
        }
        return;
    }
    if card
        .spell
        .contains(&crate::game::Effect::SearchLandSacrificingLand)
    {
        let mut seen_names = HashSet::new();
        let lands: Vec<_> = game
            .player(seat)
            .library
            .iter()
            .rev()
            .filter(|c| c.is_land() && seen_names.insert(c.name))
            .filter_map(|c| c.game_id)
            .collect();
        for sacrifice in game.land_search_sacrifices(seat, source) {
            result.extend(lands.iter().map(|&find| PlannedPlay {
                action: PriorityPlay::SearchForLand {
                    source,
                    sacrifice,
                    find,
                },
                card: id,
            }));
        }
    }
    let targets = if card.aura.is_some() {
        // Forge's attachment target selector visits battlefield cards in zone order.
        [Seat::One, Seat::Two]
            .into_iter()
            .flat_map(|controller| {
                game.player(controller)
                    .battlefield
                    .iter()
                    .map(move |b| Target::Creature {
                        controller,
                        id: b.id,
                    })
            })
            .filter(|&target| game.valid_target(seat, card, target))
            .collect()
    } else {
        let Some(default) = game.exile_target(seat, card) else {
            return;
        };
        let mut targets = vec![default];
        if default != Target::None
            && !matches!(default, Target::Graveyard { .. } | Target::HandCard { .. })
        {
            for side in [seat.opponent(), seat] {
                for target in std::iter::once(Target::Player(side)).chain(
                    game.player(side)
                        .battlefield
                        .iter()
                        .filter(|b| card.prefers_ai_target(b, game.revolt(seat)))
                        .map(|b| Target::Creature {
                            controller: side,
                            id: b.id,
                        }),
                ) {
                    if target != default && game.valid_target(seat, card, target) {
                        targets.push(target);
                    }
                }
                for (_, target) in game
                    .stack_targets()
                    .rev()
                    .filter(|(owner, _)| *owner == side)
                {
                    if target != default && game.valid_target(seat, card, target) {
                        targets.push(target);
                    }
                }
            }
        }
        targets
    };
    for target in targets {
        result.extend(
            game.payable_alternatives(seat, source, card, target)
                .into_iter()
                .map(|cost| PlannedPlay {
                    action: PriorityPlay::CastAlternative {
                        source,
                        target,
                        cost,
                    },
                    card: id,
                }),
        );
        if !card.additional_costs.is_empty() {
            result.extend(
                game.additional_cost_plays(seat, source, target, card)
                    .into_iter()
                    .map(|action| PlannedPlay { action, card: id }),
            );
            continue;
        }
        let x = game.ai_x_for(seat, source, target);
        if card.reanimation().is_some_and(|rule| {
            rule.requires_distinct_mana_values() && !rule.has_distinct_target(game, seat, x)
        }) {
            continue;
        }
        if game.payment_from_x(seat, source, target, x, true).is_ok() {
            result.push(PlannedPlay {
                action: PriorityPlay::Cast(source, target),
                card: id,
            });
        }
    }
}

/// Enumerate the legal decisions considered by the spell and land simulation policy.
pub fn simulation_candidates(game: &Game, seat: Seat) -> Vec<PlannedPlay> {
    let p = game.player(seat);
    let mut result = Vec::new();
    let mut seen = HashSet::new();
    let sources = (0..p.hand.len())
        .map(CastFrom::Hand)
        .chain((0..p.command_zone.len()).map(CastFrom::Command))
        .chain(
            p.graveyard
                .iter()
                .enumerate()
                .filter(|(_, c)| c.flashback_mana.is_some())
                .map(|(i, _)| CastFrom::ManaFlashback(i)),
        )
        .chain(
            p.graveyard
                .iter()
                .filter(|c| p.may_recast(c))
                .filter_map(|c| c.graveyard_id.map(CastFrom::Graveyard)),
        )
        .chain(game.graveyard_blitz_sources(seat))
        .chain(game.deferred_sources(seat))
        .chain(game.granted_exile_sources(seat))
        .chain(game.foreign_graveyard_casts(seat))
        .chain(game.graveyard_keyword_casts(seat))
        .chain(std::iter::once(CastFrom::LibraryTop));
    for source in sources {
        let face_up = source.card_in(game, seat);
        let Some(card) = face_up
            .or_else(|| game.morph_source(seat, source))
            .or_else(|| {
                source.card_for_mana(
                    game,
                    seat,
                    crate::game::SpellMana::Blitz(crate::game::BlitzOrigin::Printed),
                )
            })
        else {
            continue;
        };
        let Some(id) = card.game_id else {
            continue;
        };
        // Forge prunes duplicate hand cards by owner and name while enumerating plays.
        if matches!(source, CastFrom::Hand(_)) && !seen.insert((card.owner, card.name)) {
            continue;
        }
        result.extend(
            game.blitz_plays(seat, source, card)
                .map(|action| PlannedPlay { action, card: id }),
        );
        if card.mutate_cost.is_some() {
            result.extend(
                game.mutate_plays(seat, source, card)
                    .map(|action| PlannedPlay { action, card: id }),
            );
        }
        if card.evoke_cost.is_some() {
            result.extend(
                game.evoke_plays(seat, source, card)
                    .map(|action| PlannedPlay { action, card: id }),
            );
        }
        if (card.secondary_spell().is_some() || card.modal_back_spell().is_some())
            && let Some(action) = super::secondary_spell_play(game, seat, source, true)
        {
            result.push(PlannedPlay { action, card: id });
        }
        result.extend(
            super::split_spell_plays(game, seat, source, true)
                .map(|(action, _)| PlannedPlay { action, card: id }),
        );
        if card.warp_cost.is_some()
            && let Some(action) = game.warp_play(seat, source)
        {
            result.push(PlannedPlay { action, card: id });
        }
        if card.dash_cost.is_some() && game.can_dash(seat, source) {
            result.push(PlannedPlay {
                action: PriorityPlay::Dash(source),
                card: id,
            });
        }
        if card.morph.is_some() && game.can_cast_morph(seat, source) {
            result.push(PlannedPlay {
                action: PriorityPlay::CastMorph(source),
                card: id,
            });
        }
        if card.ninjutsu.is_some() && game.discovers_ninjutsu(seat, source) {
            for attacker in game.unblocked_attackers(seat) {
                result.push(PlannedPlay {
                    card: id,
                    action: PriorityPlay::Ninjutsu { source, attacker },
                });
            }
        }
        if let CastFrom::Hand(index) = source
            && card.bloodrush.is_some()
            && game.discovers_bloodrush(seat, index)
        {
            for b in &p.battlefield {
                if !b.bloodrush_targetable_from(seat, seat, card.colors) {
                    continue;
                }
                result.push(PlannedPlay {
                    action: PriorityPlay::Bloodrush {
                        index,
                        target: crate::game::depths::PermanentRef {
                            controller: seat,
                            id: b.id,
                        },
                    },
                    card: id,
                });
            }
        }
        if face_up.is_none() {
            continue;
        }
        if card.channel.is_some()
            && let CastFrom::Hand(index) = source
        {
            for target in game.channel_targets(seat, index) {
                result.push(PlannedPlay {
                    action: PriorityPlay::Channel { index, target },
                    card: id,
                });
            }
        }
        if !card.is_land() {
            add_spell_plays(game, seat, source, card, id, &mut result);
        }
        if seat == game.active
            && game.can_play_land()
            && let CastFrom::Hand(i) = source
        {
            for face in [CardFace::Front, CardFace::Back] {
                if card.land_face(face).is_some() {
                    result.push(land_candidate(LandOrigin::Hand(i), face, id));
                }
            }
        }
    }
    result.extend(game.basic_land_searches(seat).filter_map(|b| {
        Some(PlannedPlay {
            action: PriorityPlay::FetchLand(b.id),
            card: b.card.game_id?,
        })
    }));
    if seat == game.active && game.can_play_land() {
        if let Some(card) = LandOrigin::LibraryTop.card_in(game)
            && let Some(id) = card.game_id
            && game.library_top_land_face(seat).is_some()
        {
            granted_land_candidates(&mut result, card, id, &[LandOrigin::LibraryTop]);
        }
        let mut exiled = Vec::<(CardId, &Card, Vec<LandOrigin>)>::new();
        for (play, card) in game.granted_exile_lands(seat) {
            if let Some(id) = card.game_id {
                if let Some((_, _, grants)) = exiled.iter_mut().find(|(other, _, _)| *other == id) {
                    grants.push(LandOrigin::Exile(play));
                } else {
                    exiled.push((id, card, vec![LandOrigin::Exile(play)]));
                }
            }
        }
        for (id, card, grants) in exiled {
            granted_land_candidates(&mut result, card, id, &grants);
        }
        for (owner, id, card) in game.graveyard_lands(seat) {
            let Some(physical) = card.game_id else {
                continue;
            };
            let mut grants: Vec<_> = p
                .battlefield
                .iter()
                .filter(|b| b.card.grants_graveyard_lands)
                .filter_map(|b| {
                    Some(LandOrigin::Graveyard {
                        owner,
                        id,
                        grant: Some(b.card.game_id?),
                    })
                })
                .collect();
            if p.play_from_graveyard {
                grants.push(LandOrigin::Graveyard {
                    owner,
                    id,
                    grant: None,
                });
            }
            granted_land_candidates(&mut result, card, physical, &grants);
        }
    }
    for host in &p.battlefield {
        if host.card.tap_tokens.is_some()
            && let Some(card) = host.card.game_id
            && game.discovers_token_activation(seat, host.id)
        {
            result.push(PlannedPlay {
                card,
                action: PriorityPlay::CreateTokens(host.id),
            });
        }
        if host.card.copy_land_cost.is_none()
            && host.card.destroy_land.is_none()
            && host.card.remove_ice_cost.is_none()
            && !host.card.sacrifice_wipes_counters
        {
            continue;
        }
        let Some(card) = host.card.game_id else {
            continue;
        };
        let source = crate::game::depths::PermanentRef {
            controller: seat,
            id: host.id,
        };
        result.extend(
            game.permanent_actions(source)
                .into_iter()
                .map(|action| PlannedPlay {
                    card,
                    action: PriorityPlay::PermanentAbility { source, action },
                }),
        );
    }
    for (i, card) in p.hand.iter().enumerate() {
        for (ability, a) in card.hand_searches.iter().enumerate() {
            if game.tutor_has_use(seat, i, crate::game::hand_search::TutorAbility::Hand(*a))
                && let Some(id) = card.game_id
            {
                result.push(PlannedPlay {
                    action: PriorityPlay::HandSearch { index: i, ability },
                    card: id,
                });
            }
        }
        if let Some(action) = super::deferral_action(game, seat, i, card)
            && let Some(id) = card.game_id
        {
            result.push(PlannedPlay { action, card: id });
        }
    }
    if let Some(source) = game.sacrifice_tutor_play(seat)
        && let Some(card) = p
            .battlefield
            .iter()
            .find(|b| b.id == source)
            .and_then(|b| b.card.game_id)
    {
        result.push(PlannedPlay {
            card,
            action: PriorityPlay::SacrificeTutor(source),
        });
    }
    if let Some(source) = game.preferred_graveyard_text_discard(seat)
        && let Some(card) = p
            .battlefield
            .iter()
            .find(|b| b.id == source)
            .and_then(|b| b.card.game_id)
    {
        result.push(PlannedPlay {
            card,
            action: PriorityPlay::DiscardForGraveyardText(source),
        });
    }
    if let Some((source, creature)) = game.sacrifice_land_search_play(seat)
        && let Some(card) = p
            .battlefield
            .iter()
            .find(|b| b.id == source)
            .and_then(|b| b.card.game_id)
    {
        result.push(PlannedPlay {
            card,
            action: PriorityPlay::SacrificeForLand { source, creature },
        });
    }
    for (card, source, victim) in game.sacrifice_scry_plays(seat) {
        result.push(PlannedPlay {
            card,
            action: PriorityPlay::SacrificeForScry { source, victim },
        });
    }
    for (card, source, creature, target) in game.sacrifice_damage_plays(seat) {
        result.push(PlannedPlay {
            card,
            action: PriorityPlay::SacrificeForDamage {
                source,
                creature,
                target,
            },
        });
    }
    for (source, x, target) in game.damage_x_plays(seat) {
        if let Some(card) = p
            .battlefield
            .iter()
            .find(|b| b.id == source)
            .and_then(|b| b.card.game_id)
        {
            result.push(PlannedPlay {
                action: PriorityPlay::DamageX { source, x, target },
                card,
            });
        }
    }
    if game.pending_combat_damage()
        && p.battlefield.iter().any(|b| b.card.self_pump.is_some())
        && let Some(PriorityPlay::PumpSelf(source)) = game.declared_combat_trick(seat)
        && let Some(card) = p
            .battlefield
            .iter()
            .find(|b| b.id == source)
            .and_then(|b| b.card.game_id)
    {
        result.push(PlannedPlay {
            action: PriorityPlay::PumpSelf(source),
            card,
        });
    }
    if let Some((action, card)) = game.discard_counter_response(seat, true) {
        result.push(PlannedPlay { action, card });
    }
    for (source, card, target) in game.counter_damage_plays(seat) {
        result.push(PlannedPlay {
            action: PriorityPlay::CounterDamage { source, target },
            card,
        });
    }
    for (source, target) in game.tap_damage_plays(seat) {
        if let Some(card) = p
            .battlefield
            .iter()
            .find(|b| b.id == source)
            .and_then(|b| b.card.game_id)
        {
            result.push(PlannedPlay {
                action: PriorityPlay::TapDamage { source, target },
                card,
            });
        }
    }
    for (source, target) in game.player_ability_plays(seat) {
        if let Some(card) = p
            .battlefield
            .iter()
            .find(|b| b.id == source)
            .and_then(|b| b.card.game_id)
        {
            result.push(PlannedPlay {
                action: PriorityPlay::TargetPlayer { source, target },
                card,
            });
        }
    }
    for (source, target, x) in game.variable_mill_plays(seat) {
        if let Some(card) = p
            .battlefield
            .iter()
            .find(|b| b.id == source)
            .and_then(|b| b.card.game_id)
        {
            result.push(PlannedPlay {
                action: PriorityPlay::TargetPlayerWithX { source, target, x },
                card,
            });
        }
    }
    for play in game.recovery_plays(seat) {
        if let Some(card) = p
            .battlefield
            .iter()
            .find(|b| b.id == play.source)
            .and_then(|b| b.card.game_id)
        {
            result.push(PlannedPlay {
                action: PriorityPlay::RecoverGraveyardCard(play),
                card,
            });
        }
    }
    for (id, host, _) in game.graveyard_ability_plays(seat, false) {
        if let Some(card) = host.game_id {
            result.push(PlannedPlay {
                action: PriorityPlay::GraveyardAbility(id),
                card,
            });
        }
    }
    for (source, discard) in game.discard_copy_plays(seat) {
        if let Some(card) = game.permanent_by_ref(source).and_then(|b| b.card.game_id) {
            result.push(PlannedPlay {
                action: PriorityPlay::DiscardToCopy(source, discard),
                card,
            });
        }
    }
    for action in game.tap_creature_plays(seat) {
        if let Some(card) = game
            .permanent_by_ref(action.source)
            .and_then(|b| b.card.game_id)
        {
            result.push(PlannedPlay {
                action: PriorityPlay::TapCreatures(action),
                card,
            });
        }
    }
    for action in game.artifact_control_plays(seat) {
        if let Some(card) = game
            .permanent_by_ref(action.source)
            .and_then(|b| b.card.game_id)
        {
            result.push(PlannedPlay {
                card,
                action: PriorityPlay::ArtifactControl(action),
            });
        }
    }
    for source in game.animation_plays(seat) {
        if let Some(card) = game.permanent_by_ref(source).and_then(|b| b.card.game_id) {
            result.push(PlannedPlay {
                action: PriorityPlay::Animate(source),
                card,
            });
        }
    }
    for (source, payment) in game.turn_up_plays(seat) {
        if !game.waits_to_turn_face_up(seat, source)
            && let Some(card) = p
                .battlefield
                .iter()
                .find(|b| b.id == source)
                .and_then(|b| b.card.game_id)
        {
            result.push(PlannedPlay {
                action: PriorityPlay::TurnFaceUp { source, payment },
                card,
            });
        }
    }
    for (source, target) in game.equip_plays(seat) {
        if let Some(card) = p
            .battlefield
            .iter()
            .find(|b| b.id == source)
            .and_then(|b| b.card.game_id)
        {
            result.push(PlannedPlay {
                action: PriorityPlay::Equip { source, target },
                card,
            });
        }
    }
    for (source, target) in game.scavenge_plays(seat) {
        if let Some(card) = p
            .graveyard
            .iter()
            .find(|c| c.graveyard_id == Some(source))
            .and_then(|c| c.game_id)
        {
            result.push(PlannedPlay {
                action: PriorityPlay::Scavenge { source, target },
                card,
            });
        }
    }
    for (play, _) in game.redirection_plays(seat) {
        if let Some(card) = p
            .battlefield
            .iter()
            .find(|b| b.id == play.source.id)
            .and_then(|b| b.card.game_id)
        {
            result.push(PlannedPlay {
                action: PriorityPlay::RedirectDamage(play),
                card,
            });
        }
    }
    for (host, target) in game.retaliation_plays(seat) {
        if let Some(card) = game.permanent_by_ref(host).and_then(|b| b.card.game_id) {
            result.push(PlannedPlay {
                action: PriorityPlay::Retaliation(host, target),
                card,
            });
        }
    }
    if let Some(id) = game.preferred_hand_entry(seat, &[])
        && let Some(card) = p
            .battlefield
            .iter()
            .find(|b| b.id == id)
            .and_then(|b| b.card.game_id)
    {
        result.push(PlannedPlay {
            action: PriorityPlay::HandEntry(id),
            card,
        });
    }
    if let Some(action) = game.next_room_action(seat) {
        let id = match action {
            crate::game::rooms::Action::Unlock { room, .. } => room,
            crate::game::rooms::Action::Key { source, .. } => source,
        };
        if let Some(card) = p
            .battlefield
            .iter()
            .find(|b| b.id == id)
            .and_then(|b| b.card.game_id)
        {
            result.push(PlannedPlay {
                action: PriorityPlay::Room(action),
                card,
            });
        }
    }
    for play in game.board_plays(seat) {
        if let Some(card) = game
            .permanent_by_ref(play.source)
            .and_then(|b| b.card.game_id)
        {
            result.push(PlannedPlay {
                action: PriorityPlay::BoardAbility(play),
                card,
            });
        }
    }
    for source in game.outlast_plays(seat) {
        if let Some(card) = p
            .battlefield
            .iter()
            .find(|b| b.id == source)
            .and_then(|b| b.card.game_id)
        {
            result.push(PlannedPlay {
                action: PriorityPlay::Outlast(source),
                card,
            });
        }
    }
    for source in game.spell_return_plays(seat) {
        if let Some(card) = p
            .battlefield
            .iter()
            .find(|b| b.id == source)
            .and_then(|b| b.card.game_id)
        {
            result.push(PlannedPlay {
                action: PriorityPlay::ReturnNextSpell(source),
                card,
            });
        }
    }
    for (source, victim) in game.sacrifice_counter_plays(seat) {
        if let Some(card) = p
            .battlefield
            .iter()
            .find(|b| b.id == source)
            .and_then(|b| b.card.game_id)
        {
            result.push(PlannedPlay {
                action: PriorityPlay::SacrificeCounters { source, victim },
                card,
            });
        }
    }
    for (source, x) in game.monstrosity_plays(seat) {
        if let Some(card) = p
            .battlefield
            .iter()
            .find(|b| b.id == source)
            .and_then(|b| b.card.game_id)
        {
            result.push(PlannedPlay {
                action: PriorityPlay::Monstrosity { source, x },
                card,
            });
        }
    }
    for (card, play) in game.loyalty_plays(seat) {
        result.push(PlannedPlay {
            action: PriorityPlay::Loyalty(play),
            card,
        });
    }
    for (card, play) in game.graveyard_exile_plays(seat) {
        result.push(PlannedPlay {
            action: PriorityPlay::ExileGraveyardCard(play),
            card,
        });
    }
    for source in game.legal_library_mana(seat) {
        if let Some(card) = p
            .battlefield
            .iter()
            .find(|b| b.id == source)
            .and_then(|b| b.card.game_id)
        {
            result.push(PlannedPlay {
                action: PriorityPlay::LibraryMana(source),
                card,
            });
        }
    }
    for body in &p.battlefield {
        let Some(id) = body.card.game_id else {
            continue;
        };
        if let Some(cards) = body
            .card
            .graveyard_pump
            .and_then(|rule| rule.cost.payment(&p.graveyard))
        {
            result.push(PlannedPlay {
                action: PriorityPlay::GraveyardPump {
                    source: body.id,
                    cards,
                },
                card: id,
            });
        }
        if body.card.discard_pump.is_some() {
            for discard in 0..p.hand.len() {
                result.push(PlannedPlay {
                    action: PriorityPlay::DiscardPump {
                        source: body.id,
                        discard,
                    },
                    card: id,
                });
            }
        }
    }
    result
}

pub(super) fn apply_in_simulator(
    game: &mut Game,
    seat: Seat,
    action: PriorityPlay,
) -> Result<(), &'static str> {
    if let PriorityPlay::LandFace {
        origin,
        face: CardFace::Back,
    } = action
    {
        if seat != game.active {
            return Err("only the active player may play a land");
        }
        game.opponent_priority_action(seat, "Opponent acted");
        return game.preview_land_play(origin, CardFace::Back);
    }
    apply(game, seat, action)
}

pub(crate) fn apply(game: &mut Game, seat: Seat, action: PriorityPlay) -> Result<(), &'static str> {
    game.opponent_priority_action(seat, "Opponent acted");
    match action {
        PriorityPlay::Land(index) => game.play_land_for(seat, LandOrigin::Hand(index), None),
        PriorityPlay::GraveyardLand { owner, id } => game.play_land_for(
            seat,
            LandOrigin::Graveyard {
                owner,
                id,
                grant: None,
            },
            None,
        ),
        PriorityPlay::ExileLand(play) => game.play_land_for(seat, LandOrigin::Exile(play), None),
        PriorityPlay::LandFace { origin, face } => game.play_land_for(seat, origin, Some(face)),
        PriorityPlay::SearchForLand {
            source,
            sacrifice,
            find,
        } => game.cast_with_land_search_plan(seat, source, sacrifice, find),
        PriorityPlay::PermanentAbility { source, action } => {
            if source.controller != seat {
                return Err("ability is controlled by another player");
            }
            game.activate_permanent_ability(source, action)
        }
        PriorityPlay::RedirectDamage(play) if play.source.controller == seat => {
            game.apply_redirection_play(play)
        }
        PriorityPlay::RedirectDamage(_) => Err("another player controls the redirection ability"),
        PriorityPlay::Retaliation(host, target) if host.controller == seat => {
            game.activate_retaliation(host, target)
        }
        PriorityPlay::Retaliation(_, _) => Err("another player controls the destruction ability"),
        PriorityPlay::Loyalty(play) => {
            let card = &game
                .player(seat)
                .battlefield
                .iter()
                .find(|b| b.id == play.source)
                .ok_or("missing planeswalker")?
                .card;
            let ability = card
                .loyalty_abilities
                .get(play.ability)
                .ok_or("missing loyalty ability")?;
            let key = crate::game::runaway::Activation {
                card: card.name,
                description: ability.description,
            };
            if game.prevent_runaway_activation(seat, key) {
                return Err("AI activation limit reached");
            }
            game.activate_loyalty(seat, play)?;
            game.note_ai_activation(seat, key);
            Ok(())
        }
        PriorityPlay::Room(action) => game.play_room_action(seat, action),
        PriorityPlay::BoardAbility(play) if play.source.controller == seat => {
            game.activate_board_ability_for_ai(play)
        }
        PriorityPlay::BoardAbility(_) => Err("another player controls the group ability"),
        PriorityPlay::Outlast(source) => game.activate_outlast(seat, source),
        PriorityPlay::ReturnNextSpell(source) => game.activate_spell_return(seat, source),
        PriorityPlay::SacrificeForScry { source, victim } => {
            game.ai_sacrifice_for_scry(seat, source, victim)
        }
        PriorityPlay::SacrificeCounters { source, victim } => {
            game.activate_sacrifice_counters(seat, source, victim)
        }
        PriorityPlay::Monstrosity { source, x } => game.activate_monstrosity(seat, source, x),
        PriorityPlay::HandSearch { index, ability } => {
            game.activate_hand_search(seat, index, ability)
        }
        PriorityPlay::Channel { index, target } => game.activate_channel(seat, index, target),
        PriorityPlay::Ninjutsu { source, attacker } => {
            game.activate_ninjutsu(seat, source, attacker)
        }
        PriorityPlay::Bloodrush { index, target } => game.activate_bloodrush(seat, index, target),
        PriorityPlay::Reinforce { index, target, x } => game.activate_zone_counters(
            seat,
            crate::game::zone_counter::Source::Reinforce(index),
            target,
            x,
        ),
        PriorityPlay::TargetPlayer { source, target } => {
            game.activate_player_ability(seat, source, target)
        }
        PriorityPlay::TargetPlayerWithX { source, target, x } => {
            game.activate_player_ability_with_x(seat, source, target, x)
        }
        PriorityPlay::RecoverGraveyardCard(play) => game.activate_graveyard_recovery(seat, play),
        PriorityPlay::HandEntry(id) => {
            game.activate_entry_in_window(seat, id, game.entry_window(seat, &[]), None)
        }
        PriorityPlay::GraveyardAbility(id) => game.activate_graveyard_ability(seat, id),
        PriorityPlay::PumpSelf(source) => game.activate_self_pump(seat, source),
        PriorityPlay::DiscardForGraveyardText(source) => {
            game.activate_graveyard_text_discard(seat, source)
        }
        PriorityPlay::GraveyardPump { source, cards } => {
            game.activate_graveyard_pump(seat, source, &cards)
        }
        PriorityPlay::DiscardCounter {
            source,
            target,
            discard,
        } => game.activate_discard_counter(seat, source, target, discard),
        PriorityPlay::CounterDamage { source, target } => {
            game.ai_counter_damage(seat, source, target)
        }
        PriorityPlay::TapDamage { source, target } => game.activate_damage(seat, source, target),
        PriorityPlay::CreateTokens(source) => game.activate_tokens(seat, source),
        PriorityPlay::DiscardToCopy(src, i) => game.activate_discard_to_copy(src, i),
        PriorityPlay::TapCreatures(action) => game.activate_tapping_creatures(&action),
        PriorityPlay::ArtifactControl(play) => game.activate_artifact_control(play),
        PriorityPlay::Animate(source) => game.activate_animation(source),
        PriorityPlay::Blitz { source, origin, x } => game.cast_from_with_mana(
            seat,
            source,
            Target::None,
            x,
            crate::game::SpellMana::Blitz(origin),
        ),
        PriorityPlay::Mutate { source, target } => game.cast_from_with_mana(
            seat,
            source,
            target.target(),
            0,
            crate::game::SpellMana::Mutate,
        ),
        PriorityPlay::Evoke { source, exile } => game.cast_from_with_mana(
            seat,
            source,
            Target::None,
            0,
            crate::game::SpellMana::Evoke(exile),
        ),
        PriorityPlay::CastWithAdditional {
            source,
            target,
            option,
        } => game.cast_additional_for_ai(seat, source, target, option),
        PriorityPlay::CastAlternative {
            source,
            target,
            cost,
        } => game.cast_alternative_for_ai(seat, source, target, cost),
        PriorityPlay::Adventure { source, target, x } => {
            game.cast_adventure(seat, source, target, x, crate::game::SpellMana::Printed)
        }
        PriorityPlay::Omen { source, target, x } => {
            game.cast_omen(seat, source, target, x, crate::game::SpellMana::Printed)
        }
        PriorityPlay::ModalBack { source, target, x } => {
            game.cast_modal_back(seat, source, target, x, crate::game::SpellMana::Printed)
        }
        PriorityPlay::SplitSpell {
            source,
            half,
            target,
            x,
        } => game.cast_split_spell(seat, source, half, target, x, crate::game::SpellMana::Auto),
        PriorityPlay::Warp { source, x } => {
            game.cast_from_with_mana(seat, source, Target::None, x, crate::game::SpellMana::Warp)
        }
        PriorityPlay::Dash(source) => {
            game.cast_from_with_mana(seat, source, Target::None, 0, crate::game::SpellMana::Dash)
        }
        PriorityPlay::CastMorph(source) => game.cast_morph(seat, source),
        PriorityPlay::TurnFaceUp { source, payment } => {
            game.turn_face_up_paying(seat, source, &payment)
        }
        PriorityPlay::Forecast { index, tapped } => game.activate_forecast(seat, index, &tapped),
        PriorityPlay::SacrificeTutor(source) => game.activate_sacrifice_tutor(seat, source),
        PriorityPlay::SacrificeForLand { source, creature } => {
            game.activate_sacrifice_land_search(seat, source, creature)
        }
        PriorityPlay::SacrificeForDamage {
            source,
            creature,
            target,
        } => game.sacrifice_for_damage(seat, source, creature, target),
        PriorityPlay::DamageX { source, x, target } => {
            game.activate_damage_x(seat, source, x, target)
        }
        PriorityPlay::Equip { source, target } => game.equip_for(seat, source, target),
        PriorityPlay::Scavenge { source, target } => game.activate_zone_counters(
            seat,
            crate::game::zone_counter::Source::Scavenge(source),
            target,
            0,
        ),
        PriorityPlay::Defer(index) => game.defer_card(seat, index),
        PriorityPlay::Suspend(index) => game.suspend(seat, index),
        PriorityPlay::ExileGraveyardCard(play) => game.activate_graveyard_exile(seat, play),
        PriorityPlay::ManaLoop(play) => game.apply_mana_loop(seat, play),
        PriorityPlay::LibraryMana(source) => game.activate_library_mana(seat, source),
        PriorityPlay::FetchLand(source) => game.activate_basic_land_search(seat, source),
        PriorityPlay::Modal(source, choices) | PriorityPlay::TargetClauses(source, choices) => {
            game.cast_ai_announced(seat, source, &choices)
        }
        PriorityPlay::AssemblyCast(cast) => game.cast_assembly_fallback(seat, cast),
        PriorityPlay::Cast(source, target) if game.seats().len() > 2 => {
            game.cast_with_priority(seat, source, target, game.ai_x_for(seat, source, target))
        }
        PriorityPlay::Cast(source, target) if game.active == seat => {
            game.try_ai_cast(source, |_| target)
        }
        PriorityPlay::Cast(source, target)
            if game.phase == crate::game::Phase::Upkeep
                && source.card_in(game, seat).is_some_and(|c| {
                    matches!(
                        c.spell.first(),
                        Some(crate::game::Effect::PreventCasting { .. })
                    )
                }) =>
        {
            game.cast_upkeep_restriction(seat, source, target)
        }
        PriorityPlay::Cast(source, target) => {
            game.cast_with_priority(seat, source, target, game.ai_x_for(seat, source, target))
        }
        PriorityPlay::DiscardPump { source, discard } => {
            game.activate_discard_pump(seat, source, discard, crate::mana::Color::Green)
        }
    }
}

fn score_after_priority(game: &Game, seat: Seat) -> PositionScore {
    if game.pending_combat_damage() && game.outcome == Outcome::InProgress {
        let mut after = game.simulation_copy(crate::game::SimulationKind::Standard, true);
        if after.pass_blocker_priority().is_ok() {
            return game_position(&after, seat);
        }
    }
    game_position(game, seat)
}
/// Score a particular candidate, including subsequent decisions at the picker's normal search depth.
pub fn evaluate_simulation_candidate(
    game: &Game,
    seat: Seat,
    play: &PlannedPlay,
) -> Option<PositionScore> {
    score_candidate(game, seat, play, PICKER_DEPTH, &mut 0).map(|(score, _)| score)
}
const PICKER_DEPTH: usize = 3;

fn score_candidate(
    game: &Game,
    seat: Seat,
    play: &PlannedPlay,
    depth: usize,
    simulations: &mut usize,
) -> Option<(PositionScore, Vec<PlannedPlay>)> {
    *simulations += 1;
    let after = play.simulate(game, seat).ok()?;
    Some(if depth > 0 && after.outcome == Outcome::InProgress {
        best_sequence(&after, seat, depth - 1, simulations)
    } else {
        (score_after_priority(&after, seat), Vec::new())
    })
}

fn best_sequence(
    game: &Game,
    seat: Seat,
    depth: usize,
    simulations: &mut usize,
) -> (PositionScore, Vec<PlannedPlay>) {
    let original = if game.stack_size() == 0 {
        score_after_priority(game, seat)
    } else {
        game.simulate_play(true, |_| Ok(())).map_or_else(
            |_| score_after_priority(game, seat),
            |g| score_after_priority(&g, seat),
        )
    };
    let mut best = original;
    let mut decisions = Vec::new();
    for play in simulation_candidates(game, seat) {
        if crate::ai_timeout::check().is_err() {
            break;
        }
        let Some((value, tail)) = score_candidate(game, seat, &play, depth, simulations) else {
            continue;
        };
        if value.strategic > best.strategic {
            best = value;
            decisions.clear();
            decisions.push(play);
            decisions.extend(tail);
            if crate::state_evaluator::is_winning(best.strategic as i32) {
                break;
            }
        }
    }
    if best.available <= original.available {
        return (original, Vec::new());
    }
    (best, decisions)
}

/// The original SimulationController recursively considers three follow-up actions.
pub fn simulation_plan(game: &Game, seat: Seat) -> SimulationPlan {
    let mut simulations = 0;
    let (score, decisions) = if game.outcome == Outcome::InProgress
        && game
            .stack_targets()
            .next_back()
            .is_none_or(|(controller, _)| controller != seat)
        && !matches!(game.phase, Phase::Upkeep | Phase::Draw)
    {
        best_sequence(game, seat, PICKER_DEPTH, &mut simulations)
    } else {
        (game_position(game, seat), Vec::new())
    };
    SimulationPlan {
        score,
        decisions,
        simulations,
    }
}
