//! A split instant or sorcery has combined characteristics until a half is cast.
use super::{Card, CastCosts, CastFrom, Game, Seat, SpellMana, Target, omen::Face};
use std::sync::Arc;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Half {
    Left,
    Right,
}

impl Half {
    pub(crate) const ALL: [Self; 2] = [Self::Left, Self::Right];
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SplitCard<'a> {
    name: String,
    halves: [Card<'a>; 2],
}

impl<'a> Card<'a> {
    pub(crate) fn split_card(script: &'a str, left: Self, right: Self) -> Result<Self, String> {
        let valid_type = |c: &Self| matches!(c.types, "Instant" | "Sorcery");
        if !valid_type(&left) || !valid_type(&right) {
            return Err("unsupported split spell type".into());
        }
        let mut card = Self::plain(left.name);
        card.script = script;
        card.colors = left.colors | right.colors;
        card.types = if left.types == right.types {
            left.types
        } else {
            "Instant Sorcery"
        };
        card.cost = left
            .cost
            .combined(right.cost)
            .ok_or("split mana cost overflow")?;
        card.omen = Some(Face::Split(Arc::new(SplitCard {
            name: format!("{} // {}", left.name, right.name),
            halves: [left, right],
        })));
        Ok(card)
    }

    pub fn split_half(&self, half: Half) -> Option<&Self> {
        let Some(Face::Split(split)) = &self.omen else {
            return None;
        };
        Some(&split.halves[half as usize])
    }

    pub(super) fn split_name(&self) -> Option<&str> {
        match &self.omen {
            Some(Face::Split(split)) => Some(&split.name),
            _ => None,
        }
    }

    pub(super) fn split_mana_value(&self) -> Option<u32> {
        match &self.omen {
            Some(Face::Split(split)) => {
                Some(split.halves.iter().map(Self::printed_mana_value).sum())
            }
            _ => None,
        }
    }
}

impl Game<'_> {
    pub(crate) fn select_split_half(
        &mut self,
        seat: Seat,
        source: CastFrom,
        half: Half,
    ) -> Result<(), &'static str> {
        self.with_source_slot(seat, source, |card| {
            let spell = card
                .split_half(half)
                .ok_or("missing split spell half")?
                .clone();
            card.set_spell_face(spell, Face::SplitSpell);
            Ok(())
        })
    }

    pub fn cast_split_spell(
        &mut self,
        seat: Seat,
        source: CastFrom,
        half: Half,
        target: Target,
        x: u16,
        mana: SpellMana,
    ) -> Result<(), &'static str> {
        self.commit_split_spell(
            seat,
            source,
            half,
            target,
            CastCosts {
                x,
                mana,
                ..Default::default()
            },
        )
    }

    pub fn cast_split_dividing_damage(
        &mut self,
        seat: Seat,
        source: CastFrom,
        half: Half,
        shares: &[(Target, u16)],
    ) -> Result<(), &'static str> {
        self.commit_split_spell(
            seat,
            source,
            half,
            shares.first().map_or(Target::None, |s| s.0),
            CastCosts {
                division: Some(shares),
                ..Default::default()
            },
        )
    }

    fn commit_split_spell(
        &mut self,
        seat: Seat,
        source: CastFrom,
        half: Half,
        target: Target,
        costs: CastCosts,
    ) -> Result<(), &'static str> {
        self.select_split_half(seat, source, half)?;
        let result = self.commit_cast(seat, source, target, costs, |_, _| {});
        if result.is_err() {
            self.restore_spell_face(seat, source);
        }
        result
    }
}
