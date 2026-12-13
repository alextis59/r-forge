//! Battlefield effects can replace the printed cost of a spell with an independent zone permission.
use super::{
    Card, CastFrom, Destination, Game, Outcome, Seat, SpellMana,
    counters::{Counters, Recipient},
    depths::PermanentRef,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AlternateMana {
    TimeCounters,
    FirstSpell,
    ForeignAtMost(u16),
}

impl CastFrom {
    pub(super) fn accepts_alternate_mana(self) -> bool {
        matches!(
            self,
            Self::Hand(_)
                | Self::LibraryTop
                | Self::Command(_)
                | Self::Graveyard(_)
                | Self::GrantedExile { .. }
                | Self::EffectGraveyard(super::commander::GraveyardPlay { free: false, .. })
                | Self::EffectExile(super::commander::ExileCast {
                    permission: super::commander::ExilePermission::Printed,
                    ..
                })
                | Self::OtherGraveyard {
                    cost: super::GraveyardCost::Printed,
                    ..
                }
        )
    }
}

impl Game<'_> {
    pub(crate) fn alternative_cast_sources(
        &self,
        seat: Seat,
    ) -> impl Iterator<Item = CastFrom> + '_ {
        let p = self.player(seat);
        (0..p.hand.len())
            .map(CastFrom::Hand)
            .chain((0..p.command_zone.len()).map(CastFrom::Command))
            .chain(
                p.graveyard
                    .iter()
                    .filter(|c| p.may_recast(c))
                    .filter_map(|c| c.graveyard_id.map(CastFrom::Graveyard)),
            )
            .chain(self.foreign_graveyard_casts(seat))
            .chain(self.granted_exile_sources(seat))
            .chain(std::iter::once(CastFrom::LibraryTop))
    }
    fn alternate_sources<'g>(
        &'g self,
        caster: Seat,
        source: CastFrom,
        card: &'g Card,
    ) -> impl Iterator<Item = (PermanentRef, bool)> + 'g {
        let basic = source.accepts_alternate_mana();
        let owner = card.owner.unwrap_or(source.zone_owner(caster));
        [caster, caster.opponent()]
            .into_iter()
            .filter(move |&seat| basic && self.player(seat).has_alternate_mana)
            .flat_map(move |seat| {
                self.player(seat)
                    .battlefield
                    .iter()
                    .filter_map(move |host| {
                        let limited = match host.card.alternate_mana {
                            Some(AlternateMana::TimeCounters)
                                if caster == seat
                                    && host.alternate_mana_turn != Some(self.turn)
                                    && card.printed_mana_value()
                                        <= u32::from(host.card.time_counters) =>
                            {
                                true
                            }
                            Some(AlternateMana::ForeignAtMost(max))
                                if caster == seat
                                    && owner != caster
                                    && host.alternate_mana_turn != Some(self.turn)
                                    && card.printed_mana_value() <= u32::from(max) =>
                            {
                                true
                            }
                            Some(AlternateMana::FirstSpell)
                                if self.active == caster
                                    && owner == caster
                                    && self.player(caster).cast_counts.all == 0 =>
                            {
                                false
                            }
                            _ if host.card.free_hand_spells
                                && caster == seat
                                && owner == caster
                                && matches!(source, CastFrom::Hand(_)) =>
                            {
                                false
                            }
                            _ => return None,
                        };
                        Some((
                            PermanentRef {
                                controller: seat,
                                id: host.id,
                            },
                            limited,
                        ))
                    })
            })
    }

    pub(super) fn alternate_mana_for(
        &self,
        caster: Seat,
        source: CastFrom,
        card: &Card,
        choice: SpellMana,
    ) -> Option<(PermanentRef, bool)> {
        if matches!(
            choice,
            SpellMana::Printed
                | SpellMana::Warp
                | SpellMana::Dash
                | SpellMana::Blitz(_)
                | SpellMana::Mutate
                | SpellMana::Evoke(_)
                | SpellMana::Alternative(_)
        ) || !self.players.iter().any(|p| p.has_alternate_mana)
            || card.is_land()
        {
            return None;
        }
        let mut grants = self.alternate_sources(caster, source, card);
        if let SpellMana::FromPermanent(requested) = choice {
            return grants.find(|&(host, _)| host == requested);
        }
        let grant = grants.min_by_key(|&(_, limited)| limited)?;
        if choice == SpellMana::Auto
            && grant.1
            && source.mana_cost(card) == Some(super::ManaCost::ZERO)
        {
            return None;
        }
        Some(grant)
    }

    /// Enumerate a basic cast and its battlefield mana grants from an independently permitted zone.
    /// Casts that already specify an alternate cost, such as flashback, use their own cast action.
    /// Timing and casting restrictions apply before the player chooses targets and pays costs.
    pub fn spell_mana_options(
        &self,
        caster: Seat,
        owner: Seat,
        source: CastFrom,
    ) -> Vec<SpellMana> {
        self.spell_mana_options_at_x(caster, owner, source, 0)
    }
    pub fn spell_mana_options_at_x(
        &self,
        caster: Seat,
        owner: Seat,
        source: CastFrom,
        x: u16,
    ) -> Vec<SpellMana> {
        let basic = source.card_in(self, caster);
        let Some(card) =
            source.card_for_mana(self, caster, SpellMana::Blitz(super::BlitzOrigin::Printed))
        else {
            return Vec::new();
        };
        let in_cast_window = matches!(source, CastFrom::EffectExile(_))
            || self.main_with_priority_for(caster)
            || card.has_type("Instant")
            || self.can_cast_as_instant(caster, owner, card);
        let exiled_free = matches!(source, CastFrom::FreeExile { .. });
        if !in_cast_window
            || !(source.accepts_alternate_mana() || exiled_free)
            || self.outcome != Outcome::InProgress
            || owner != source.zone_owner(caster)
            || !card.is_castable_spell()
            || !self.permits_spell_at_x(caster, card, source, x)
            || (matches!(source, CastFrom::Command(_)) && card.commander.is_none())
        {
            return Vec::new();
        }
        if exiled_free {
            return if x == 0 {
                vec![SpellMana::WithoutMana]
            } else {
                Vec::new()
            };
        }
        let mut options = Vec::new();
        if basic.is_some() && source.mana_cost(card).is_some() {
            options.push(SpellMana::Printed);
        }
        if matches!(source, CastFrom::Hand(_)) && card.warp_cost.is_some() {
            options.push(SpellMana::Warp);
        }
        if basic.is_some() && card.dash_cost.is_some() {
            options.push(SpellMana::Dash);
        }
        if basic.is_some() {
            options.extend(self.evoke_costs(caster, card));
            options.extend(
                card.alternative_costs
                    .iter()
                    .enumerate()
                    .filter(|(_, rule)| rule.available(self, caster, source))
                    .map(|(i, _)| SpellMana::Alternative(i)),
            );
        }
        for origin in [super::BlitzOrigin::Printed, super::BlitzOrigin::Granted] {
            if self.blitz_cost_for(caster, card, origin, x).is_some() {
                options.push(SpellMana::Blitz(origin));
            }
        }
        if basic.is_none() {
            return options;
        }
        options.extend(
            self.alternate_sources(caster, source, card)
                .map(|(host, _)| SpellMana::FromPermanent(host)),
        );
        options
    }

    pub fn put_time_counters(&mut self, seat: Seat, id: u64, amount: u16) {
        let Some(body) = self.player(seat).battlefield.iter().find(|b| b.id == id) else {
            return;
        };
        let delta = self.replace_counters(
            seat,
            Recipient::Card(&body.card, Some(id)),
            Counters {
                time: amount,
                ..Default::default()
            },
            true,
        );
        let body = self
            .player_mut(seat)
            .battlefield
            .iter_mut()
            .find(|b| b.id == id)
            .unwrap();
        body.card.time_counters = body.card.time_counters.saturating_add(delta.time);
    }

    pub(super) fn shuffle_hand_and_graveyard_draw(&mut self, seat: Seat, count: u16) {
        let p = self.player_mut(seat);
        let hand = std::mem::take(&mut p.hand);
        let yard = std::mem::take(&mut p.graveyard);
        for card in hand.into_iter().chain(yard) {
            self.move_card(seat, card, Destination::Library(0));
        }
        self.shuffle_library(seat);
        self.draw_cards(seat, count);
    }
}
