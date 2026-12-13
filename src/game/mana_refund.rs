//! Interactive spell payments retain the payer and producing activation for every unit of mana.
use super::{
    Card, CastCosts, CastFrom, Game, Outcome, Player, Restrictions, Seat, SpellMana, Target,
    card_identity::CardId,
};
use crate::mana::{
    AbilityManaSource, Color, ManaCost, ManaSource, PoolMana, RestrictedMana, SpentMana,
};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Location {
    Floating,
    Spell,
    Spent,
}

#[derive(Clone, Copy)]
enum Mana {
    Ordinary(PoolMana),
    Restricted(RestrictedMana),
}
impl Mana {
    fn raw(self) -> PoolMana {
        match self {
            Self::Ordinary(m) => m,
            Self::Restricted(m) => m.mana,
        }
    }

    fn eligible(
        self,
        card: Option<&Card>,
        ability_source: Option<AbilityManaSource<'_, '_>>,
    ) -> bool {
        match self {
            Self::Ordinary(_) => true,
            Self::Restricted(m) => m.pays_for(card, ability_source),
        }
    }
}

#[derive(Clone, Copy)]
struct Unit {
    owner: Seat,
    mana: Mana,
    origin: Option<usize>,
    location: Location,
}

#[derive(Clone)]
struct Activation {
    payer: Seat,
    source: u64,
    undoable: bool,
    untaps_source: bool,
    fee: Vec<usize>,
}

#[derive(Clone, Copy)]
pub(super) struct Tender<'a> {
    caster: Seat,
    units: &'a [Unit],
}

fn source(index: usize, mana: u8) -> ManaSource {
    ManaSource {
        index,
        mana,
        taps: false,
        sacrifices: false,
        convoke: None,
        improvise: false,
    }
}

impl Tender<'_> {
    fn held(&self) -> impl Iterator<Item = (usize, &Unit)> {
        self.units
            .iter()
            .enumerate()
            .filter(|(_, u)| u.location == Location::Spell)
    }
    pub(super) fn len(self) -> usize {
        self.held().count()
    }
    pub(super) fn spend(
        self,
        player: &Player,
        cost: ManaCost,
        extra: u32,
        limits: Restrictions,
    ) -> Option<SpentMana> {
        let any_color =
            player.lattice_mana || player.battlefield.iter().any(|b| b.card.spend_as_any_color);
        let mut sources = Vec::new();
        let mut spent = SpentMana::default();
        for (i, u) in self.held() {
            if !u.mana.eligible(limits.spell, limits.ability_source(player)) {
                return None;
            }
            let raw = u.mana.raw();
            let mask = if u.owner != self.caster {
                if !limits.spell.is_some_and(|c| c.assist) {
                    return None;
                }
                crate::mana::MANA_ONLY
            } else if limits.spend_as_any_type {
                raw as u8 | 63
            } else if any_color {
                raw as u8 | 31
            } else {
                raw as u8
            };
            sources.push(source(i, mask));
            spent.record(raw);
            if let Mana::Restricted(r) = u.mana {
                spent.prevents_countering |= r.rule.prevents_countering;
            }
        }
        let paid = cost.select_payment(&sources, extra, 0)?;
        (paid.len() == sources.len()).then_some(spent)
    }
}

/// A unit from a particular pool or activation during this payment.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ManaUnit {
    payment: u64,
    index: usize,
}

static NEXT_PAYMENT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

/// Holds exclusive access to the game until the cast commits or the payment is canceled.
/// Dropping an unfinished payment has the same effect as canceling it.
pub struct SpellPayment<'g, 'a> {
    game: &'g mut Game<'a>,
    id: u64,
    caster: Seat,
    card: CardId,
    units: Vec<Unit>,
    activations: Vec<Activation>,
    committed: bool,
}

impl<'a> Game<'a> {
    pub fn begin_spell_payment(
        &mut self,
        caster: Seat,
        hand_index: usize,
    ) -> Result<SpellPayment<'_, 'a>, &'static str> {
        if self.outcome != Outcome::InProgress {
            return Err("game over");
        }
        let spell = self
            .player(caster)
            .hand
            .get(hand_index)
            .ok_or("missing spell")?;
        if spell.has_type("Land") {
            return Err("cannot cast a land");
        }
        let card = if let Some(id) = spell.game_id {
            id
        } else {
            let id = self.next_card_id();
            self.player_mut(caster).hand[hand_index].game_id = Some(id);
            id
        };
        self.deferring_payment_triggers = true;
        let mut payment = SpellPayment {
            game: self,
            id: NEXT_PAYMENT.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
            caster,
            card,
            units: Vec::new(),
            activations: Vec::new(),
            committed: false,
        };
        for seat in [Seat::One, Seat::Two] {
            payment.record_output(seat, (0, 0), None);
        }
        Ok(payment)
    }
}

impl<'a> SpellPayment<'_, 'a> {
    pub fn game(&self) -> &Game<'a> {
        self.game
    }

    pub fn floating(&self, owner: Seat) -> impl Iterator<Item = ManaUnit> + '_ {
        self.units.iter().enumerate().filter_map(move |(i, u)| {
            (u.owner == owner && u.location == Location::Floating).then_some(ManaUnit {
                payment: self.id,
                index: i,
            })
        })
    }
    pub fn color(&self, unit: ManaUnit) -> Option<Color> {
        if unit.payment != self.id {
            return None;
        }
        Color::from_unit(self.units.get(unit.index)?.mana.raw() as u8)
    }
    /// Whether the ability that produced this unit has reversible costs and output.
    pub fn from_undoable_ability(&self, unit: ManaUnit) -> bool {
        unit.payment == self.id
            && self
                .units
                .get(unit.index)
                .and_then(|u| u.origin)
                .is_some_and(|i| self.activations[i].undoable)
    }
    fn sync_pool(&mut self, owner: Seat) {
        let p = self.game.player_mut(owner);
        p.mana_pool.clear();
        p.restricted_mana_pool.clear();
        for u in self
            .units
            .iter()
            .filter(|u| u.owner == owner && u.location == Location::Floating)
        {
            match u.mana {
                Mana::Ordinary(m) => p.mana_pool.push(m),
                Mana::Restricted(m) => p.restricted_mana_pool.push(m),
            }
        }
    }
    fn record_output(
        &mut self,
        owner: Seat,
        before: (usize, usize),
        origin: Option<usize>,
    ) -> Vec<ManaUnit> {
        let start = self.units.len();
        let p = self.game.player(owner);
        let ordinary = p.mana_pool[before.0..].iter().copied().map(Mana::Ordinary);
        let restricted = p.restricted_mana_pool[before.1..]
            .iter()
            .copied()
            .map(Mana::Restricted);
        self.units
            .extend(ordinary.chain(restricted).map(|mana| Unit {
                owner,
                mana,
                origin,
                location: Location::Floating,
            }));
        (start..self.units.len())
            .map(|index| ManaUnit {
                payment: self.id,
                index,
            })
            .collect()
    }
    /// Activate a printed mana ability during payment. For a filter with a mana fee use
    /// activate_filter, which identifies the individual units spent on the fee.
    pub fn activate(
        &mut self,
        payer: Seat,
        id: u64,
        color: Color,
        sacrifice: Option<u64>,
    ) -> Result<Vec<ManaUnit>, &'static str> {
        self.activate_paying(payer, id, color, sacrifice, None)
    }

    /// Reveal chosen artifacts during payment. The announced spell cannot be revealed.
    pub fn activate_artifact_reveal_mana(
        &mut self,
        payer: Seat,
        source: u64,
        indices: &[usize],
    ) -> Result<Vec<ManaUnit>, &'static str> {
        let player = self.game.player(payer);
        if payer == self.caster
            && indices
                .iter()
                .any(|&i| player.hand.get(i).and_then(|c| c.game_id) == Some(self.card))
        {
            return Err("the announced spell cannot be revealed");
        }
        let before = (player.mana_pool.len(), player.restricted_mana_pool.len());
        self.game
            .activate_artifact_reveal_mana(payer, source, indices)?;
        Ok(self.record_output(payer, before, None))
    }

    pub fn activate_tapping_creature(
        &mut self,
        payer: Seat,
        id: u64,
        color: Color,
        helper: u64,
    ) -> Result<Vec<ManaUnit>, &'static str> {
        self.activate_paying(payer, id, color, None, Some(helper))
    }

    fn activate_paying(
        &mut self,
        payer: Seat,
        id: u64,
        color: Color,
        sacrifice: Option<u64>,
        helper: Option<u64>,
    ) -> Result<Vec<ManaUnit>, &'static str> {
        let p = self.game.player(payer);
        let b = p
            .battlefield
            .iter()
            .find(|b| b.id == id)
            .ok_or("missing mana source")?;
        if color == Color::Colorless
            && helper.is_none()
            && sacrifice.is_none()
            && b.card.dynamic_mana == Some(crate::mana::DynamicMana::RevealHandArtifacts)
        {
            let exclusion = (payer == self.caster)
                .then(|| p.hand.iter().position(|c| c.game_id == Some(self.card)))
                .flatten();
            let indices: Vec<_> = p.artifacts_in_hand(exclusion).collect();
            return self.activate_artifact_reveal_mana(payer, id, &indices);
        }
        let has_printed_output = p
            .effective_abilities(&b.card)
            .any(|a| a.colors & (1 << color as u8) != 0 && a.can_pay_counters(b));
        if b.card.hand_discard_mana.is_some() && !has_printed_output {
            return Err("this mana ability requires priority");
        }
        if helper.is_none() && sacrifice.is_none() && !has_printed_output {
            let filter = p
                .effective_mana_filters(&b.card)
                .enumerate()
                .find(|(_, f)| {
                    (f.counted.is_some() || f.untaps_source || f.requires_max_speed)
                        && f.output.colors() & (1 << color as u8) != 0
                });
            if let Some((i, filter)) = filter {
                let n = filter.output_for(p.battlefield.iter()).amount();
                return self.activate_filter(payer, id, i, &vec![color; n]);
            }
        }
        let before = (p.mana_pool.len(), p.restricted_mana_pool.len());
        let undoable = self
            .game
            .activate_mana_paying(payer, id, color, sacrifice, helper)?;
        let origin = self.activations.len();
        self.activations.push(Activation {
            payer,
            source: id,
            undoable,
            untaps_source: false,
            fee: Vec::new(),
        });
        Ok(self.record_output(payer, before, Some(origin)))
    }

    /// Pay the filter's cost with floated mana. Its sources can themselves be filters.
    pub fn activate_filter(
        &mut self,
        payer: Seat,
        id: u64,
        ability: usize,
        colors: &[Color],
    ) -> Result<Vec<ManaUnit>, &'static str> {
        let p = self.game.player(payer);
        let body = p
            .battlefield
            .iter()
            .find(|b| b.id == id)
            .ok_or("missing mana source")?;
        let filter = p
            .effective_mana_filters(&body.card)
            .nth(ability)
            .ok_or("missing mana ability")?;
        let undoable = !filter.sacrifice_source
            && !filter.exerts_source
            && filter.storage.is_none()
            && filter.counted.is_none()
            && (!filter.untaps_source || body.stun_counters == 0)
            && p.bonus_mana(&body.card, filter.taps()).next().is_none();
        let untaps_source = filter.untaps_source;
        let any_color = p.lattice_mana || p.battlefield.iter().any(|b| b.card.spend_as_any_color);
        let candidates: Vec<_> = self
            .floating(payer)
            .filter_map(|u| {
                let m = self.units[u.index].mana;
                m.eligible(None, Some(AbilityManaSource::Battlefield(&body.card)))
                    .then(|| {
                        let mask = m.raw() as u8;
                        source(u.index, if any_color { mask | 31 } else { mask })
                    })
            })
            .collect();
        let Some(payment) = filter.fee.select_payment(&candidates, 0, 0) else {
            // Use the ordinary tap-source planner when the fee cannot yet be paid from the pool.
            // Other producers (including nested filters) may be activated explicitly before this call.
            let offset = self.units.len();
            let mut available = candidates;
            available.extend(
                p.mana_sources()
                    .filter(|s| {
                        s.taps
                            && !s.sacrifices
                            && (!filter.taps() || p.battlefield[s.index].id != id)
                    })
                    .map(|s| ManaSource {
                        index: s.index + offset,
                        ..s
                    }),
            );
            let paid = filter
                .fee
                .select_payment(&available, 0, 0)
                .ok_or("insufficient mana for filter; activate fee sources first")?;
            let taps: Vec<_> = paid
                .into_iter()
                .filter(|p| p.index >= offset)
                .map(|a| {
                    let color = Color::from_unit(a.mana_spent).ok_or("invalid tap payment")?;
                    Ok((p.battlefield[a.index - offset].id, color))
                })
                .collect::<Result<_, &'static str>>()?;
            // Validate every tap and the chosen output before changing the live payment.
            let mut board = self.game.clone();
            let mut trial = SpellPayment {
                game: &mut board,
                id: self.id,
                caster: self.caster,
                card: self.card,
                units: self.units.clone(),
                activations: self.activations.clone(),
                committed: true,
            };
            for (land, color) in taps {
                trial.activate(payer, land, color, None)?;
            }
            let output = trial.activate_filter(payer, id, ability, colors)?;
            self.units = std::mem::take(&mut trial.units);
            self.activations = std::mem::take(&mut trial.activations);
            drop(trial);
            self.game.commit_game_copy(board);
            return Ok(output);
        };
        let fee: Vec<_> = payment.into_iter().map(|p| p.index).collect();
        let mut ordinary = Vec::new();
        let mut restricted = Vec::new();
        for unit in self.floating(payer).filter(|u| !fee.contains(&u.index)) {
            match self.units[unit.index].mana {
                Mana::Ordinary(m) => ordinary.push(m),
                Mana::Restricted(m) => restricted.push(m),
            }
        }
        let before = (ordinary.len(), restricted.len());
        self.game
            .activate_filter_with_floating(payer, id, ability, colors, ordinary, restricted)?;
        for &unit in &fee {
            self.units[unit].location = Location::Spent;
        }
        let origin = self.activations.len();
        self.activations.push(Activation {
            payer,
            source: id,
            undoable,
            untaps_source,
            fee,
        });
        Ok(self.record_output(payer, before, Some(origin)))
    }

    /// Move these physical mana units toward the spell. All indices must be distinct and floating.
    pub fn pay(&mut self, units: &[ManaUnit]) -> Result<(), &'static str> {
        if !units.is_empty()
            && self
                .game
                .player(self.caster)
                .hand
                .iter()
                .any(|card| card.game_id == Some(self.card) && card.prohibits_mana_for_cast)
        {
            return Err("cannot spend mana to cast this spell");
        }
        for (i, u) in units.iter().enumerate() {
            if u.payment != self.id
                || !self
                    .units
                    .get(u.index)
                    .is_some_and(|v| v.location == Location::Floating)
                || units[..i].contains(u)
            {
                return Err("mana unit is unavailable");
            }
        }
        for u in units {
            self.units[u.index].location = Location::Spell;
        }
        for payer in [Seat::One, Seat::Two] {
            self.sync_pool(payer);
        }
        Ok(())
    }
    fn source(&self) -> Result<CastFrom, &'static str> {
        self.game
            .player(self.caster)
            .hand
            .iter()
            .position(|c| c.game_id == Some(self.card))
            .map(CastFrom::Hand)
            .ok_or("spell left hand during payment")
    }
    fn costs(&self, x: u16) -> CastCosts<'_> {
        CastCosts {
            tender: Some(Tender {
                caster: self.caster,
                units: &self.units,
            }),
            x,
            mana: SpellMana::Printed,
            ..Default::default()
        }
    }
    pub fn can_cast(&self, target: Target, x: u16) -> bool {
        let costs = self.costs(x);
        self.source()
            .and_then(|s| self.game.payment_for_cast(self.caster, s, target, costs))
            .is_ok_and(|p| costs.tender.is_some_and(|t| t.len() == p.tendered))
    }
    pub fn cast(mut self, target: Target, x: u16) -> Result<(), &'static str> {
        let mut next = self.game.clone();
        next.commit_cast(
            self.caster,
            self.source()?,
            target,
            self.costs(x),
            |_, _| {},
        )?;
        next.deferring_payment_triggers = false;
        next.stack_pending_triggers();
        self.game.commit_game_copy(next);
        self.committed = true;
        Ok(())
    }
    pub fn cancel(self) {}
}

impl Drop for SpellPayment<'_, '_> {
    fn drop(&mut self) {
        if self.committed {
            return;
        }
        let mut refund = vec![false; self.activations.len()];
        for u in &mut self.units {
            if u.location == Location::Spell {
                u.location = Location::Floating;
                if let Some(a) = u.origin {
                    refund[a] = true;
                }
            }
        }
        // A producer can be undone only after *all* of its output is available again.
        // Fee payments are reversed only if the ability that consumed them was reversed.
        for (i, a) in self.activations.iter().enumerate().rev() {
            if !refund[i]
                || !a.undoable
                || self
                    .units
                    .iter()
                    .any(|u| u.origin == Some(i) && u.location != Location::Floating)
            {
                continue;
            }
            let Some(b) = self.game.players[a.payer as usize]
                .battlefield
                .iter_mut()
                .find(|b| b.id == a.source)
            else {
                continue;
            };
            let old_taps = self.game.events.fortified_taps.len();
            b.set_tapped(a.untaps_source, &mut self.game.events);
            if a.untaps_source {
                self.game.events.fortified_taps.truncate(old_taps);
            } else if let Some(card) = b.card.game_id {
                self.game
                    .events
                    .fortified_taps
                    .retain(|(land, _)| *land != card);
            }
            for u in self.units.iter_mut().filter(|u| u.origin == Some(i)) {
                u.location = Location::Spent;
            }
            for &id in &a.fee {
                let u = &mut self.units[id];
                u.location = Location::Floating;
                if let Some(parent) = u.origin {
                    refund[parent] = true;
                }
            }
        }
        for seat in [Seat::One, Seat::Two] {
            self.sync_pool(seat);
        }
        self.game.deferring_payment_triggers = false;
        self.game.stack_pending_triggers();
    }
}
