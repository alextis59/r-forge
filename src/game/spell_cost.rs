//! Continuous effects on the total cost of casting a spell (including alternate costs).
use super::{Card, Game, Player, Seat};
use crate::mana::ManaCost;
use std::sync::Arc;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct NamedCosts {
    pub(crate) opponent_spells: u16,
    pub(crate) nonmana_abilities: u16,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct NamedCost {
    name: Arc<str>,
    spell: u16,
    activation: u16,
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub struct GraveyardDiscount {
    types: u8,
    multiplier: u16,
}

impl GraveyardDiscount {
    const TYPES: [&'static str; 7] = [
        "Artifact",
        "Creature",
        "Instant",
        "Land",
        "Sorcery",
        "Permanent",
        "NoncreatureNonland",
    ];

    pub(crate) fn parse(amount: &str) -> Result<Self, String> {
        let count = amount
            .strip_prefix("Count$ValidGraveyard ")
            .ok_or("unsupported cost reduction")?;
        let (clauses, multiplier) = count
            .strip_suffix("/Twice")
            .map_or((count, 1), |ty| (ty, 2));
        let mut types = 0;
        for clause in clauses.split(',') {
            let kind = if clause == "Card.nonCreature+nonLand+YouOwn" {
                "NoncreatureNonland"
            } else {
                clause
                    .strip_suffix(".YouOwn")
                    .or_else(|| clause.strip_suffix(".YouCtrl"))
                    .ok_or("unsupported graveyard cost restriction")?
            };
            let index = Self::TYPES
                .iter()
                .position(|&t| t == kind)
                .ok_or("unsupported graveyard cost restriction")?;
            types |= 1 << index;
        }
        Ok(Self { types, multiplier })
    }

    pub(crate) fn amount(
        self,
        cards: &[Card],
        casting: Option<super::card_identity::CardId>,
    ) -> u32 {
        // The spell has left its graveyard before its total cost is determined (CR 601.2).
        let count = cards
            .iter()
            .filter(|card| {
                (casting.is_none() || card.game_id != casting)
                    && Self::TYPES.iter().enumerate().any(|(i, &t)| {
                        self.types & (1 << i) != 0
                            && match t {
                                "Permanent" => card.is_permanent_card(),
                                "NoncreatureNonland" => {
                                    !card.has_type("Creature") && !card.is_land()
                                }
                                _ => card.has_type(t),
                            }
                    })
            })
            .count();
        u32::try_from(count)
            .unwrap_or(u32::MAX)
            .saturating_mul(u32::from(self.multiplier))
    }
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum Affinity<'a> {
    Type(&'a str),
    ArtifactCreature,
    SnowLand,
    Token,
    Historic,
    Outlaw,
    Affinity,
}

impl<'a> Affinity<'a> {
    pub(crate) fn parse(text: &'a str) -> Result<Self, String> {
        let valid = text.split(':').next().unwrap_or("");
        Ok(match valid {
            "Creature.Artifact" => Self::ArtifactCreature,
            "Land.Snow" => Self::SnowLand,
            "Permanent.token" => Self::Token,
            "Historic" => Self::Historic,
            "Outlaw" => Self::Outlaw,
            "Affinity" => Self::Affinity,
            "Artifact" | "Creature" | "Enchantment" | "Equipment" | "Planeswalker" | "Forest"
            | "Island" | "Swamp" | "Mountain" | "Plains" | "Food" | "Gate" | "Town" => {
                Self::Type(valid)
            }
            ty if super::animation::creature_type(ty) => Self::Type(ty),
            _ => return Err(format!("unsupported affinity selector {valid}")),
        })
    }

    fn matches(self, body: &super::InPlay) -> bool {
        let card = &body.card;
        match self {
            Self::Type("Creature") => body.power_toughness().is_some(),
            Self::Type("Planeswalker") => body.is_planeswalker(),
            Self::Type(ty) => card.has_type(ty),
            Self::ArtifactCreature => card.has_type("Artifact") && body.power_toughness().is_some(),
            Self::SnowLand => card.is_land() && card.has_type("Snow"),
            Self::Token => card.is_token,
            Self::Historic => card.legendary || card.has_type("Artifact") || card.has_type("Saga"),
            Self::Outlaw => ["Assassin", "Mercenary", "Pirate", "Rogue", "Warlock"]
                .iter()
                .any(|ty| card.has_type(ty)),
            Self::Affinity => !card.affinities.is_empty(),
        }
    }
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum Caster {
    Any,
    Controller,
    Opponent,
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum Spells<'a> {
    Any,
    Noncreature,
    Nonartifact,
    OwnGraveyardOrExile,
    OutsideHand,
    Plotting,
    ColoredCreature(u8),
    ColorlessSubtype(&'static str),
    ChosenType {
        subtype: Option<&'static str>,
        creature_only: bool,
    },
    FirstNonlemurFlier,
    SharesImprintedTypes,
    SharesTypes(u16),
    Dash,
    Blitz,
    CardType(&'a str),
    InstantOrSorcery,
    Color(u8),
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum Amount {
    Fixed(u16),
    CommanderCasts,
    OpponentsCardsDrawn(u32),
    ControlledPowerAtLeast(u16),
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub struct Rule<'a> {
    pub caster: Caster,
    pub spells: Spells<'a>,
    pub increase: bool,
    pub amount: Amount,
    pub controller_turn: bool,
    pub minimum_class_level: u8,
}

pub(crate) fn card_type_mask(types: &str) -> Option<u16> {
    types.split(',').try_fold(0, |mask, name| {
        let bit = super::oath::TYPES.iter().position(|&ty| ty == name)?;
        Some(mask | 1 << bit)
    })
}

impl Rule<'_> {
    fn matches(&self, player: &Player, card: &Card, limits: super::Restrictions) -> bool {
        let mana = limits.spell_mana;
        match self.spells {
            Spells::Any => true,
            Spells::FirstNonlemurFlier => {
                !player.cast_counts.cast_nonlemur_flier && card.is_nonlemur_flier()
            }
            Spells::OwnGraveyardOrExile => limits.own_graveyard_or_exile,
            Spells::OutsideHand => limits.cast_from_outside_hand,
            Spells::Plotting | Spells::SharesImprintedTypes => false,
            Spells::SharesTypes(types) => card.core_type_mask() & types != 0,
            Spells::ColoredCreature(color) => card.has_type("Creature") && card.colors & color != 0,
            Spells::ColorlessSubtype(subtype) => card.colors == 0 && card.has_type(subtype),
            Spells::ChosenType {
                subtype,
                creature_only,
            } => {
                (!creature_only || card.has_type("Creature"))
                    && subtype.is_some_and(|ty| card.has_type(ty))
            }
            Spells::Blitz => matches!(mana, super::SpellMana::Blitz(_)),
            Spells::Dash => mana == super::SpellMana::Dash,
            Spells::Noncreature => !card.has_type("Creature"),
            Spells::Nonartifact => !card.has_type("Artifact"),
            Spells::CardType(ty) => card.has_type(ty),
            Spells::InstantOrSorcery => card.has_type("Instant") || card.has_type("Sorcery"),
            Spells::Color(color) => card.colors & color != 0,
        }
    }
}

impl Card<'_> {
    pub(super) fn is_nonlemur_flier(&self) -> bool {
        self.keywords.flying && self.has_type("Creature") && !self.has_type("Lemur")
    }

    pub(super) fn core_type_mask(&self) -> u16 {
        super::oath::TYPES
            .iter()
            .enumerate()
            .fold(0, |mask, (i, ty)| {
                if self.has_type(ty) {
                    mask | (1 << i)
                } else {
                    mask
                }
            })
    }
}

impl Game<'_> {
    fn opponents_draws(&self, caster: Seat) -> u32 {
        self.opponents(caster).fold(0u32, |count, seat| {
            count.saturating_add(self.player(seat).draws_this_turn)
        })
    }

    pub(super) fn update_draw_discounts(&mut self) {
        for &caster in self.seats() {
            if !self
                .player(caster)
                .applicable_spell_costs
                .iter()
                .any(|rule| matches!(rule.amount, Amount::OpponentsCardsDrawn(_)))
            {
                continue;
            }
            let count = self.opponents_draws(caster);
            for rule in &mut self.player_mut(caster).applicable_spell_costs {
                if let Amount::OpponentsCardsDrawn(n) = &mut rule.amount {
                    *n = count;
                }
            }
        }
    }

    pub(super) fn update_spell_costs(&mut self) {
        if !self.players.iter().any(|p| p.has_cost_source) {
            return;
        }
        let mut applicable: [Vec<Rule<'_>>; Seat::MAX] = Default::default();
        let mut applicable_names: [Vec<NamedCost>; Seat::MAX] = Default::default();
        for &caster in self.seats() {
            let mut rules = Vec::new();
            let names = &mut applicable_names[caster as usize];
            for &owner in self.seats() {
                for b in &self.player(owner).battlefield {
                    let named = b.card.named_costs;
                    if named != NamedCosts::default()
                        && !b.card.intrinsic_abilities_removed
                        && !b.card.face_down
                    {
                        let spell = if self.allied(owner, caster) {
                            0
                        } else {
                            named.opponent_spells
                        };
                        names.extend(b.named_cards().map(|name| NamedCost {
                            name: Arc::clone(name),
                            spell,
                            activation: named.nonmana_abilities,
                        }));
                    }
                    for mut rule in b.card.spell_cost_rules.iter().copied() {
                        if rule.minimum_class_level > b.class_level {
                            continue;
                        }
                        if !match rule.caster {
                            Caster::Any => true,
                            Caster::Controller => owner == caster,
                            Caster::Opponent => !self.allied(owner, caster),
                        } {
                            continue;
                        }
                        if rule.spells == Spells::SharesImprintedTypes {
                            let mask = self
                                .imprinted_cards(b)
                                .fold(0, |mask, c| mask | c.core_type_mask());
                            if mask == 0 {
                                continue;
                            }
                            rule.spells = Spells::SharesTypes(mask);
                        }
                        if let Spells::ChosenType {
                            ref mut subtype, ..
                        } = rule.spells
                        {
                            let Some(ty) = b.chosen_creature_type() else {
                                continue;
                            };
                            *subtype = Some(ty);
                        }
                        if let Amount::OpponentsCardsDrawn(ref mut n) = rule.amount {
                            *n = self.opponents_draws(owner);
                        }
                        rules.push(rule);
                    }
                }
            }
            applicable[caster as usize] = rules;
        }
        for ((p, rules), names) in self
            .players
            .iter_mut()
            .zip(applicable)
            .zip(applicable_names)
        {
            p.applicable_spell_costs = rules;
            p.named_costs = names;
        }
    }
}

impl Player<'_> {
    pub(super) fn named_activation_fee(&self, card: &Card) -> u32 {
        self.named_costs
            .iter()
            .filter(|cost| cost.activation != 0 && card.is_named(&cost.name))
            .fold(0u32, |amount, cost| {
                amount.saturating_add(u32::from(cost.activation))
            })
    }
    pub(super) fn pay_with_creature_discount(
        &self,
        per_creature: u32,
        generic_due: u32,
        reserved: &[usize],
        ai: bool,
        mut pay: impl FnMut(&[usize], u32) -> Option<super::PaymentPlan>,
    ) -> Option<super::PaymentPlan> {
        let preferred =
            |body: &super::InPlay| body.card.is_token || body.card.printed_mana_value() <= 2;
        let mut candidates: Vec<_> = self
            .battlefield
            .iter()
            .enumerate()
            .filter(|(index, body)| {
                body.card.has_type("Creature")
                    && !reserved.contains(index)
                    && (!ai || preferred(body))
            })
            .map(|(index, _)| index)
            .collect();
        let useful_count = if ai {
            generic_due / per_creature
        } else {
            generic_due.div_ceil(per_creature)
        };
        let limit = candidates.len().min(useful_count as usize);
        if limit == 0 {
            return None;
        }
        let reduction = |count: usize| (count as u32).saturating_mul(per_creature);
        let mut maximum = Some(pay(&[], reduction(limit))?);
        candidates.sort_by_cached_key(|&index| {
            let body = &self.battlefield[index];
            (
                !preferred(body),
                crate::state_evaluator::sacrifice_value(body),
            )
        });
        let mut chosen = Vec::new();
        for offset in 0..limit {
            let count = if ai { limit - offset } else { offset + 1 };
            let optimistic = if count == limit {
                maximum.take()
            } else {
                pay(&[], reduction(count))
            };
            let Some(mut plan) = optimistic else { continue };
            chosen.extend(
                candidates
                    .iter()
                    .copied()
                    .filter(|index| {
                        !plan
                            .actions
                            .iter()
                            .any(|action| action.sacrifices && action.index == *index)
                    })
                    .take(count),
            );
            if chosen.len() == count {
                plan.discount_sacrifices
                    .extend(chosen.iter().map(|&index| self.battlefield[index].id));
                return Some(plan);
            }
            chosen.clear();
            // A different mana payment may leave enough creatures for the casting cost.
            let mut pay_reserved = |indices: &[usize]| {
                let mut plan = pay(indices, reduction(count))?;
                plan.discount_sacrifices
                    .extend(indices.iter().map(|&index| self.battlefield[index].id));
                Some(plan)
            };
            if let Some(plan) = super::payment::choose_cost_objects(
                &candidates,
                count,
                &mut chosen,
                &mut pay_reserved,
            ) {
                return Some(plan);
            }
        }
        None
    }

    pub(super) fn adjusted_spell_cost(
        &self,
        card: &Card,
        mut cost: ManaCost,
        extra: u32,
        limits: super::Restrictions,
    ) -> Option<(ManaCost, u32)> {
        let (increase, reduction) = self.spell_cost_modifiers(card, limits)?;
        let extra = extra.checked_add(increase)?;
        let off_extra = extra.min(reduction);
        cost.reduce_generic(u16::try_from(reduction - off_extra).unwrap_or(u16::MAX));
        Some((cost, extra - off_extra))
    }

    pub(super) fn spell_cost_modifiers(
        &self,
        card: &Card,
        limits: super::Restrictions,
    ) -> Option<(u32, u32)> {
        let mut increase = self
            .named_costs
            .iter()
            .filter(|fee| fee.spell != 0 && card.is_named(&fee.name))
            .try_fold(0u32, |sum, fee| sum.checked_add(u32::from(fee.spell)))?;
        let mut reduction = if card.domain_discount {
            (self.landwalk_qualities() & 31).count_ones()
        } else {
            0
        };
        if let Some(discount) = card.graveyard_discount {
            reduction = reduction.saturating_add(discount.amount(&self.graveyard, card.game_id));
        }
        reduction = reduction.saturating_add(
            self.discards_this_turn
                .saturating_mul(u32::from(card.discard_discount)),
        );
        for affinity in card.affinities.iter() {
            reduction = reduction.saturating_add(
                self.battlefield
                    .iter()
                    .filter(|b| affinity.matches(b))
                    .count() as u32,
            );
        }
        for rule in self.applicable_spell_costs.iter().filter(|r| {
            r.matches(self, card, limits) && (!r.controller_turn || !limits.opponents_turn)
        }) {
            let amount = match rule.amount {
                Amount::Fixed(n) => u32::from(n),
                Amount::OpponentsCardsDrawn(n) => n,
                Amount::ControlledPowerAtLeast(power) => self
                    .battlefield
                    .iter()
                    .filter(|b| b.power_toughness().is_some_and(|(p, _)| p >= power))
                    .count() as u32,
                Amount::CommanderCasts => self
                    .commanders
                    .iter()
                    .fold(0u32, |sum, c| sum.saturating_add(c.command_casts)),
            };
            if rule.increase {
                increase = increase.checked_add(amount)?;
            } else {
                reduction = reduction.saturating_add(amount);
            }
        }
        for effect in &self.command_zone {
            if let Some(super::player_effect::PlayerEffect::DiscountSpells { types, amount }) =
                effect.player_effect
                && card.core_type_mask() & types != 0
            {
                reduction = reduction.saturating_add(u32::from(amount));
            }
        }
        reduction = reduction.saturating_add(limits.cost_reduction);
        Some((increase, reduction))
    }
}
