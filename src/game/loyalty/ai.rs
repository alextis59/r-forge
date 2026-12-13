use super::*;
use crate::game::card_identity::CardId;
impl Game<'_> {
    /// Forge's flat Monte Carlo picker reserves the last loyalty counter when choosing X.
    pub fn loyalty_x_plan(&self, seat: Seat, source: u64, ability: usize) -> Option<Play> {
        let host = self.loyalty_host(seat, source)?;
        let a = host.card.loyalty_abilities.get(ability)?;
        if a.cost == Cost::RemoveX && a.effect == Effect::ReturnNonlegendaryCreatureForX {
            return self
                .player(seat)
                .graveyard
                .iter()
                .filter_map(|card| {
                    let x = u16::try_from(card.printed_mana_value()).ok()?;
                    let visit = crate::game::cauldron::GraveyardCard {
                        owner: seat,
                        id: card.graveyard_id?,
                    };
                    (x < host.loyalty_counters && self.legal_loyalty_reanimation(seat, visit, x))
                        .then(|| {
                            (
                                crate::state_evaluator::deploy_value(card),
                                std::cmp::Reverse(x),
                                Play {
                                    source,
                                    ability,
                                    x,
                                    targets: Targets::Graveyard(visit),
                                },
                            )
                        })
                })
                .max_by_key(|&(value, x, _)| (value, x))
                .map(|(_, _, play)| play);
        }
        if a.cost == Cost::RemoveX && a.effect == Effect::SweepX {
            let x = self.loyalty_sweep_x(seat, host.loyalty_counters)?;
            return Some(Play {
                source,
                ability,
                x,
                targets: Targets::None,
            });
        }
        if a.cost != Cost::RemoveX
            || !matches!(
                a.effect,
                Effect::Damage {
                    amount: Amount::PaidX,
                    target: DamageTarget::Creature,
                    ..
                }
            )
        {
            return None;
        }
        let opponent = seat.opponent();
        let mut best = None;
        for b in &self.player(opponent).battlefield {
            let Some((_, toughness)) = b.power_toughness() else {
                continue;
            };
            let need = u32::from(toughness).saturating_sub(b.marked_damage());
            if need == 0
                || need >= u32::from(host.loyalty_counters)
                || b.keywords().indestructible
                || !b.targetable_from(seat, opponent, host.card.colors)
            {
                continue;
            }
            let value = crate::state_evaluator::creature(b)?;
            if best.is_none_or(|(score, _)| value > score) {
                best = Some((
                    value,
                    Play {
                        source,
                        ability,
                        x: need as u16,
                        targets: Targets::Permanent(PermanentRef {
                            controller: opponent,
                            id: b.id,
                        }),
                    },
                ));
            }
        }
        best.map(|(_, play)| play)
    }

    fn loyalty_sweep_x(&self, seat: Seat, loyalty: u16) -> Option<u16> {
        // Creature values only change at a lethal damage threshold. Visiting those
        // thresholds in ascending order preserves Forge's tie-break toward smaller X.
        let mut kills = std::collections::BTreeMap::<u16, [i64; 2]>::new();
        for controller in [seat, seat.opponent()] {
            for b in &self.player(controller).battlefield {
                let Some((_, toughness)) = b.power_toughness() else {
                    continue;
                };
                let need = u32::from(toughness)
                    .saturating_sub(b.marked_damage())
                    .max(1);
                if need < u32::from(loyalty) && !b.keywords().indestructible {
                    kills.entry(need as u16).or_default()[usize::from(controller != seat)] +=
                        crate::state_evaluator::creature(b)?;
                }
            }
        }
        let (mut mine, mut theirs, mut best, mut choice) = (0, 0, 0, None);
        for (x, [own, enemy]) in kills {
            mine += own;
            theirs += enemy;
            if 2 * mine <= theirs && theirs - mine > best {
                best = theirs - mine;
                choice = Some(x);
            }
        }
        choice
    }

    pub fn discovers_loyalty(&self, seat: Seat, source: u64, ability: usize) -> bool {
        self.loyalty_host(seat, source)
            .and_then(|b| b.card.loyalty_abilities.get(ability))
            .is_some_and(|a| {
                a.cost != Cost::RemoveX || self.loyalty_x_plan(seat, source, ability).is_some()
            })
    }

    /// Single-target picker; the heuristic announces both targets for a two-land untap.
    pub fn loyalty_target(&self, seat: Seat, source: u64, ability: usize) -> Option<Targets> {
        let host = self.loyalty_host(seat, source)?;
        let a = host.card.loyalty_abilities.get(ability)?;
        match a.effect {
            Effect::AnimateArtifactByManaValue => {
                Some(self.choose_artifact_to_animate(seat, host.card.colors))
            }
            Effect::BounceThenDraw { types, .. } => Some(
                self.opponents(seat)
                    .flat_map(|controller| {
                        self.player(controller)
                            .battlefield
                            .iter()
                            .filter(move |b| {
                                types.split(',').any(|ty| b.card.has_type(ty))
                                    && b.permanent_targetable_from(
                                        seat,
                                        controller,
                                        host.card.colors,
                                    )
                            })
                            .map(move |b| (controller, b))
                    })
                    .max_by_key(|(_, b)| crate::state_evaluator::sacrifice_value(b))
                    .map_or(Targets::None, |(controller, b)| {
                        Targets::Permanent(PermanentRef {
                            controller,
                            id: b.id,
                        })
                    }),
            ),
            Effect::TuckNonland(_) | Effect::ExileNonland | Effect::ExilePermanent => {
                let controller = seat.opponent();
                self.player(controller)
                    .battlefield
                    .iter()
                    .filter(|b| {
                        (a.effect == Effect::ExilePermanent || !b.card.is_land())
                            && b.permanent_targetable_from(seat, controller, host.card.colors)
                    })
                    .max_by_key(|b| crate::state_evaluator::sacrifice_value(b))
                    .map(|b| {
                        Targets::Permanent(PermanentRef {
                            controller,
                            id: b.id,
                        })
                    })
            }
            Effect::Damage {
                target: DamageTarget::Any,
                amount: Amount::Fixed(n),
                ..
            } => {
                let source = DamageSource::permanent(seat, host);
                let pending = super::super::entry_damage::Pending::any_target(seat, source, n);
                match pending.choose(self)? {
                    Target::Player(p) => Some(Targets::Player(p)),
                    Target::Creature { controller, id } => {
                        Some(Targets::Permanent(PermanentRef { controller, id }))
                    }
                    _ => None,
                }
            }
            Effect::CopyAsArtifact => self
                .player(seat)
                .battlefield
                .iter()
                .filter(|b| {
                    (b.card.has_type("Artifact") || b.card.has_type("Creature"))
                        && b.permanent_targetable_from(seat, seat, host.card.colors)
                })
                .filter(|b| !b.card.legendary)
                .max_by_key(|b| {
                    (
                        host.card.name == "Saheeli Rai" && b.card.name == "Felidar Guardian",
                        crate::state_evaluator::deploy_value(&b.card),
                    )
                })
                .map(|b| {
                    Targets::Permanent(PermanentRef {
                        controller: seat,
                        id: b.id,
                    })
                }),
            Effect::TribalPump(_)
            | Effect::ChooseCombatKeyword
            | Effect::OptionalCreatureCounter(_)
            | Effect::OptionalCombatPump { .. }
            | Effect::FlyingPump { .. } => self
                .player(seat)
                .battlefield
                .iter()
                .filter(|b| {
                    b.targetable_from(seat, seat, host.card.colors)
                        && (a.effect != Effect::ChooseCombatKeyword || b.id != source)
                })
                .max_by_key(|b| crate::state_evaluator::creature(b))
                .map(|b| {
                    Targets::Permanent(PermanentRef {
                        controller: seat,
                        id: b.id,
                    })
                }),
            Effect::TargetDraws(n) => {
                let opponent = seat.opponent();
                let target = if self.player(opponent).library.len() <= usize::from(n)
                    && !self.loss_prevented(opponent)
                    && !self
                        .player(opponent)
                        .battlefield
                        .iter()
                        .any(|b| b.card.name == "Laboratory Maniac")
                    && !self.player(opponent).protected_until_next_turn
                {
                    opponent
                } else {
                    seat
                };
                let choice = Targets::Player(target);
                self.lock_loyalty_targets(seat, host.card.colors, &a.effect, choice)
                    .map(|_| choice)
            }
            Effect::TargetMills { mill, draw } if draw > 0 => {
                let choice = |target| {
                    let targets = Targets::Player(target);
                    self.lock_loyalty_targets(seat, host.card.colors, &a.effect, targets)?;
                    Some(targets)
                };
                if self.wins_by_milling_then_drawing(seat, mill, draw)
                    && let Some(own) = choice(seat)
                {
                    return Some(own);
                }
                self.opponents(seat)
                    .chain(std::iter::once(seat))
                    .find_map(choice)
            }
            Effect::ExileFromHand
            | Effect::DividePermanentsForSacrifice
            | Effect::TargetSacrificesCreature
            | Effect::TargetMills { .. }
            | Effect::Damage {
                target: DamageTarget::PlayerOrWalker,
                ..
            } => {
                let choice = Targets::Player(seat.opponent());
                self.lock_loyalty_targets(seat, host.card.colors, &a.effect, choice)
                    .map(|_| choice)
            }
            Effect::Damage {
                target: DamageTarget::Creature,
                ..
            } if a.cost == Cost::RemoveX => self
                .loyalty_x_plan(seat, source, ability)
                .map(|p| p.targets),
            Effect::Damage {
                target: DamageTarget::Creature,
                ..
            } => {
                let opponent = seat.opponent();
                self.player(opponent)
                    .battlefield
                    .iter()
                    .filter(|b| b.targetable_from(seat, opponent, host.card.colors))
                    .max_by_key(|b| crate::state_evaluator::creature(b))
                    .map(|b| {
                        Targets::Permanent(PermanentRef {
                            controller: opponent,
                            id: b.id,
                        })
                    })
            }
            _ => None,
        }
    }

    pub fn loyalty_activation_problem(
        &self,
        seat: Seat,
        source: u64,
        ability: usize,
    ) -> Option<&'static str> {
        let host = self.loyalty_host(seat, source)?;
        let a = host.card.loyalty_abilities.get(ability)?;
        if matches!(a.cost, Cost::Remove(n) if n > host.loyalty_counters) {
            return Some("cost-unpayable");
        }
        if matches!(a.cost, Cost::Add(n) if n>0) {
            return None;
        }
        match a.effect {
            Effect::RestartGame => {
                let source = Visit::of(host)?;
                let value: u64 = self
                    .loyalty_exiles
                    .iter()
                    .filter(|(visit, _, _)| *visit == source)
                    .filter_map(|&(_, owner, id)| {
                        self.player(owner)
                            .exile
                            .iter()
                            .find(|c| c.exile_id == Some(id))
                    })
                    .filter(|card| card.is_permanent_card() && !card.has_type("Aura"))
                    .map(|card| u64::from(card.printed_mana_value()) + 1)
                    .sum();
                (value <= 20 && crate::duel::next_combat_danger(self, seat) < 2)
                    .then_some("restart offers no advantage")
            }
            Effect::ReturnSilverCard
                if !self
                    .player(seat)
                    .exile
                    .iter()
                    .any(|c| c.silver_counters > 0) =>
            {
                Some("nothing-to-affect")
            }
            Effect::RecoverOwnedArtifact if self.best_owned_artifact(seat).is_none() => {
                Some("nothing-to-affect")
            }
            Effect::DistributeCounters(rule) if !rule.has_target(self, seat, host.card.colors) => {
                Some("no-valid-targets")
            }
            Effect::SacrificeArtifactToReturn
                if !self
                    .player(seat)
                    .battlefield
                    .iter()
                    .any(|b| b.card.has_type("Artifact"))
                    && !self
                        .player(seat)
                        .graveyard
                        .iter()
                        .any(|c| c.has_type("Artifact")) =>
            {
                Some("nothing-to-affect")
            }
            Effect::TeamCountersAndVigilance(_) | Effect::TeamCountersAndOtherWalkers(_)
                if !self
                    .player(seat)
                    .battlefield
                    .iter()
                    .any(|b| b.power_toughness().is_some()) =>
            {
                Some("nothing-to-affect")
            }
            Effect::DeployCreature(tribe) if self.best_tribal_hand_card(seat, tribe).is_none() => {
                Some("nothing-to-affect")
            }
            Effect::Damage {
                target: DamageTarget::Creature,
                ..
            } if !self.players.iter().enumerate().any(|(i, p)| {
                p.battlefield.iter().any(|b| {
                    b.targetable_from(
                        seat,
                        if i == 0 { Seat::One } else { Seat::Two },
                        host.card.colors,
                    )
                })
            }) =>
            {
                Some("no-valid-targets")
            }
            _ => None,
        }
    }

    pub fn loyalty_plays(&self, seat: Seat) -> Vec<(CardId, Play)> {
        let p = self.player(seat);
        if !p.seen_loyalty
            || self.active != seat
            || !self.main_with_priority()
            || self.outcome != Outcome::InProgress
        {
            return Vec::new();
        }
        let mut plays = Vec::new();
        for host in &p.battlefield {
            let Some(card) = host.card.game_id else {
                continue;
            };
            if !host.has_loyalty_activation(self.turn) {
                continue;
            }
            for (ability, a) in host.card.loyalty_abilities.iter().enumerate() {
                if self.prevent_runaway_activation(
                    seat,
                    super::super::runaway::Activation {
                        card: host.card.name,
                        description: a.description,
                    },
                ) {
                    continue;
                }
                let source = host.id;
                if matches!(a.cost,Cost::Remove(n) if n>host.loyalty_counters) {
                    continue;
                }
                if a.cost == Cost::RemoveX {
                    if let Some(play) = self.loyalty_x_plan(seat, source, ability) {
                        plays.push((card, play));
                    }
                    continue;
                }
                if self
                    .loyalty_activation_problem(seat, source, ability)
                    .is_some()
                {
                    continue;
                }
                if matches!(a.effect, Effect::DistributeCounters(_)) {
                    plays.extend(
                        self.divided_loyalty_plays(seat, source, ability)
                            .into_iter()
                            .map(|play| (card, play)),
                    );
                    continue;
                }
                let targets = match a.effect {
                    Effect::RestartGame
                    | Effect::LookForCard { .. }
                    | Effect::RevealCreatureOrWalker
                    | Effect::OpponentDividesTopTwo
                    | Effect::AddMana { .. }
                    | Effect::DrawThenUntapAtEnd { .. }
                    | Effect::GainDrawDeploy { .. }
                    | Effect::ExileCastOrDamage(_)
                    | Effect::ReturnSilverCard
                    | Effect::RecoverOwnedArtifact => Targets::None,
                    Effect::AnimateArtifactByManaValue => {
                        self.choose_artifact_to_animate(seat, host.card.colors)
                    }
                    Effect::Emblem {
                        name,
                        creatures,
                        stackable,
                        ..
                    } => {
                        if !stackable && p.command_zone.iter().any(|c| c.name == name)
                            || p.battlefield
                                .iter()
                                .filter(|b| b.power_toughness().is_some())
                                .count()
                                < usize::from(creatures)
                        {
                            continue;
                        }
                        Targets::None
                    }
                    Effect::SacrificeArtifactToReturn => {
                        if !p.battlefield.iter().any(|b| b.card.has_type("Artifact")) {
                            continue;
                        }
                        let Some(id) = p
                            .graveyard
                            .iter()
                            .filter(|c| c.has_type("Artifact"))
                            .max_by_key(|c| crate::state_evaluator::deploy_value(c))
                            .and_then(|c| c.graveyard_id)
                        else {
                            continue;
                        };
                        Targets::Graveyard(super::super::cauldron::GraveyardCard {
                            owner: seat,
                            id,
                        })
                    }
                    Effect::EachDiscardsOne
                    | Effect::DiscardUpToAndDraw(_)
                    | Effect::Animate { .. }
                    | Effect::SacrificeForDrain { .. }
                    | Effect::DeployCreature(_) => Targets::None,
                    Effect::Tokens(_)
                    | Effect::TemporaryTokens(_)
                    | Effect::Roll(_)
                    | Effect::DiscardAndDraw => Targets::None,
                    Effect::ProtectArtifactsAndWalkersThenDestroyNonlands
                    | Effect::DiscountSpellsAndGainLife { .. }
                    | Effect::DrawThenDiscard { .. }
                    | Effect::GainLife(_)
                    | Effect::Draw(_)
                    | Effect::DrawThenWinIfLibraryEmpty(_)
                    | Effect::EachDraws(_)
                    | Effect::TeamCountersAndVigilance(_)
                    | Effect::TeamCountersAndOtherWalkers(_)
                    | Effect::LifelinkUntilNextTurn { .. } => Targets::None,
                    Effect::SorceriesHaveFlash => Targets::None,
                    Effect::OptionalCreatureCounter(_)
                    | Effect::OptionalCombatPump { .. }
                    | Effect::ChooseCombatKeyword => self
                        .loyalty_target(seat, source, ability)
                        .unwrap_or(Targets::None),
                    Effect::Overrun { .. }
                        if p.battlefield.iter().any(|b| b.power_toughness().is_some()) =>
                    {
                        Targets::None
                    }
                    Effect::UntapTwoLands => {
                        let mut lands: Vec<_> = p
                            .battlefield
                            .iter()
                            .filter(|b| {
                                b.card.is_land()
                                    && b.permanent_targetable_from(seat, seat, host.card.colors)
                            })
                            .collect();
                        lands.sort_by_key(|b| !b.tapped);
                        if lands.len() < 2 {
                            continue;
                        }
                        Targets::TwoLands(
                            PermanentRef {
                                controller: seat,
                                id: lands[0].id,
                            },
                            PermanentRef {
                                controller: seat,
                                id: lands[1].id,
                            },
                        )
                    }
                    _ => {
                        let Some(target) = self.loyalty_target(seat, source, ability) else {
                            continue;
                        };
                        target
                    }
                };
                plays.push((
                    card,
                    Play {
                        source,
                        ability,
                        targets,
                        x: 0,
                    },
                ));
            }
        }
        plays
    }
}

impl Game<'_> {
    pub(crate) fn preferred_loyalty(&self, seat: Seat) -> Option<Play> {
        if !self.player(seat).seen_loyalty || self.active != seat || !self.main_with_priority() {
            return None;
        }
        let sweeps = self.player(seat).battlefield.iter().filter_map(|host| {
            let ability = host
                .card
                .loyalty_abilities
                .iter()
                .position(|a| a.effect == Effect::ExileColoredUpToX)?;
            let x = self.preferred_color_exile_x(seat, host)?;
            let play = Play {
                source: host.id,
                ability,
                x,
                targets: Targets::None,
            };
            self.can_activate_loyalty(seat, play).then_some(play)
        });
        self.loyalty_plays(seat)
            .into_iter()
            .map(|(_, play)| play)
            .chain(sweeps)
            .max_by_key(|play| {
                let host = self.loyalty_host(seat, play.source).unwrap();
                let a = &host.card.loyalty_abilities[play.ability];
                match (&a.effect, play.targets) {
                    (Effect::Damage { amount, splash, .. }, Targets::Player(target)) => {
                        let n = match *amount {
                            Amount::Fixed(n) => n,
                            Amount::PaidX => play.x,
                        };
                        if i32::from(n) >= self.player(target).life {
                            1000
                        } else if *splash > 0 {
                            150
                        } else {
                            10
                        }
                    }
                    (Effect::Damage { .. }, Targets::Permanent(_)) => 130,
                    (Effect::EachDiscardsOne, _) => {
                        if self.player(seat.opponent()).hand.is_empty()
                            && !self.player(seat).hand.is_empty()
                        {
                            1
                        } else {
                            25
                        }
                    }
                    (Effect::TargetSacrificesCreature, Targets::Player(p)) => {
                        if self
                            .player(p)
                            .battlefield
                            .iter()
                            .any(|b| b.card.has_type("Creature"))
                        {
                            100
                        } else {
                            0
                        }
                    }
                    (Effect::DividePermanentsForSacrifice, Targets::Player(p)) => {
                        if self.player(p).battlefield.len() > 2 {
                            130
                        } else {
                            0
                        }
                    }
                    (
                        Effect::ExileCastOrDamage(damage) | Effect::ScryAndDamage { damage, .. },
                        _,
                    ) => {
                        if i32::from(*damage) >= self.player(seat.opponent()).life {
                            1000
                        } else {
                            20
                        }
                    }
                    (Effect::AddMana { mask, amount }, _) => {
                        if self.loyalty_mana_enables_spell(seat, *mask, *amount) {
                            70
                        } else {
                            1
                        }
                    }
                    (Effect::CopyAsArtifact, Targets::Permanent(r)) => {
                        let target = self.permanent_by_ref(r).unwrap();
                        if host.card.name == "Saheeli Rai" && target.card.name == "Felidar Guardian"
                        {
                            200
                        } else if target.card.entry_triggers().next().is_some()
                            || self.phase == crate::game::Phase::Main1
                                && target.power_toughness().is_some_and(|(p, _)| p > 0)
                        {
                            65
                        } else {
                            5
                        }
                    }
                    (Effect::FindDifferentArtifacts(_), _) => {
                        if self
                            .player(seat)
                            .library
                            .iter()
                            .any(|c| c.has_type("Artifact"))
                        {
                            130
                        } else {
                            0
                        }
                    }
                    (Effect::Overrun { .. }, _)
                        if self.phase == crate::game::Phase::Main1
                            && self
                                .player(seat)
                                .battlefield
                                .iter()
                                .filter(|b| {
                                    b.power_toughness().is_some()
                                        && !b.tapped
                                        && (!b.summoning_sick || b.has_haste())
                                })
                                .count()
                                >= 2 =>
                    {
                        120
                    }
                    (Effect::Tokens(_) | Effect::TemporaryTokens(_) | Effect::Roll(_), _) => 60,
                    (Effect::DeployCreature(_), _) => 100,
                    (
                        Effect::TeamCountersAndVigilance(_)
                        | Effect::TeamCountersAndOtherWalkers(_),
                        _,
                    ) => 90,
                    (Effect::OptionalCreatureCounter(_), Targets::Permanent(_)) => 85,
                    (
                        Effect::OptionalCombatPump { .. } | Effect::ChooseCombatKeyword,
                        Targets::Permanent(_),
                    ) => 90,
                    (Effect::OptionalCombatPump { .. } | Effect::ChooseCombatKeyword, _) => 15,
                    (Effect::OptionalCreatureCounter(_) | Effect::GainLife(_), _) => 15,
                    (Effect::TribalPump(_) | Effect::FlyingPump { .. }, _) => 90,
                    (Effect::Emblem { .. }, _) => 140,
                    (Effect::LifelinkUntilNextTurn { .. }, _) => {
                        if self
                            .player(seat)
                            .battlefield
                            .iter()
                            .any(|b| b.power_toughness().is_some())
                        {
                            85
                        } else {
                            15
                        }
                    }
                    (Effect::Animate { rule, .. }, _) => {
                        if self.animation_wasted(seat, host, rule) {
                            5
                        } else {
                            80
                        }
                    }
                    (Effect::AnimateArtifactByManaValue, Targets::Permanent(target)) => {
                        if self.allied(seat, target.controller) {
                            40
                        } else {
                            110
                        }
                    }
                    (Effect::AnimateArtifactByManaValue, _) => 15,
                    (Effect::SacrificeArtifactToReturn, Targets::Graveyard(target)) => {
                        let p = self.player(seat);
                        let value = p
                            .graveyard
                            .iter()
                            .find(|c| c.graveyard_id == Some(target.id))
                            .map_or(0, crate::state_evaluator::deploy_value);
                        let cost = crate::state_evaluator::choose_fodder(
                            p.battlefield.iter().filter(|b| b.card.has_type("Artifact")),
                        )
                        .map_or(0, crate::state_evaluator::sacrifice_value);
                        if value > cost { 95 } else { 5 }
                    }
                    (Effect::DiscardUpToAndDraw(_), _) => 30,
                    (Effect::BounceThenDraw { draw, .. }, targets) => {
                        if self.player(seat).library.len() < usize::from(*draw)
                            && !self.loss_prevented(seat)
                        {
                            0
                        } else if matches!(targets, Targets::Permanent(_)) {
                            100
                        } else {
                            30
                        }
                    }
                    (Effect::SorceriesHaveFlash, _) => 40,
                    (
                        Effect::Draw(n)
                        | Effect::EachDraws(n)
                        | Effect::DrawThenUntapAtEnd { draw: n, .. },
                        _,
                    ) => {
                        if self.player(seat).library.len() < usize::from(*n)
                            && !self.loss_prevented(seat)
                        {
                            0
                        } else {
                            50
                        }
                    }
                    (Effect::TargetDraws(_), Targets::Player(p)) => {
                        if p == seat {
                            60
                        } else {
                            150
                        }
                    }
                    (Effect::DrawThenWinIfLibraryEmpty(n), _) => {
                        let remaining = self.player(seat).library.len();
                        if remaining <= usize::from(*n) && !self.win_prevented(seat) {
                            1000
                        } else if remaining < usize::from(*n) && !self.loss_prevented(seat) {
                            0
                        } else {
                            80
                        }
                    }
                    (Effect::TargetMills { mill, draw }, Targets::Player(p)) => {
                        if p == seat && self.wins_by_milling_then_drawing(seat, *mill, *draw) {
                            1000
                        } else if p != seat && self.player(p).library.len() <= usize::from(*mill) {
                            125
                        } else if *draw > 0 {
                            55
                        } else {
                            30
                        }
                    }
                    (Effect::DistributeCounters(rule), Targets::Divided(shares)) => {
                        let value: i64 = shares
                            .into_iter()
                            .flatten()
                            .filter_map(|(r, n)| {
                                let score =
                                    crate::state_evaluator::creature(self.permanent_by_ref(r)?)?;
                                let side = if r.controller == seat { 1 } else { -1 };
                                Some(side * i64::from(n) * score)
                            })
                            .sum();
                        // Rank allocations by the average value of the creatures receiving counters.
                        60 + (value / i64::from(rule.total) / 10).clamp(-60, 40)
                    }
                    (
                        Effect::LookForCard { .. }
                        | Effect::RevealCreatureOrWalker
                        | Effect::OpponentDividesTopTwo,
                        _,
                    ) => 50,
                    (Effect::ReturnSilverCard | Effect::RecoverOwnedArtifact, _) => 60,
                    (Effect::SacrificeForDrain { .. }, _) => 20,
                    (Effect::SweepX, _) => 130,
                    (Effect::ExileColoredUpToX, _) => 160,
                    (Effect::GainDrawDeploy { cards, .. }, _) => {
                        if self.player(seat).library.len() >= usize::from(*cards)
                            || self.loss_prevented(seat)
                        {
                            200
                        } else {
                            0
                        }
                    }
                    (Effect::RestartGame, _) => 145,
                    (Effect::TuckNonland(_) | Effect::ExileNonland | Effect::ExilePermanent, _) => {
                        100
                    }
                    (Effect::DiscardAndDraw, _) => {
                        if self.player(seat).hand.is_empty() {
                            75
                        } else {
                            30
                        }
                    }
                    (Effect::UntapTwoLands, Targets::TwoLands(a, b)) => {
                        let can_use_mana = self.player(seat).hand.iter().any(|c| !c.is_land());
                        if can_use_mana
                            && [a, b]
                                .iter()
                                .any(|&r| self.permanent_by_ref(r).is_some_and(|b| b.tapped))
                        {
                            70
                        } else {
                            30
                        }
                    }
                    _ => 0,
                }
            })
    }

    fn wins_by_milling_then_drawing(&self, seat: Seat, mill: u16, draw: u16) -> bool {
        self.player(seat).library.len() < usize::from(mill) + usize::from(draw)
            && draw > 0
            && self.can_draw(seat)
            && self.wins_empty_draw(seat)
            && !self.win_prevented(seat)
    }
}

impl Game<'_> {
    /// Keep a lethal attack aimed at the player. Otherwise assign enough attackers
    /// to remove opposing planeswalkers and direct excess attackers at the player.
    pub(crate) fn preferred_walker_defenders(
        &self,
        seat: Seat,
        attackers: &[usize],
    ) -> Vec<(usize, u64)> {
        let enemy = self.player(seat.opponent());
        if !enemy.seen_loyalty || attackers.is_empty() {
            return Vec::new();
        }
        let mut walkers: Vec<_> = enemy
            .battlefield
            .iter()
            .filter(|b| b.is_planeswalker())
            .collect();
        if walkers.is_empty() {
            return Vec::new();
        }
        let p = self.player(seat);
        let mut power: Vec<_> = attackers
            .iter()
            .filter_map(|&i| {
                let b = p.battlefield.get(i)?;
                let n =
                    u32::from(b.power_toughness()?.0) * (1 + u32::from(b.keywords().double_strike));
                Some((i, n, b))
            })
            .collect();
        let untaxed = self.attack_tax(seat) == 0;
        if untaxed
            && power
                .iter()
                .filter(|(_, _, b)| {
                    !b.keywords().infect
                        && !enemy
                            .battlefield
                            .iter()
                            .any(|blocker| blocker.legal_blocker_for(b, None))
                })
                .map(|(_, n, _)| n)
                .sum::<u32>()
                >= enemy.life.max(1) as u32
        {
            return Vec::new();
        }
        walkers.sort_by_key(|b| b.loyalty_counters);
        if untaxed {
            power.retain(|(_, _, body)| {
                body.attack_requirement_score(Some(seat.opponent()))
                    == body.attack_requirement_score(None)
            });
        }
        power.sort_by_key(|(_, n, _)| std::cmp::Reverse(*n));
        let mut assigned = Vec::new();
        let mut attacks = power.into_iter();
        for walker in walkers {
            let mut remaining = u32::from(walker.loyalty_counters);
            while remaining > 0 {
                let Some((i, n, _)) = attacks.next() else {
                    return assigned;
                };
                assigned.push((i, walker.id));
                remaining = remaining.saturating_sub(n);
            }
            if !untaxed && self.attack_payment(seat, attackers).is_none() {
                assigned.extend(attacks.map(|(i, _, _)| (i, walker.id)));
                break;
            }
        }
        assigned
    }
}

impl crate::game::Player<'_> {
    pub(crate) fn has_rollout_activations(&self) -> bool {
        self.seen_loyalty
            || self.seen_board_abilities
            || self
                .battlefield
                .iter()
                .any(|b| b.card.tap_damage.is_some() && b.can_pay_tap_cost())
    }
}
