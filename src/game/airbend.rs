//! Free recasts from exile and the cards linked to cost reducers.
use super::{
    Card, Destination, Game, InPlay, Phase, Player, Seat, StackItem, Target, control::Visit,
    depths::PermanentRef, player_effect::PlayerEffect,
};
use crate::{ai_lists::AiLists, deck_plan::Combo};

impl Player<'_> {
    fn has_free_cast_plan(&self) -> bool {
        self.deck_plan
            .combos
            .iter()
            .any(|(kind, _)| *kind == Combo::FreeCast)
    }

    pub(super) fn is_airbend_piece(&self, name: &str) -> bool {
        let lists = AiLists::bundled();
        self.deck_plan.engines.free.payoff(name)
            || lists.has("FREE_CAST_TARGET", Some(name))
            || lists.has("AIRBEND_PAYOFF", Some(name))
    }
}

impl Game<'_> {
    pub fn airbend_loop_cap(&self, seat: Seat) -> u32 {
        const BASE: u32 = 12;
        let p = self.player(seat);
        if !p
            .battlefield
            .iter()
            .any(|b| AiLists::bundled().has("AIRBEND_PAYOFF", Some(b.card.name)))
        {
            return BASE;
        }
        let casts = if p.has_free_cast_plan() {
            p.cast_counts.airbend_casts
        } else {
            0
        };
        let life = self.player(seat.opponent()).life.max(0) as u32;
        casts
            .saturating_add(life)
            .saturating_add(10)
            .clamp(BASE, 150)
    }

    fn airbend_recast_is_free(&self, seat: Seat) -> bool {
        let p = self.player(seat);
        p.has_free_cast_plan()
            && p.battlefield.iter().any(|host| {
                AiLists::bundled().has("AIRBEND_REDUCER", Some(host.card.name))
                    && (host.card.name != "Semblance Anvil"
                        || self.imprinted_cards(host).any(|c| c.has_type("Creature")))
            })
            && p.cast_counts.airbend_casts < self.airbend_loop_cap(seat)
    }

    pub fn airbend_loop_targets(&self, seat: Seat, source: PermanentRef) -> Vec<PermanentRef> {
        if !self.airbend_recast_is_free(seat) {
            return Vec::new();
        }
        let p = self.player(seat);
        p.battlefield
            .iter()
            .filter(|b| b.power_toughness().is_some() && p.is_airbend_piece(b.card.name))
            .map(|b| PermanentRef {
                controller: seat,
                id: b.id,
            })
            .filter(|r| *r != source)
            .collect()
    }

    pub fn airbend_loop_live(&self, source: PermanentRef) -> bool {
        self.permanent_by_ref(source).is_some_and(|host| {
            host.power_toughness().is_some()
                && self.airbend_partner_available(source.controller, &host.card)
        })
    }

    pub(crate) fn airbend_partner_available(&self, seat: Seat, card: &Card) -> bool {
        let p = self.player(seat);
        if !p.has_free_cast_plan()
            || !p.is_airbend_piece(card.name)
            || !self.airbend_recast_is_free(seat)
        {
            return false;
        }
        let other = |c: &Card| {
            (c.game_id.is_none() || c.game_id != card.game_id) && p.is_airbend_piece(c.name)
        };
        p.battlefield
            .iter()
            .any(|b| b.power_toughness().is_some() && other(&b.card))
            || p.exile.iter().any(|c| c.has_type("Creature") && other(c))
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Targets {
    AnotherCreature,
    CreatureOrSpell,
    OwnNonlands,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Selected {
    Permanent(Visit),
    Spell(u64),
}

#[derive(Clone, Debug)]
pub(super) struct Pending<'a> {
    seat: Seat,
    source: Visit,
    name: &'a str,
    edition: &'a str,
    colors: u8,
    rule: Targets,
    chosen: Vec<Selected>,
}

impl Pending<'_> {
    pub(super) fn targets_visit(&self, visit: Visit) -> bool {
        self.chosen.contains(&Selected::Permanent(visit))
    }
    fn select(&self, g: &Game, target: Target) -> Option<Selected> {
        match target {
            Target::Spell(id) if self.rule == Targets::CreatureOrSpell && g.spell(id).is_some() => {
                Some(Selected::Spell(id))
            }
            Target::Creature { controller, id } => {
                let b = g.permanent_by_ref(PermanentRef { controller, id })?;
                let visit = Visit::of(b)?;
                let valid = match self.rule {
                    Targets::OwnNonlands => controller == self.seat && !b.card.is_land(),
                    _ => b.power_toughness().is_some(),
                };
                (valid
                    && visit != self.source
                    && b.permanent_targetable_from(
                        self.seat,
                        controller,
                        self.source.source_colors(g, self.colors),
                    ))
                .then_some(Selected::Permanent(visit))
            }
            _ => None,
        }
    }

    fn legal_selection(&self, g: &Game, targets: &[Target]) -> Option<Vec<Selected>> {
        if (self.rule == Targets::AnotherCreature && targets.is_empty())
            || (self.rule != Targets::OwnNonlands && targets.len() > 1)
        {
            return None;
        }
        let mut result = Vec::new();
        for &target in targets {
            let item = self.select(g, target)?;
            if result.contains(&item) {
                return None;
            }
            result.push(item);
        }
        Some(result)
    }
}

impl<'a> Game<'a> {
    pub(super) fn would_airbend_on_entry(
        &self,
        seat: Seat,
        card: &Card<'a>,
        rule: Targets,
    ) -> bool {
        let mut preview = self.clone();
        preview.player_mut(seat).put_in_play(card.clone());
        let Some(host) = preview.player(seat).battlefield.last() else {
            return false;
        };
        preview
            .airbend_trigger(seat, host, rule)
            .is_some_and(|trigger| !trigger.chosen.is_empty())
    }

    pub(super) fn airbend_trigger(
        &self,
        seat: Seat,
        host: &InPlay<'a>,
        rule: Targets,
    ) -> Option<Pending<'a>> {
        let source = PermanentRef {
            controller: seat,
            id: host.id,
        };
        let mut trigger = Pending {
            seat,
            source: Visit::of(host)?,
            name: host.card.name,
            edition: host.card.edition,
            colors: host.card.colors,
            rule,
            chosen: Vec::new(),
        };
        for candidate in self.airbend_loop_targets(seat, source) {
            if let Some(t) = trigger.select(self, candidate.into()) {
                trigger.chosen.push(t);
                if rule != Targets::OwnNonlands {
                    break;
                }
            }
        }
        if !trigger.chosen.is_empty() {
            return Some(trigger);
        }
        if let Some((t @ Target::Creature { controller, id }, _, _)) =
            self.threatened_permanent(seat)
            && self
                .permanent_by_ref(PermanentRef { controller, id })
                .is_some_and(|b| !b.card.is_token && b.card.printed_mana_value() > 2)
            && let Some(target) = trigger.select(self, t)
        {
            trigger.chosen.push(target);
            return Some(trigger);
        }
        if rule == Targets::AnotherCreature
            || (self.active == seat && self.phase == Phase::Main1)
            || (self.active != seat && self.phase == Phase::End)
        {
            for controller in [seat.opponent(), seat] {
                if controller == seat && rule != Targets::AnotherCreature {
                    break;
                }
                let candidate = self
                    .player(controller)
                    .battlefield
                    .iter()
                    .filter_map(|b| {
                        let score = crate::state_evaluator::creature(b)?;
                        let selected = trigger.select(
                            self,
                            Target::Creature {
                                controller,
                                id: b.id,
                            },
                        )?;
                        Some((if controller == seat { -score } else { score }, selected))
                    })
                    .max_by_key(|(score, _)| *score);
                if let Some((_, target)) = candidate {
                    trigger.chosen.push(target);
                    break;
                }
            }
        }
        (rule != Targets::AnotherCreature || !trigger.chosen.is_empty()).then_some(trigger)
    }

    pub fn choose_airbend_targets(&mut self, targets: &[Target]) -> Result<(), &'static str> {
        let Some(StackItem::Airbend(pending)) = self.stack.announced() else {
            return Err("expected an airbend trigger");
        };
        let chosen = pending
            .legal_selection(self, targets)
            .ok_or("illegal airbend targets")?;
        self.stack.revise_targets(|item| {
            let StackItem::Airbend(p) = item else {
                unreachable!()
            };
            p.chosen = chosen;
        });
        Ok(())
    }

    pub(super) fn resolve_airbend(&mut self, trigger: Pending<'a>) {
        let targets = trigger
            .chosen
            .iter()
            .filter_map(|t| match *t {
                Selected::Permanent(v) => v.find(self).map(Target::from),
                Selected::Spell(id) => Some(Target::Spell(id)),
            })
            .filter(|&t| trigger.select(self, t).is_some())
            .collect::<Vec<_>>();
        self.exile_airbent_targets(
            &targets,
            Some((trigger.name, trigger.source.card_id())),
            trigger.edition,
        );
    }

    pub(super) fn exile_airbent_targets(
        &mut self,
        targets: &[Target],
        source: Option<(&'a str, super::card_identity::CardId)>,
        edition: &'a str,
    ) {
        let first = self.player_slots().map(|p| p.map_or(0, |p| p.next_exile));
        let mut physical = Vec::new();
        let mut departing = Vec::new();
        let mut spells = Vec::new();
        for &target in targets {
            match target {
                Target::Creature { controller, id } => {
                    let p = self.player_mut(controller);
                    if let Some(i) = p.battlefield.iter().position(|b| b.id == id) {
                        let body = p.battlefield.remove(i);
                        physical.extend(body.card.game_id);
                        departing.push((controller, body));
                    }
                }
                Target::Spell(id) if let Some(spell) = self.spell(id) => {
                    spells.push(id);
                    if !spell.copied {
                        physical.extend(spell.card.game_id);
                    }
                }
                _ => {}
            }
        }
        self.leave_together(departing, Destination::Exile);
        for id in spells {
            self.move_spell_from_stack(id, Destination::Exile);
        }
        for owner in [Seat::One, Seat::Two] {
            let ids = self
                .player(owner)
                .exile
                .iter()
                .filter(|c| !c.is_token && c.game_id.is_some_and(|id| physical.contains(&id)))
                .filter_map(|c| c.exile_id)
                .filter(|id| *id >= first[owner as usize])
                .collect::<Vec<_>>();
            for exile_id in ids {
                self.player_mut(owner).has_granted_exile = true;
                self.add_source_effect(owner, PlayerEffect::Airbent { exile_id }, source, edition);
            }
        }
    }
}
