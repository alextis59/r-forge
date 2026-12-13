//! Blitz can be printed on a card or granted to a creature spell by a battlefield effect.
use super::{
    Card, CastCosts, CastFrom, Destination, Game, InPlay, ManaCost, Phase, Player, Seat, SpellMana,
    Target,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BlitzOrigin {
    Printed,
    Granted,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PermanentCastCost {
    pub mana: ManaCost,
    pub life: u16,
    pub discard: usize,
}

pub type BlitzCost = PermanentCastCost;

impl PermanentCastCost {
    pub(crate) fn parse(text: &str) -> Result<Self, String> {
        let (mana, life, discard) = if let Some(raw) = text.strip_suffix(" PayLife<2>") {
            (raw, 2, 0)
        } else if let Some(raw) = text.strip_suffix(" Discard<1/Card>") {
            (raw, 0, 1)
        } else {
            (text, 0, 0)
        };
        Ok(Self {
            mana: mana.parse()?,
            life,
            discard,
        })
    }
}

impl SpellMana {
    pub(super) fn end_step_destination(self) -> Option<Destination> {
        match self {
            Self::Dash => Some(Destination::Hand),
            Self::Warp => Some(Destination::Exile),
            Self::Blitz(_) => Some(Destination::Graveyard),
            _ => None,
        }
    }

    pub(super) fn printed_permanent_cost<'c>(
        self,
        card: &'c Card,
    ) -> Option<&'c PermanentCastCost> {
        match self {
            Self::Blitz(BlitzOrigin::Printed) => card.blitz_cost.as_deref(),
            Self::Warp => card.warp_cost.as_deref(),
            _ => None,
        }
    }

    pub(super) fn extra_discard(self, card: &Card) -> usize {
        self.printed_permanent_cost(card)
            .map_or(0, |cost| cost.discard)
    }
}

impl InPlay<'_> {
    pub fn was_dashed(&self) -> bool {
        matches!(self.delayed_cast, Some((_, SpellMana::Dash)))
    }
    pub fn was_blitzed(&self) -> bool {
        matches!(self.delayed_cast, Some((_, SpellMana::Blitz(_))))
    }
    pub fn blitz_instances(&self) -> usize {
        usize::from(self.card.blitz_cost.is_some())
            + usize::from(matches!(
                self.delayed_cast,
                Some((_, SpellMana::Blitz(BlitzOrigin::Granted)))
            ))
    }
    pub(super) fn draws_on_blitz_death(&self) -> bool {
        self.ability_loss_timestamp() == 0 && self.was_blitzed() && self.blitz_instances() > 0
    }
    pub(crate) fn has_end_step_cast_trigger(&self) -> bool {
        self.delayed_cast.is_some()
    }
}

impl Player<'_> {
    pub(super) fn grants_blitz(&self, card: &Card, x: u16) -> bool {
        if !self.seen_blitz_grant || !card.has_type("Creature") || card.no_mana_cost {
            return false;
        }
        let value = card.printed_mana_value() + u32::from(x) * u32::from(card.cost.x_symbols);
        self.battlefield
            .iter()
            .any(|b| b.card.grant_blitz_minimum.is_some_and(|min| value >= min))
    }
}
impl CastFrom {
    pub(crate) fn card_for_mana<'g, 'a>(
        self,
        game: &'g Game<'a>,
        seat: Seat,
        mana: SpellMana,
    ) -> Option<&'g Card<'a>> {
        self.card_in(game, seat).or_else(|| {
            if let (Self::Graveyard(id), SpellMana::Blitz(_)) = (self, mana) {
                game.player(seat)
                    .graveyard
                    .iter()
                    .find(|c| c.graveyard_id == Some(id) && c.blitz_from_graveyard)
            } else {
                None
            }
        })
    }
}

impl Game<'_> {
    pub(crate) fn graveyard_blitz_sources(
        &self,
        seat: Seat,
    ) -> impl Iterator<Item = CastFrom> + '_ {
        let p = self.player(seat);
        p.graveyard
            .iter()
            .filter(|c| c.blitz_from_graveyard && !p.may_recast(c))
            .filter_map(|c| c.graveyard_id.map(CastFrom::Graveyard))
    }

    pub(super) fn blitz_cost_for(
        &self,
        seat: Seat,
        card: &Card,
        origin: BlitzOrigin,
        x: u16,
    ) -> Option<BlitzCost> {
        match origin {
            BlitzOrigin::Printed => card.blitz_cost.as_deref().copied(),
            BlitzOrigin::Granted if self.player(seat).grants_blitz(card, x) => Some(BlitzCost {
                mana: card.cost,
                life: 0,
                discard: 0,
            }),
            _ => None,
        }
    }

    pub(crate) fn blitz_plays(
        &self,
        seat: Seat,
        source: CastFrom,
        card: &Card,
    ) -> impl Iterator<Item = crate::duel::PriorityPlay> {
        [BlitzOrigin::Printed, BlitzOrigin::Granted]
            .into_iter()
            .filter_map(move |origin| {
                if origin == BlitzOrigin::Printed && card.blitz_cost.is_none()
                    || origin == BlitzOrigin::Granted && !self.player(seat).seen_blitz_grant
                {
                    return None;
                }
                let mana = SpellMana::Blitz(origin);
                let symbols = match origin {
                    BlitzOrigin::Printed => card.blitz_cost.as_deref()?.mana.x_symbols,
                    BlitzOrigin::Granted => card.cost.x_symbols,
                };
                let max_x = if symbols == 0 {
                    0
                } else {
                    u16::try_from(self.player(seat).mana_bound(false, false) / usize::from(symbols))
                        .unwrap_or(u16::MAX)
                };
                (0..=max_x)
                    .rev()
                    .find(|&x| {
                        self.payment_for_cast(
                            seat,
                            source,
                            Target::None,
                            CastCosts {
                                mana,
                                x,
                                ai: true,
                                ..Default::default()
                            },
                        )
                        .is_ok()
                    })
                    .map(|x| crate::duel::PriorityPlay::Blitz { source, origin, x })
            })
    }
    pub(crate) fn preferred_blitz(&self, seat: Seat) -> Option<crate::duel::PriorityPlay> {
        if self.active != seat || self.phase != Phase::Main1 {
            return None;
        }
        self.alternative_cast_sources(seat)
            .chain(self.graveyard_blitz_sources(seat))
            .find_map(|source| {
                let card =
                    source.card_for_mana(self, seat, SpellMana::Blitz(BlitzOrigin::Printed))?;
                self.blitz_plays(seat, source, card).next()
            })
    }
    pub(super) fn resolve_delayed_cast(
        &mut self,
        controller: Seat,
        spell: u64,
        to: Destination,
    ) -> Result<(), &'static str> {
        for seat in [Seat::One, Seat::Two] {
            if to == Destination::Graveyard && seat != controller {
                continue;
            }
            if let Some(body) = self
                .player(seat)
                .battlefield
                .iter()
                .find(|b| b.delayed_cast.is_some_and(|(id, _)| id == spell))
            {
                let id = body.id;
                if to != Destination::Exile {
                    return self.move_from_battlefield(seat, id, to);
                }
                let owner = body.card.owner.unwrap_or(seat);
                let physical = body.card.game_id;
                let name = body.card.name;
                let edition = body.card.edition;
                let first = self.player(owner).next_exile;
                self.move_from_battlefield(seat, id, to)?;
                if let Some(physical) = physical
                    && let Some(exile_id) = self
                        .player(owner)
                        .exile
                        .iter()
                        .find(|c| !c.is_token && c.game_id == Some(physical))
                        .and_then(|c| c.exile_id)
                        .filter(|&id| id >= first)
                {
                    self.add_source_effect(
                        owner,
                        super::player_effect::PlayerEffect::Warped {
                            exile_id,
                            turn: self.turn,
                        },
                        Some((name, physical)),
                        edition,
                    );
                    self.player_mut(owner).has_granted_exile = true;
                }
                return Ok(());
            }
        }
        Ok(())
    }
}
