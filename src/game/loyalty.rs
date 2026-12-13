//! Loyalty payments, targets and effects. Each battlefield object can activate one loyalty ability per turn.
mod ai;
mod allocation;
mod artifact_recovery;
pub use allocation::{CounterDistribution, CounterTargets};
mod artifact_copy;
mod combat_keyword;
mod deployment;
mod dice;
pub use dice::LoyaltyRoll;
mod exile;
pub use combat_keyword::CombatKeyword;
mod restart;
mod sacrifice_piles;
mod silver;
pub use sacrifice_piles::LossChoice;
mod tribal;
use super::{
    Game, InPlay, Outcome, Permanent, Seat, StackItem, Target, TokenEffect,
    control::Visit,
    counters::{Counters, Recipient},
    damage::{DamageCounters, DamageSource},
    depths::PermanentRef,
};
use crate::game::ability_loss::TemporaryKeyword;
pub(super) use tribal::Drain;
pub use tribal::OptionalChoice;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Cost {
    Add(u16),
    Remove(u16),
    RemoveX,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Amount {
    Fixed(u16),
    PaidX,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DamageTarget {
    Any,
    Creature,
    PlayerOrWalker,
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum EmblemAbility<'a> {
    Continuous(super::anthem::Anthem<'a>),
    Triggered(super::player_effect::EmblemTrigger),
    PreventAllButOne,
}

#[derive(PartialEq, Clone, Copy, Debug, Default)]
pub(super) struct TeamBonus {
    pub(super) power: i32,
    pub(super) lifelink_at: u64,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Effect<'a> {
    DiscountSpellsAndGainLife {
        types: u16,
        amount: u16,
        life: u16,
    },
    DrawThenDiscard {
        draw: u16,
        discard: u16,
    },
    ProtectArtifactsAndWalkersThenDestroyNonlands,
    DrawThenUntapAtEnd {
        draw: u16,
        lands: u16,
    },
    TuckNonland(i16),
    BounceThenDraw {
        types: &'a str,
        draw: u16,
    },
    SorceriesHaveFlash,
    ExileNonland,
    ExilePermanent,
    ExileFromHand,
    RestartGame,
    ChooseCombatKeyword,
    ExileColoredUpToX,
    GainDrawDeploy {
        life: u16,
        cards: u16,
        maximum: u16,
    },
    EachDiscardsOne,
    ReturnNonlegendaryCreatureForX,
    TargetSacrificesCreature,
    DividePermanentsForSacrifice,
    ScryAndDamage {
        count: u16,
        damage: u16,
    },
    CopyAsArtifact,
    FindDifferentArtifacts(u16),
    OpponentDividesTopTwo,
    ReturnSilverCard,
    RecoverOwnedArtifact,
    AddMana {
        mask: u8,
        amount: u16,
    },
    ExileCastOrDamage(u16),
    LifelinkUntilNextTurn {
        power: i32,
    },
    UntapTwoLands,
    RevealCreatureOrWalker,
    DistributeCounters(CounterDistribution),
    LookForCard {
        rule: super::library_selection::FilteredDig<'a>,
    },
    GainLife(u16),
    Draw(u16),
    DrawThenWinIfLibraryEmpty(u16),
    EachDraws(u16),
    TargetDraws(u16),
    TargetMills {
        mill: u16,
        draw: u16,
    },
    OptionalCreatureCounter(u16),
    TeamCountersAndVigilance(u16),
    TeamCountersAndOtherWalkers(u16),
    OptionalCombatPump {
        power: i32,
        toughness: i32,
    },
    FlyingPump {
        double_strike: bool,
        power: i32,
        toughness: i32,
    },
    Animate {
        rule: super::animation::Animation<'a>,
        prevent: bool,
    },
    AnimateArtifactByManaValue,
    Emblem {
        name: &'a str,
        ability: EmblemAbility<'a>,
        creatures: u16,
        stackable: bool,
    },
    TribalPump(&'a str),
    SacrificeForDrain {
        tribe: &'a str,
        damage: u16,
        life: u16,
    },
    DeployCreature(&'a str),
    TemporaryTokens(TokenEffect<'a>),
    DiscardAndDraw,
    DiscardUpToAndDraw(u16),
    SacrificeArtifactToReturn,
    SweepX,
    Tokens(TokenEffect<'a>),
    Roll(LoyaltyRoll<'a>),
    Overrun {
        power: i32,
        toughness: i32,
    },
    Damage {
        target: DamageTarget,
        amount: Amount,
        splash: u16,
    },
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Ability<'a> {
    pub cost: Cost,
    pub effect: Effect<'a>,
    pub description: &'a str,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Targets {
    None,
    Player(Seat),
    Permanent(PermanentRef),
    TwoLands(PermanentRef, PermanentRef),
    Divided(CounterTargets),
    Graveyard(super::cauldron::GraveyardCard),
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Play {
    pub source: u64,
    pub ability: usize,
    pub x: u16,
    pub targets: Targets,
}

#[derive(Clone, Copy, Debug)]
enum Locked {
    None,
    Player(Seat),
    Permanent(Visit),
    TwoLands(Visit, Visit),
    Divided(allocation::LockedCounters),
    Graveyard(super::cauldron::GraveyardCard),
}

#[derive(Clone, Debug)]
pub(super) struct Pending<'a> {
    pub(super) source: DamageSource,
    seat: Seat,
    effect: Effect<'a>,
    x: u16,
    targets: Locked,
    edition: &'a str,
    host: Visit,
    host_name: &'a str,
}

impl Pending<'_> {
    pub(super) fn targets_visit(&self, visit: Visit) -> bool {
        match self.targets {
            Locked::Permanent(v) => v == visit,
            Locked::TwoLands(a, b) => a == visit || b == visit,
            Locked::Divided(shares) => shares.iter().flatten().any(|(v, _)| *v == visit),
            _ => false,
        }
    }
    pub(super) fn threatens_sacrifice(&self, game: &Game, defender: Seat) -> bool {
        matches!(self.targets,Locked::Player(who) if who==defender)
            && self.seat != defender
            && match self.effect {
                Effect::DividePermanentsForSacrifice => {
                    game.player(defender).battlefield.len() >= 2
                }
                Effect::TargetSacrificesCreature => game
                    .player(defender)
                    .battlefield
                    .iter()
                    .any(|b| b.card.has_type("Creature")),
                _ => false,
            }
    }
    pub(super) fn looks_for_card(&self) -> bool {
        matches!(
            self.effect,
            Effect::LookForCard { .. } | Effect::ScryAndDamage { .. }
        )
    }

    pub(super) fn draw_and_discard(&self) -> Option<(Seat, u16, u16)> {
        if let Effect::DrawThenDiscard { draw, discard } = self.effect {
            Some((self.seat, draw, discard))
        } else {
            None
        }
    }

    pub(super) fn optional_discard(&self) -> Option<(Seat, usize)> {
        if let Effect::DiscardUpToAndDraw(maximum) = self.effect {
            Some((self.seat, usize::from(maximum)))
        } else {
            None
        }
    }
}

impl InPlay<'_> {
    fn loyalty_uses_on(&self, turn: u32) -> u8 {
        self.loyalty_uses
            .filter(|&(used, _)| used == turn)
            .map_or(0, |(_, count)| count)
    }

    fn has_loyalty_activation(&self, turn: u32) -> bool {
        let extra = self
            .loyalty_extra_uses
            .filter(|&(used, _)| used == turn)
            .map_or(0, |(_, n)| n);
        self.loyalty_uses_on(turn) < (1u8 + u8::from(self.card.twice_loyalty)).saturating_add(extra)
    }

    pub fn is_planeswalker(&self) -> bool {
        matches!(self.card.permanent, Permanent::Planeswalker { .. })
            || self.card.battlefield_types.is_some() && self.card.has_type("Planeswalker")
    }
}

impl<'a> Game<'a> {
    fn legal_loyalty_reanimation(
        &self,
        seat: Seat,
        visit: super::cauldron::GraveyardCard,
        x: u16,
    ) -> bool {
        visit.owner == seat
            && self.player(seat).graveyard.iter().any(|card| {
                card.graveyard_id == Some(visit.id)
                    && card.has_type("Creature")
                    && !card.legendary
                    && card.printed_mana_value() == u32::from(x)
            })
    }

    fn loyalty_host(&self, seat: Seat, source: u64) -> Option<&InPlay<'a>> {
        self.permanent_by_ref(PermanentRef {
            controller: seat,
            id: source,
        })
    }

    fn lock_loyalty_targets(
        &self,
        seat: Seat,
        colors: u8,
        effect: &Effect,
        targets: Targets,
    ) -> Option<Locked> {
        let lock = |r: PermanentRef, eligible: fn(&InPlay) -> bool| {
            let b = self.permanent_by_ref(r)?;
            (eligible(b) && b.permanent_targetable_from(seat, r.controller, colors))
                .then(|| Visit::of(b))
                .flatten()
        };
        match (effect, targets) {
            (Effect::AnimateArtifactByManaValue, Targets::Permanent(r)) => {
                lock(r, |body| body.is_noncreature_artifact()).map(Locked::Permanent)
            }
            (Effect::ChooseCombatKeyword, Targets::Permanent(r)) if r.controller == seat => {
                lock(r, |b| b.card.has_type("Creature")).map(Locked::Permanent)
            }
            (Effect::ExilePermanent, Targets::Permanent(r)) => {
                lock(r, |_| true).map(Locked::Permanent)
            }
            (Effect::TuckNonland(_) | Effect::ExileNonland, Targets::Permanent(r)) => {
                Some(Locked::Permanent(lock(r, |b| !b.card.is_land())?))
            }
            (Effect::BounceThenDraw { types, .. }, Targets::Permanent(r)) => {
                let b = self.permanent_by_ref(r)?;
                (types.split(',').any(|kind| b.card.has_type(kind))
                    && b.permanent_targetable_from(seat, r.controller, colors))
                .then(|| Visit::of(b))
                .flatten()
                .map(Locked::Permanent)
            }
            (
                effect @ (Effect::FlyingPump { .. }
                | Effect::OptionalCombatPump { .. }
                | Effect::OptionalCreatureCounter(_)
                | Effect::TribalPump(_)),
                Targets::Permanent(r),
            ) if r.controller == seat || !matches!(effect, Effect::TribalPump(_)) => {
                Some(Locked::Permanent(lock(r, |b| {
                    b.power_toughness().is_some()
                })?))
            }
            (Effect::CopyAsArtifact, Targets::Permanent(r)) if r.controller == seat => {
                Some(Locked::Permanent(lock(r, |b| {
                    b.card.has_type("Artifact") || b.card.has_type("Creature")
                })?))
            }
            (Effect::SacrificeArtifactToReturn, Targets::Graveyard(card))
                if seat == card.owner
                    && self
                        .player(seat)
                        .graveyard
                        .iter()
                        .any(|c| c.graveyard_id == Some(card.id) && c.has_type("Artifact")) =>
            {
                Some(Locked::Graveyard(card))
            }
            (Effect::DistributeCounters(rule), Targets::Divided(shares)) => {
                Some(Locked::Divided(rule.lock(self, seat, colors, shares)?))
            }
            (Effect::DistributeCounters(rule), Targets::None) if rule.minimum == 0 => {
                Some(Locked::Divided([None; 3]))
            }
            (Effect::UntapTwoLands, Targets::TwoLands(a, b)) if a != b => {
                let land = |b: &InPlay| b.card.is_land();
                Some(Locked::TwoLands(lock(a, land)?, lock(b, land)?))
            }
            (
                Effect::ExileFromHand
                | Effect::TargetSacrificesCreature
                | Effect::DividePermanentsForSacrifice
                | Effect::TargetDraws(_)
                | Effect::TargetMills { .. }
                | Effect::Damage {
                    target: DamageTarget::PlayerOrWalker | DamageTarget::Any,
                    ..
                },
                Targets::Player(p),
            ) if self.player_result(p) == Some(super::PlayerResult::Playing)
                && !self.player(p).protected_until_next_turn =>
            {
                Some(Locked::Player(p))
            }
            (Effect::Damage { target, .. }, Targets::Permanent(r)) => {
                let visit = match target {
                    DamageTarget::Any => {
                        lock(r, |b| b.is_planeswalker() || b.power_toughness().is_some())
                    }
                    DamageTarget::PlayerOrWalker => lock(r, |b| b.is_planeswalker()),
                    DamageTarget::Creature => lock(r, |b| b.power_toughness().is_some()),
                }?;
                Some(Locked::Permanent(visit))
            }
            (
                Effect::RestartGame
                | Effect::EachDiscardsOne
                | Effect::DrawThenUntapAtEnd { .. }
                | Effect::ExileColoredUpToX
                | Effect::GainDrawDeploy { .. }
                | Effect::DeployCreature(_)
                | Effect::ScryAndDamage { .. }
                | Effect::FindDifferentArtifacts(_)
                | Effect::OpponentDividesTopTwo
                | Effect::ReturnSilverCard
                | Effect::RecoverOwnedArtifact
                | Effect::AddMana { .. }
                | Effect::ExileCastOrDamage(_)
                | Effect::LookForCard { .. }
                | Effect::RevealCreatureOrWalker
                | Effect::ProtectArtifactsAndWalkersThenDestroyNonlands
                | Effect::DiscountSpellsAndGainLife { .. }
                | Effect::DrawThenDiscard { .. }
                | Effect::BounceThenDraw { .. }
                | Effect::SorceriesHaveFlash
                | Effect::GainLife(_)
                | Effect::Draw(_)
                | Effect::DrawThenWinIfLibraryEmpty(_)
                | Effect::EachDraws(_)
                | Effect::TeamCountersAndVigilance(_)
                | Effect::TeamCountersAndOtherWalkers(_)
                | Effect::ChooseCombatKeyword
                | Effect::OptionalCombatPump { .. }
                | Effect::OptionalCreatureCounter(_)
                | Effect::Emblem { .. }
                | Effect::LifelinkUntilNextTurn { .. }
                | Effect::Animate { .. }
                | Effect::AnimateArtifactByManaValue
                | Effect::SacrificeForDrain { .. }
                | Effect::Tokens(_)
                | Effect::Roll(_)
                | Effect::TemporaryTokens(_)
                | Effect::DiscardAndDraw
                | Effect::DiscardUpToAndDraw(_)
                | Effect::SweepX
                | Effect::Overrun { .. },
                Targets::None,
            ) => Some(Locked::None),
            _ => None,
        }
    }

    fn prepare_loyalty(
        &self,
        seat: Seat,
        play: Play,
    ) -> Result<(Pending<'a>, u16, super::PaymentPlan), &'static str> {
        if !self.main_with_priority_for(seat) {
            return Err("loyalty requires main-phase priority and an empty stack");
        }
        let b = self
            .loyalty_host(seat, play.source)
            .filter(|b| self.loyalty_activation_allowed(&b.card))
            .ok_or("missing loyalty source")?;
        let ability = b
            .card
            .loyalty_abilities
            .get(play.ability)
            .ok_or("missing loyalty ability")?;
        if !b.has_loyalty_activation(self.turn) || play.x != 0 && ability.cost != Cost::RemoveX {
            return Err("invalid loyalty activation");
        }
        let targets = if ability.effect == Effect::ReturnNonlegendaryCreatureForX {
            match play.targets {
                Targets::Graveyard(card) if self.legal_loyalty_reanimation(seat, card, play.x) => {
                    Some(Locked::Graveyard(card))
                }
                _ => None,
            }
        } else {
            self.lock_loyalty_targets(seat, b.card.colors, &ability.effect, play.targets)
        }
        .ok_or("invalid loyalty targets")?;
        if ability.effect == Effect::ChooseCombatKeyword
            && play.targets
                == Targets::Permanent(PermanentRef {
                    controller: seat,
                    id: play.source,
                })
        {
            return Err("choose another controlled creature");
        }
        let loyalty = match ability.cost {
            Cost::Add(n) => {
                let add = self
                    .replace_counters(
                        seat,
                        Recipient::Card(&b.card, Some(b.id)),
                        Counters {
                            loyalty: n,
                            ..Default::default()
                        },
                        false,
                    )
                    .loyalty;
                if n != 0 && add == 0 {
                    return Err("cannot place loyalty counters");
                }
                b.loyalty_counters.saturating_add(add)
            }
            Cost::Remove(_) | Cost::RemoveX => {
                let n = if let Cost::Remove(n) = ability.cost {
                    n
                } else {
                    play.x
                };
                b.loyalty_counters
                    .checked_sub(n)
                    .ok_or("insufficient loyalty")?
            }
        };
        let pending = Pending {
            seat,
            source: DamageSource::permanent(seat, b),
            effect: ability.effect.clone(),
            x: play.x,
            targets,
            edition: b.card.edition,
            host: Visit::of(b).ok_or("missing loyalty source identity")?,
            host_name: b.card.name,
        };
        let player = self.player(seat);
        let index = player
            .battlefield
            .iter()
            .position(|body| body.id == b.id)
            .ok_or("missing loyalty source")?;
        let payment = player
            .pay_activation_surcharge(
                index,
                super::Restrictions {
                    no_sacrifice: &[index],
                    ..Default::default()
                },
            )
            .ok_or("cannot pay loyalty activation surcharge")?;
        Ok((pending, loyalty, payment))
    }

    pub fn can_activate_loyalty(&self, seat: Seat, play: Play) -> bool {
        self.prepare_loyalty(seat, play).is_ok()
    }

    pub fn activate_loyalty(&mut self, seat: Seat, play: Play) -> Result<(), &'static str> {
        let (pending, loyalty, payment) = self.prepare_loyalty(seat, play)?;
        self.spend_mana_sources(seat, payment);
        let turn = self.turn;
        let b = self
            .player_mut(seat)
            .battlefield
            .iter_mut()
            .find(|b| b.id == play.source)
            .unwrap();
        b.loyalty_counters = loyalty;
        b.loyalty_uses = Some((turn, b.loyalty_uses_on(turn) + 1));
        self.stack.activate(seat, StackItem::Loyalty(pending));
        self.check_losses();
        Ok(())
    }

    pub(super) fn resolve_loyalty(
        &mut self,
        pending: Pending<'a>,
        choice: super::ResolutionChoice,
    ) -> Result<(), &'static str> {
        let Pending {
            seat,
            ref effect,
            targets,
            x,
            source,
            edition,
            host,
            host_name,
        } = pending;
        let colors = source.at_resolution(self).colors;
        match (effect.clone(), targets) {
            (Effect::AnimateArtifactByManaValue, Locked::Permanent(visit)) => {
                if let Some(target) = visit.find(self)
                    && let Some(body) = self.permanent_by_ref(target)
                    && body.is_noncreature_artifact()
                    && body.permanent_targetable_from(seat, target.controller, colors)
                {
                    let size = body.card.printed_mana_value().min(u32::from(u16::MAX)) as u16;
                    let rule = super::animation::Animation {
                        power: size,
                        toughness: size,
                        types: "Artifact,Creature",
                        ..Default::default()
                    };
                    self.animate_until_next_turn(target, rule, seat);
                }
            }
            (Effect::AnimateArtifactByManaValue, Locked::None) => {}
            (Effect::RecoverOwnedArtifact, _) => self.resolve_owned_artifact(seat, choice)?,
            (Effect::SorceriesHaveFlash, _) => self.add_source_effect(
                seat,
                super::player_effect::PlayerEffect::SorceriesHaveFlash,
                Some((host_name, host.card_id())),
                edition,
            ),
            (Effect::BounceThenDraw { draw, .. }, Locked::None) => self.draw_cards(seat, draw),
            (Effect::BounceThenDraw { draw, .. }, Locked::Permanent(v)) => {
                if let Some(r) = v.find(self)
                    && self
                        .lock_loyalty_targets(seat, colors, effect, Targets::Permanent(r))
                        .is_some()
                {
                    self.move_from_battlefield(r.controller, r.id, super::Destination::Hand)?;
                    self.draw_cards(seat, draw);
                }
            }
            (Effect::DrawThenUntapAtEnd { draw, lands }, _) => {
                self.draw_cards(seat, draw);
                self.end_step_land_untaps[seat as usize].push(lands);
            }
            (Effect::RestartGame, _) => self.restart_from_exile(seat, host),
            (Effect::ExileFromHand, Locked::Player(who))
                if !self.player(who).protected_until_next_turn =>
            {
                self.exile_hand_for_loyalty(host, who, choice)?;
            }
            (Effect::ExileNonland | Effect::ExilePermanent, Locked::Permanent(v)) => {
                if let Some(r) = v.find(self)
                    && self
                        .lock_loyalty_targets(seat, colors, effect, Targets::Permanent(r))
                        .is_some()
                {
                    let owner = self
                        .permanent_by_ref(r)
                        .unwrap()
                        .card
                        .owner
                        .unwrap_or(r.controller);
                    let exile_id = self.player(owner).next_exile;
                    self.move_from_battlefield(r.controller, r.id, super::Destination::Exile)?;
                    if *effect == Effect::ExilePermanent {
                        self.remember_exile_visit(host, owner, exile_id);
                    }
                }
            }
            (Effect::ChooseCombatKeyword, Locked::Permanent(v)) => {
                if host != v
                    && let Some(r) = v.find(self)
                    && self
                        .lock_loyalty_targets(seat, colors, effect, Targets::Permanent(r))
                        .is_some()
                {
                    self.grant_combat_keyword(r, choice);
                }
            }
            (Effect::TuckNonland(position), Locked::Permanent(v)) => {
                if let Some(r) = v.find(self)
                    && self
                        .lock_loyalty_targets(seat, colors, effect, Targets::Permanent(r))
                        .is_some()
                {
                    self.move_from_battlefield(
                        r.controller,
                        r.id,
                        super::Destination::Library(position),
                    )?;
                }
            }
            (Effect::ExileColoredUpToX, _) => {
                self.move_matching_permanents(super::Destination::Exile, |b, _| {
                    b.card.colors != 0 && b.card.printed_mana_value() <= u32::from(x)
                });
            }
            (
                Effect::GainDrawDeploy {
                    life,
                    cards,
                    maximum,
                },
                _,
            ) => {
                self.change_life_from_ability(seat, i32::from(life), seat);
                self.draw_cards(seat, cards);
                self.deploy_hand_permanents(seat, maximum, choice)?;
            }
            (Effect::DistributeCounters(rule), Locked::Divided(locked)) => {
                rule.resolve(self, seat, colors, locked)
            }
            (Effect::EachDiscardsOne, _) => self.resolve_each_discard(choice)?,
            (Effect::ReturnNonlegendaryCreatureForX, Locked::Graveyard(card)) => {
                if self.legal_loyalty_reanimation(seat, card, x) {
                    self.return_from_graveyard(seat, card.id, false);
                }
            }
            (Effect::TargetSacrificesCreature, Locked::Player(who))
                if !self.player(who).protected_until_next_turn =>
            {
                self.resolve_loyalty_edict(who, choice)?;
            }
            (Effect::DividePermanentsForSacrifice, Locked::Player(who))
                if !self.player(who).protected_until_next_turn =>
            {
                self.resolve_pile_sacrifice(who, choice)?;
            }
            (Effect::ScryAndDamage { count, damage }, _) => {
                let selection = if let super::ResolutionChoice::Library(choices) = choice {
                    choices.first()
                } else {
                    None
                };
                self.select_library(seat, super::LibrarySelection::Scry(count), selection)?;
                self.deal_damage(
                    Target::Player(seat.opponent()),
                    damage,
                    true,
                    source.at_resolution(self),
                );
            }
            (Effect::AddMana { mask, amount }, _) => {
                self.player_mut(seat)
                    .mana_pool
                    .extend(std::iter::repeat_n(u16::from(mask), usize::from(amount)));
            }
            (Effect::ExileCastOrDamage(damage), _) => {
                if !self.offer_top_spell(seat, choice)? {
                    self.deal_damage(
                        Target::Player(seat.opponent()),
                        damage,
                        true,
                        source.at_resolution(self),
                    );
                }
            }
            (Effect::CopyAsArtifact, Locked::Permanent(v)) => {
                if let Some(r) = v.find(self)
                    && r.controller == seat
                    && let Some(b) = self.permanent_by_ref(r)
                    && (b.card.has_type("Creature") || b.card.has_type("Artifact"))
                    && b.permanent_targetable_from(seat, r.controller, colors)
                {
                    let card = b.copyable_card().copy_characteristics();
                    self.create_token_copies(
                        seat,
                        card,
                        super::copy_tokens::CopyEffect::ArtifactHasteExile,
                        1,
                    )?;
                }
            }
            (Effect::FindDifferentArtifacts(maximum), _) => {
                let chosen = if let super::ResolutionChoice::LibraryPermanents(depths) = choice {
                    Some(depths)
                } else {
                    None
                };
                self.find_different_artifacts(seat, maximum, chosen)?;
            }
            (effect @ (Effect::OpponentDividesTopTwo | Effect::ReturnSilverCard), _) => {
                self.resolve_silver_cards(seat, effect, choice)?;
            }
            (Effect::LookForCard { rule }, _) => self.resolve_filtered_dig(seat, rule, choice)?,
            (Effect::UntapTwoLands, Locked::TwoLands(a, b)) => {
                for visit in [a, b] {
                    if let Some(r) = visit.find(self)
                        && self.permanent_by_ref(r).is_some_and(|b| {
                            b.card.is_land()
                                && b.permanent_targetable_from(seat, r.controller, colors)
                        })
                    {
                        self.players[r.controller as usize]
                            .battlefield
                            .iter_mut()
                            .find(|b| b.id == r.id)
                            .unwrap()
                            .untap(&mut self.events);
                    }
                }
            }
            (
                Effect::DeployCreature(_)
                | Effect::SacrificeForDrain { .. }
                | Effect::TribalPump(_),
                _,
            ) => self.resolve_tribal(pending, choice)?,
            (Effect::RevealCreatureOrWalker, _) => self.reveal_top_for_loyalty(seat, choice)?,
            (
                Effect::DiscountSpellsAndGainLife {
                    types,
                    amount,
                    life,
                },
                _,
            ) => {
                self.add_source_effect(
                    seat,
                    super::player_effect::PlayerEffect::DiscountSpells { types, amount },
                    Some((host_name, host.card_id())),
                    edition,
                );
                self.change_life_from_ability(seat, i32::from(life), seat);
            }
            (Effect::DrawThenDiscard { draw, discard }, _) => {
                self.draw_then_discard(seat, draw, discard, false, |g, n| {
                    g.choose_discards(seat, n)
                })?;
            }
            (Effect::ProtectArtifactsAndWalkersThenDestroyNonlands, _) => {
                let stamp = self.next_effect_timestamp();
                for b in &mut self.player_mut(seat).battlefield {
                    if b.is_planeswalker() || b.card.has_type("Artifact") {
                        b.grant_until_cleanup(
                            super::ability_loss::TemporaryKeyword::Indestructible,
                            stamp,
                        );
                    }
                }
                self.move_permanents_to_graveyard(|b, events| {
                    !b.card.is_land() && b.would_be_destroyed(true, events)
                });
            }
            (Effect::GainLife(n), _) => self.change_life_from_ability(seat, i32::from(n), seat),
            (Effect::Draw(n), _) => self.draw_cards(seat, n),
            (Effect::DrawThenWinIfLibraryEmpty(n), _) => {
                self.draw_cards(seat, n);
                if self.outcome == Outcome::InProgress
                    && self.player(seat).library.is_empty()
                    && !self.win_prevented(seat)
                {
                    self.outcome = Outcome::Win(seat);
                }
            }
            (Effect::EachDraws(n), _) => self.draw_for_players_in_turn_order(n, |_| true),
            (
                Effect::TargetDraws(_)
                | Effect::TargetMills { .. }
                | Effect::TargetSacrificesCreature
                | Effect::DividePermanentsForSacrifice,
                Locked::Player(p),
            ) if self.player_result(p) != Some(super::PlayerResult::Playing)
                || self.player(p).protected_until_next_turn => {}
            (Effect::TargetDraws(n), Locked::Player(p)) => self.draw_cards(p, n),
            (Effect::TargetMills { mill, draw }, Locked::Player(p)) => {
                self.mill(p, usize::from(mill));
                self.draw_cards(seat, draw);
            }
            (Effect::OptionalCreatureCounter(n), Locked::Permanent(visit)) => {
                if let Some(r) = visit.find(self)
                    && self
                        .lock_loyalty_targets(seat, colors, effect, Targets::Permanent(r))
                        .is_some()
                {
                    self.put_plus_counters(seat, r.controller, r.id, n);
                }
            }
            (
                Effect::OptionalCreatureCounter(_)
                | Effect::OptionalCombatPump { .. }
                | Effect::ChooseCombatKeyword,
                Locked::None,
            ) => (),
            (Effect::TeamCountersAndVigilance(n) | Effect::TeamCountersAndOtherWalkers(n), _) => {
                let stamp = self.next_effect_timestamp();
                let mut placed = Vec::new();
                let team_vigilance = matches!(effect, Effect::TeamCountersAndVigilance(_));
                for i in 0..self.player(seat).battlefield.len() {
                    let b = &self.player(seat).battlefield[i];
                    if !team_vigilance
                        && b.is_planeswalker()
                        && super::control::Visit::of(b) != Some(host)
                    {
                        let bonus = self
                            .replace_counters(
                                seat,
                                Recipient::Card(&b.card, Some(b.id)),
                                Counters {
                                    loyalty: n,
                                    ..Default::default()
                                },
                                true,
                            )
                            .loyalty;
                        let other = &mut self.player_mut(seat).battlefield[i];
                        other.loyalty_counters = other.loyalty_counters.saturating_add(bonus);
                    }
                    let b = &mut self.player_mut(seat).battlefield[i];
                    if b.power_toughness().is_some() {
                        if team_vigilance {
                            b.grant_until_cleanup(TemporaryKeyword::Vigilance, stamp);
                        }
                        let id = b.id;
                        let added = self.apply_stat_counters(seat, id, super::StatCounter::Plus, n);
                        placed.push((id, added));
                    }
                }
                self.observe_placed_plus_counters(seat, seat, &placed);
            }
            (
                Effect::FlyingPump {
                    power, toughness, ..
                }
                | Effect::OptionalCombatPump { power, toughness },
                Locked::Permanent(visit),
            ) => {
                if let Some(r) = visit.find(self)
                    && self
                        .lock_loyalty_targets(seat, colors, effect, Targets::Permanent(r))
                        .is_some()
                {
                    self.last_effect_timestamp += 1;
                    let stamp = self.last_effect_timestamp;
                    let b = self
                        .player_mut(r.controller)
                        .battlefield
                        .iter_mut()
                        .find(|b| b.id == r.id)
                        .unwrap();
                    b.until_end_power = b.until_end_power.saturating_add(power);
                    b.until_end_toughness = b.until_end_toughness.saturating_add(toughness);
                    if let Effect::FlyingPump { double_strike, .. } = effect {
                        b.flying_granted_at = stamp;
                        if *double_strike {
                            b.grant_until_cleanup(TemporaryKeyword::DoubleStrike, stamp);
                        }
                    } else {
                        b.grant_until_cleanup(TemporaryKeyword::FirstStrike, stamp);
                        b.grant_until_cleanup(TemporaryKeyword::Vigilance, stamp);
                        b.grant_until_cleanup(TemporaryKeyword::Lifelink, stamp);
                    }
                }
            }
            (Effect::LifelinkUntilNextTurn { power }, _) => {
                self.expire_team_pumps[seat as usize] = true;
                self.last_effect_timestamp += 1;
                let stamp = self.last_effect_timestamp;
                for b in self
                    .player_mut(seat)
                    .battlefield
                    .iter_mut()
                    .filter(|b| b.power_toughness().is_some())
                {
                    let bonus = &mut b.until_next_turn[seat as usize];
                    bonus.power = bonus.power.saturating_add(power);
                    bonus.lifelink_at = stamp;
                }
            }
            (Effect::Emblem { name, ability, .. }, _) => {
                let mut card = super::Card::plain(name);
                self.last_effect_timestamp += 1;
                card.player_effect = Some(super::player_effect::PlayerEffect::Emblem {
                    timestamp: self.last_effect_timestamp,
                    prevent_all_but_one: matches!(ability, EmblemAbility::PreventAllButOne),
                    trigger: match ability {
                        EmblemAbility::Triggered(trigger) => Some(trigger),
                        EmblemAbility::Continuous(_) | EmblemAbility::PreventAllButOne => None,
                    },
                });
                card.game_id = Some(self.next_card_id());
                card.owner = Some(seat);
                card.effect_source = Some((host_name, host.card_id()));
                card.edition = edition;
                let p = self.player_mut(seat);
                if let EmblemAbility::Continuous(anthem) = ability {
                    card.anthems = vec![anthem].into();
                    p.has_anthem_source = true;
                }
                p.command_zone.push(card);
            }
            (Effect::Animate { rule, prevent }, _) => {
                if let Some(r) = host.find(self) {
                    self.resolve_animation(r, rule.into());
                    if prevent {
                        self.add_source_effect(
                            seat,
                            super::player_effect::PlayerEffect::PreventAllDamageTo(r),
                            Some((host_name, host.card_id())),
                            edition,
                        );
                    }
                }
            }
            (Effect::Tokens(tokens), _) => self.make_tokens(seat, edition, tokens, x)?,
            (Effect::Roll(rule), _) => self.resolve_loyalty_roll(
                seat,
                host,
                edition,
                source,
                rule,
                choice.dice_choices().ignore,
            )?,
            (Effect::TemporaryTokens(tokens), _) => {
                let controller = if tokens.opponent {
                    seat.opponent()
                } else {
                    seat
                };
                let first = self.player(controller).next_permanent;
                self.make_tokens(seat, edition, tokens, x)?;
                self.delay_token_removal(seat, controller, first, None);
            }
            (Effect::SacrificeArtifactToReturn, Locked::Graveyard(card)) => {
                if self
                    .lock_loyalty_targets(seat, colors, effect, Targets::Graveyard(card))
                    .is_none()
                {
                    return Ok(());
                }
                let artifacts = self
                    .player(seat)
                    .battlefield
                    .iter()
                    .filter(|b| b.card.has_type("Artifact") && b.can_be_sacrificed());
                let victim = match choice {
                    super::ResolutionChoice::LoyaltyOptional(
                        OptionalChoice::SacrificeArtifact(id),
                    ) => artifacts
                        .into_iter()
                        .find(|b| b.id == id)
                        .ok_or("illegal artifact sacrifice")?,
                    super::ResolutionChoice::Auto => {
                        let Some(fodder) = crate::state_evaluator::choose_fodder(artifacts) else {
                            return Ok(());
                        };
                        fodder
                    }
                    _ => return Err("expected an artifact to sacrifice"),
                };
                if self.sacrifice_permanent_id(seat, victim.id) {
                    self.return_from_graveyard(card.owner, card.id, false);
                }
            }
            (Effect::DiscardUpToAndDraw(maximum), _) => {
                self.optional_discard_and_draw(seat, maximum, choice)?;
            }
            (Effect::DiscardAndDraw, _) => {
                let count = self.player(seat).hand.len().saturating_add(1);
                self.discard_hand(seat);
                self.draw_cards(seat, u16::try_from(count).unwrap_or(u16::MAX));
            }
            (Effect::SweepX, _) => self.damage_each_creature(x, source),
            (Effect::Overrun { power, toughness }, _) => {
                let stamp = self.next_effect_timestamp();
                for b in self
                    .player_mut(seat)
                    .battlefield
                    .iter_mut()
                    .filter(|b| b.power_toughness().is_some())
                {
                    b.grant_until_cleanup(TemporaryKeyword::Trample, stamp);
                    b.until_end_power = b.until_end_power.saturating_add(power);
                    b.until_end_toughness = b.until_end_toughness.saturating_add(toughness);
                }
            }
            (Effect::Damage { amount, splash, .. }, _) => {
                let (choice, target, affected) = match targets {
                    Locked::Player(p) => (Targets::Player(p), Target::Player(p), p),
                    Locked::Permanent(v) => {
                        let Some(r) = v.find(self) else { return Ok(()) };
                        (
                            Targets::Permanent(r),
                            Target::Creature {
                                controller: r.controller,
                                id: r.id,
                            },
                            r.controller,
                        )
                    }
                    _ => return Err("missing loyalty damage target"),
                };
                if self
                    .lock_loyalty_targets(seat, colors, effect, choice)
                    .is_none()
                {
                    return Ok(());
                }
                let n = match amount {
                    Amount::Fixed(n) => n,
                    Amount::PaidX => x,
                };
                let mut counters = DamageCounters::default();
                self.apply_damage(target, n, true, source, None, &mut counters);
                if splash > 0 {
                    for i in 0..self.player(affected).battlefield.len() {
                        let b = &self.player(affected).battlefield[i];
                        if b.power_toughness().is_some() {
                            self.apply_damage(
                                Target::Creature {
                                    controller: affected,
                                    id: b.id,
                                },
                                splash,
                                true,
                                source,
                                None,
                                &mut counters,
                            );
                        }
                    }
                }
                counters.place(self, true);
            }
            _ => return Err("invalid loyalty targets on stack"),
        }
        Ok(())
    }

    pub fn loyalty_activations_this_turn(&self, seat: Seat, source: u64) -> usize {
        self.loyalty_host(seat, source)
            .map_or(0, |b| usize::from(b.loyalty_uses_on(self.turn)))
    }

    pub(super) fn expire_loyalty_pumps(&mut self, seat: Seat) {
        if std::mem::take(&mut self.expire_team_pumps[seat as usize]) {
            for p in &mut self.players {
                for b in p
                    .battlefield
                    .iter_mut()
                    .chain(p.phased.iter_mut().map(|p| &mut p.body))
                {
                    b.until_next_turn[seat as usize] = TeamBonus::default();
                }
            }
        }
    }
}
