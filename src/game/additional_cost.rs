use super::{CastCosts, CastFrom, Game, ManaCost, Seat, SpellMana, Target};

/// One of the mandatory payments printed by Forge's AlternateAdditionalCost keyword.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AdditionalCost<'a> {
    Life(u16),
    Discard(u16),
    Mana(&'a str),
}

impl<'a> AdditionalCost<'a> {
    pub(crate) fn parse_options(raw: &'a str) -> Result<Box<[Self]>, String> {
        let options = raw
            .split(':')
            .map(|s| {
                if let Some(n) = crate::spell_script::life_cost(s) {
                    return Ok(Self::Life(n));
                }
                if let Some(n) = s
                    .strip_prefix("Discard<")
                    .and_then(|s| s.strip_suffix("/Card>"))
                {
                    return n
                        .parse::<u16>()
                        .ok()
                        .filter(|n| *n > 0)
                        .map(Self::Discard)
                        .ok_or_else(|| "invalid additional discard cost".to_string());
                }
                let cost: ManaCost = s.parse()?;
                if s.is_empty() || cost.x_symbols != 0 {
                    return Err("unsupported alternate additional cost".into());
                }
                Ok(Self::Mana(s))
            })
            .collect::<Result<Box<[_]>, String>>()?;
        if options.len() < 2 {
            return Err("expected two additional cost options".into());
        }
        Ok(options)
    }

    pub(super) fn discards(self) -> usize {
        if let Self::Discard(n) = self {
            usize::from(n)
        } else {
            0
        }
    }
    pub(super) fn life(self) -> u16 {
        if let Self::Life(n) = self { n } else { 0 }
    }
}

impl Game<'_> {
    pub(crate) fn additional_cost_plays(
        &self,
        caster: Seat,
        source: CastFrom,
        target: Target,
        card: &super::Card,
    ) -> Vec<crate::duel::PriorityPlay> {
        (0..card.additional_costs.len())
            .filter(|&option| {
                self.payment_for_cast(
                    caster,
                    source,
                    target,
                    CastCosts {
                        ai: true,
                        additional_choice: Some(option),
                        ..Default::default()
                    },
                )
                .is_ok()
            })
            .map(|option| crate::duel::PriorityPlay::CastWithAdditional {
                source,
                target,
                option,
            })
            .collect()
    }
    pub(crate) fn cast_additional_for_ai(
        &mut self,
        caster: Seat,
        source: CastFrom,
        target: Target,
        option: usize,
    ) -> Result<(), &'static str> {
        self.commit_cast(
            caster,
            source,
            target,
            CastCosts {
                ai: true,
                additional_choice: Some(option),
                ..Default::default()
            },
            |_, _| {},
        )
    }

    /// Select a printed additional cost by index. Hand indices refer to the hand before casting.
    pub fn cast_with_additional_cost(
        &mut self,
        caster: Seat,
        source: CastFrom,
        target: Target,
        mana: SpellMana,
        option: usize,
        discards: Option<&[usize]>,
    ) -> Result<(), &'static str> {
        self.commit_cast(
            caster,
            source,
            target,
            CastCosts {
                additional_choice: Some(option),
                discards,
                mana,
                ..Default::default()
            },
            |_, _| {},
        )
    }
}
