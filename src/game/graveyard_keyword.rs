//! Casting keywords whose alternative cost carries a stack-to-exile replacement.
use super::{Card, CastCosts, CastFrom, Game, ManaCost, Player, Seat, Target};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct EscapeGrant<'a> {
    pub kind: &'a str,
    pub exiles: u16,
    pub command_zone: bool,
}

impl EscapeGrant<'_> {
    pub(super) fn applies(self, card: &Card) -> bool {
        card.has_spell_ability()
            && !card.no_mana_cost
            && !card.is_land()
            && (self.kind == "Card" || card.has_type(self.kind))
    }
}

impl<'a> Player<'a> {
    pub(super) fn escape_grants(&self) -> impl Iterator<Item = EscapeGrant<'a>> + '_ {
        self.battlefield
            .iter()
            .filter_map(|b| b.card.escape_grant.filter(|grant| !grant.command_zone))
            .chain(
                self.command_zone
                    .iter()
                    .filter_map(|card| card.escape_grant.filter(|grant| grant.command_zone)),
            )
    }
}

pub(super) fn graveyard_exile_priority(card: &Card) -> (bool, i64) {
    (
        card.escape.is_some() || card.flashback_mana.is_some() || card.dredge.is_some(),
        crate::state_evaluator::deploy_value(card),
    )
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum GraveyardKeyword {
    Flashback,
    BeamMeUp,
    Harmonize,
}
impl GraveyardKeyword {
    pub fn description(self) -> &'static str {
        match self {
            Self::Flashback => "Flashback",
            Self::BeamMeUp => "Beam me up",
            Self::Harmonize => "Harmonize",
        }
    }
    pub fn valid_stack_sa(self) -> &'static str {
        match self {
            Self::Flashback => "Spell.Flashback+castKeyword",
            Self::BeamMeUp => "Spell.BeamMeUp+castKeyword",
            Self::Harmonize => "Spell.Harmonize+castKeyword",
        }
    }
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CreatureCastCost {
    BeamUp(u64),
    Harmonize(Option<u64>),
}
impl CreatureCastCost {
    pub fn creature(self) -> Option<u64> {
        match self {
            Self::BeamUp(id) => Some(id),
            Self::Harmonize(id) => id,
        }
    }
    pub fn keyword(self) -> GraveyardKeyword {
        match self {
            Self::BeamUp(_) => GraveyardKeyword::BeamMeUp,
            Self::Harmonize(_) => GraveyardKeyword::Harmonize,
        }
    }
}
impl Card<'_> {
    pub fn graveyard_keyword_cost(&self, keyword: GraveyardKeyword) -> Option<ManaCost> {
        if keyword == GraveyardKeyword::Flashback {
            return self.flashback_mana;
        }
        self.creature_cast
            .as_deref()
            .and_then(|&(kind, mana)| (kind == keyword).then_some(mana))
    }
    pub fn exile_replacements(&self) -> impl Iterator<Item = GraveyardKeyword> {
        self.creature_cast
            .as_deref()
            .map(|&(kind, _)| kind)
            .into_iter()
            .chain(
                (self.flashback_mana.is_some()
                    || self.flashback_sacrifice
                    || self.flashback_three_creatures)
                    .then_some(GraveyardKeyword::Flashback),
            )
    }
    pub(super) fn exiles_keyword_spell(&self, cast: Option<GraveyardKeyword>) -> bool {
        cast.is_some_and(|kind| self.exile_replacements().any(|rule| rule == kind))
    }
}
impl CastFrom {
    pub(super) fn is_escape(self) -> bool {
        matches!(self, Self::Escape { .. } | Self::GrantedEscape { .. })
    }

    pub(super) fn escape_payment(self, card: &Card) -> Option<(Seat, u64, u16)> {
        match self {
            Self::Escape { owner, id } => {
                card.escape.as_deref().map(|&(_, count)| (owner, id, count))
            }
            Self::GrantedEscape { owner, id, exiles } => Some((owner, id, exiles)),
            _ => None,
        }
    }

    pub fn graveyard_keyword(self) -> Option<GraveyardKeyword> {
        if let Self::CreatureGraveyard { cost, .. } = self {
            Some(cost.keyword())
        } else {
            self.is_flashback().then_some(GraveyardKeyword::Flashback)
        }
    }
}
impl Game<'_> {
    /// Escape payments select distinct visits to the caster's graveyard.
    pub fn cast_escape(
        &mut self,
        caster: Seat,
        owner: Seat,
        spell: u64,
        target: Target,
        exiles: &[u64],
    ) -> Result<(), &'static str> {
        self.cast_escape_from(
            caster,
            CastFrom::Escape { owner, id: spell },
            target,
            0,
            exiles,
        )
    }

    /// Cast a graveyard spell using the selected printed or granted escape cost.
    pub fn cast_escape_from(
        &mut self,
        caster: Seat,
        source: CastFrom,
        target: Target,
        x: u16,
        exiles: &[u64],
    ) -> Result<(), &'static str> {
        if !source.is_escape() {
            return Err("expected a cast using escape");
        }
        self.commit_cast(
            caster,
            source,
            target,
            CastCosts {
                x,
                escape_exiles: Some(exiles),
                ..Default::default()
            },
            |_, _| {},
        )
    }

    pub(super) fn check_escape_payment(
        &self,
        caster: Seat,
        owner: Seat,
        spell: u64,
        count: u16,
        selected: Option<&[u64]>,
    ) -> Result<(), &'static str> {
        let yard = &self.player(caster).graveyard;
        if yard.len().saturating_sub(usize::from(owner == caster)) < usize::from(count) {
            return Err("insufficient cards for escape");
        }
        if let Some(chosen) = selected
            && (chosen.len() != usize::from(count)
                || chosen.iter().enumerate().any(|(i, id)| {
                    (owner == caster && *id == spell)
                        || chosen[..i].contains(id)
                        || !yard.iter().any(|c| c.graveyard_id == Some(*id))
                }))
        {
            return Err("invalid escape payment");
        }
        Ok(())
    }

    pub(super) fn choose_escape_payment(
        &self,
        caster: Seat,
        owner: Seat,
        spell: u64,
        count: u16,
        excluded: &[u64],
    ) -> Vec<u64> {
        let yard = &self.player(caster).graveyard;
        let mut candidates: Vec<_> = yard
            .iter()
            .filter_map(|c| {
                let id = c
                    .graveyard_id
                    .filter(|&id| (owner != caster || id != spell) && !excluded.contains(&id))?;
                Some((graveyard_exile_priority(c), id))
            })
            .collect();
        candidates.sort_by_key(|(score, _)| *score);
        candidates
            .into_iter()
            .take(usize::from(count))
            .map(|(_, id)| id)
            .collect()
    }
    pub(super) fn creature_cast_power(
        &self,
        seat: Seat,
        index: usize,
        cost: CreatureCastCost,
    ) -> Option<u16> {
        let b = self.player(seat).battlefield.get(index)?;
        let (power, _) = b.power_toughness()?;
        match cost {
            CreatureCastCost::Harmonize(_) if b.tapped => None,
            CreatureCastCost::BeamUp(_) if self.cannot_beam_up(seat, b.id) => None,
            _ => Some(power),
        }
    }
    pub(super) fn graveyard_keyword_options(
        &self,
        caster: Seat,
        owner: Seat,
        card: &Card,
        escape_grants: &[EscapeGrant<'_>],
    ) -> Vec<CastFrom> {
        let mut sources = Vec::new();
        let Some(id) = card.graveyard_id else {
            return sources;
        };
        if self.another_player_has_trance(caster)
            || owner != caster && !self.player(caster).has_trance()
        {
            return sources;
        }
        if card.escape.is_some() {
            sources.push(CastFrom::Escape { owner, id });
        }
        for grant in escape_grants.iter().filter(|grant| grant.applies(card)) {
            let source = CastFrom::GrantedEscape {
                owner,
                id,
                exiles: grant.exiles,
            };
            if !sources.contains(&source) {
                sources.push(source);
            }
        }
        let Some(&(keyword, _)) = card.creature_cast.as_deref() else {
            return sources;
        };
        let source = |cost| CastFrom::CreatureGraveyard { owner, id, cost };
        if keyword == GraveyardKeyword::Harmonize {
            sources.push(source(CreatureCastCost::Harmonize(None)));
        }
        for (index, b) in self.player(caster).battlefield.iter().enumerate() {
            let cost = match keyword {
                GraveyardKeyword::BeamMeUp => CreatureCastCost::BeamUp(b.id),
                GraveyardKeyword::Harmonize => CreatureCastCost::Harmonize(Some(b.id)),
                GraveyardKeyword::Flashback => continue,
            };
            if self.creature_cast_power(caster, index, cost).is_some() {
                sources.push(source(cost));
            }
        }
        sources
    }
    pub(crate) fn graveyard_keyword_casts(
        &self,
        caster: Seat,
    ) -> impl Iterator<Item = CastFrom> + '_ {
        self.seat_order_from(caster)
            .filter(move |&owner| owner == caster || self.player(caster).has_trance())
            .flat_map(move |owner| {
                let player = self.player(owner);
                let grants: Vec<_> = player.escape_grants().collect();
                player.graveyard.iter().flat_map(move |card| {
                    if grants.is_empty() && card.creature_cast.is_none() && card.escape.is_none() {
                        Vec::new()
                    } else {
                        self.graveyard_keyword_options(caster, owner, card, &grants)
                    }
                })
            })
    }
}
