//! A target names the same stack object even when earlier objects resolve or are countered.
use super::priority::{TriggerOrder, TriggerOrderEntry};
use super::{Card, Game, InPlay, Seat, Spell, StackItem, control::Visit, damage::DamageSource};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AbilityKind {
    Activated,
    Triggered,
}

/// Track repeated mandatory triggers. Linked mass exile can recur across battlefield visits.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub(super) enum TriggerKey {
    Enchantment(super::control::Visit, usize),
    LandPlayed(super::control::Visit, usize),
    SpellCast(super::control::Visit, usize),
    DamageCounters(super::control::Visit),
    ReturnOnDeath(super::control::Visit),
    StateSacrifice(super::control::Visit),
    ExileOtherControlledPermanents(super::card_identity::CardId),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct StackAbility {
    pub id: u64,
    pub kind: AbilityKind,
    pub controller: Seat,
    source_trigger: Option<TriggerKey>,
    target_choices_closed: bool,
    pub(super) origin: Option<AbilityOrigin>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct AbilityOrigin {
    visit: Option<Visit>,
    artifact: bool,
}

impl AbilityOrigin {
    pub(super) fn card(card: &Card) -> Self {
        Self {
            visit: Visit::from_card(card),
            artifact: card.has_type("Artifact"),
        }
    }

    pub(super) fn visit(visit: Visit) -> Self {
        Self {
            visit: Some(visit),
            artifact: false,
        }
    }
    pub(super) fn permanent(body: &InPlay) -> Self {
        Self {
            visit: Visit::of(body),
            artifact: body.card.has_type("Artifact"),
        }
    }

    pub(super) fn damage(source: DamageSource) -> Self {
        Self {
            visit: source.visit(),
            artifact: source.artifact,
        }
    }

    pub(super) fn is_artifact(self, game: &Game) -> bool {
        self.visit
            .and_then(|visit| visit.last_known(game))
            .map_or(self.artifact, |body| body.card.has_type("Artifact"))
    }
}

#[derive(Clone, Debug, Default)]
pub(super) struct Stack<'a> {
    entries: Vec<(Option<StackAbility>, StackItem<'a>)>,
    pub(super) ward_sources: Vec<super::ward::Source>,
    pub(super) target_sources: Vec<super::target_trigger::Source>,
    batched_triggers: Vec<(Seat, StackItem<'a>)>,
    held_triggers: Option<Box<[Vec<StackItem<'a>>; Seat::MAX]>>,
    priority_triggers: Option<Box<PriorityTriggers<'a>>>,
    target_batch: usize,
    next_ability: u64,
    repeats: std::collections::BTreeMap<TriggerKey, u8>,
    pub(super) mandatory_draw: bool,
    pub(super) activations: [u64; Seat::MAX],
    pub(super) new_activations: Vec<(Seat, u64)>,
}

#[derive(Clone, Debug, Default)]
struct PriorityTriggers<'a> {
    pending: [Vec<StackItem<'a>>; Seat::MAX],
    groups: Vec<TriggerGroup<'a>>,
}

#[derive(Clone, Debug)]
pub(super) struct TriggerGroup<'a> {
    chooser: Seat,
    entries: Vec<(Seat, StackItem<'a>)>,
    ordered: bool,
}

fn order_from(seat: Seat) -> impl Iterator<Item = Seat> {
    let (before, from) = Seat::ALL.split_at(seat as usize);
    from.iter().chain(before).copied()
}

impl<'a> Stack<'a> {
    pub(super) fn remove_player(&mut self, seat: Seat) -> Vec<Card<'a>> {
        let removed = self.entries.extract_if(.., |(ability, item)| match item {
            StackItem::Spell(spell) => spell.caster == seat || spell.card.owner == Some(seat),
            _ => ability.is_some_and(|ability| ability.controller == seat),
        });
        let exile = removed
            .filter_map(|(_, item)| {
                if let StackItem::Spell(spell) = item
                    && spell.card.owner.is_some_and(|owner| owner != seat)
                    && !spell.copied
                {
                    Some(spell.card)
                } else {
                    None
                }
            })
            .collect();
        if let Some(held) = &mut self.held_triggers {
            held[seat as usize].clear();
        }
        if let Some(batch) = &mut self.priority_triggers {
            batch.pending[seat as usize].clear();
            batch.groups.retain(|group| group.chooser != seat);
            for group in &mut batch.groups {
                group.entries.retain(|(owner, _)| *owner != seat);
            }
        }
        self.ward_sources
            .retain(|source| source.permanent.controller != seat);
        self.target_sources
            .retain(|source| source.permanent.controller != seat);
        self.batched_triggers.retain(|(owner, item)| {
            *owner != seat && !matches!(item, StackItem::Ward(ward) if ward.payer == seat)
        });
        exile
    }
    pub(super) fn push_spell(&mut self, spell: Box<Spell<'a>>) {
        self.close_target_choices();
        self.clear_repeats();
        if self.accept_addition() {
            let caster = spell.caster;
            let target = super::Target::Spell(spell.id);
            let item = StackItem::Spell(spell);
            self.collect_target_triggers(caster, target, &item);
            self.entries.push((None, item));
            self.flush_unbatched_triggers(caster);
        }
    }
    pub(super) fn clear_repeats(&mut self) {
        self.repeats.clear();
    }
    fn accept_addition(&mut self) -> bool {
        self.mandatory_draw |= self.entries.len() > 999;
        !self.mandatory_draw
    }
    fn push(
        &mut self,
        controller: Seat,
        kind: AbilityKind,
        item: StackItem<'a>,
        origin: Option<AbilityOrigin>,
    ) {
        if !self.accept_addition() {
            return;
        }
        let (origin, item) = match item {
            StackItem::SourcedAbility(source, item) => (Some(source), *item),
            item => (origin, item),
        };
        let (source_trigger, item) = if let StackItem::MandatoryTrigger(key, effect) = item {
            if !self.abilities().any(|a| a.source_trigger == Some(key)) {
                let firings = self.repeats.entry(key).or_default();
                *firings += 1;
                if *firings > 50 {
                    self.mandatory_draw = true;
                    return;
                }
            }
            (Some(key), *effect)
        } else {
            (None, item)
        };
        let origin = origin.or_else(|| item.ability_origin());
        let id = self.next_ability;
        self.next_ability += 1;
        self.collect_target_triggers(controller, super::Target::Ability(id), &item);
        self.entries.push((
            Some(StackAbility {
                id,
                kind,
                controller,
                source_trigger,
                target_choices_closed: false,
                origin,
            }),
            item,
        ));
        self.flush_unbatched_triggers(controller);
    }
    pub(super) fn activate(&mut self, controller: Seat, item: StackItem<'a>) {
        self.activate_with_origin(controller, item, None);
    }
    pub(super) fn activate_with_origin(
        &mut self,
        controller: Seat,
        item: StackItem<'a>,
        origin: Option<AbilityOrigin>,
    ) {
        self.close_target_choices();
        self.clear_repeats();
        self.activations[controller as usize] += 1;
        let id = self.next_ability;
        self.push(controller, AbilityKind::Activated, item, origin);
        if self.next_ability != id {
            self.new_activations.push((controller, id));
        }
    }
    pub(super) fn push_ability_copy(
        &mut self,
        controller: Seat,
        kind: AbilityKind,
        item: StackItem<'a>,
        origin: Option<AbilityOrigin>,
    ) {
        self.close_target_choices();
        self.push(controller, kind, item, origin);
    }
    pub(super) fn trigger(&mut self, controller: Seat, item: StackItem<'a>) {
        if let Some(held) = &mut self.held_triggers {
            held[controller as usize].push(item);
        } else if let Some(batch) = &mut self.priority_triggers {
            batch.pending[controller as usize].push(item);
        } else {
            self.push(controller, AbilityKind::Triggered, item, None);
        }
    }

    pub(super) fn trigger_n(&mut self, controller: Seat, item: StackItem<'a>, count: usize) {
        self.triggers(controller, std::iter::repeat_n(item, count));
    }

    pub(super) fn collect_priority_triggers(&mut self) {
        self.priority_triggers.get_or_insert_with(Box::default);
    }

    pub(super) fn discard_priority_triggers(&mut self) {
        self.priority_triggers = None;
    }

    pub(super) fn has_priority_triggers(&self) -> bool {
        self.priority_triggers.as_ref().is_some_and(|batch| {
            !batch.groups.is_empty() || batch.pending.iter().any(|items| !items.is_empty())
        })
    }

    pub(super) fn has_source_trigger(&self, matches: impl Fn(&StackItem<'a>) -> bool) -> bool {
        self.entries.iter().any(|(ability, item)| {
            ability.is_some_and(|a| a.kind == AbilityKind::Triggered) && matches(item)
        }) || self
            .held_triggers
            .iter()
            .flat_map(|held| held.iter().flatten())
            .any(&matches)
            || self.priority_triggers.as_ref().is_some_and(|batch| {
                batch.pending.iter().flatten().any(&matches)
                    || batch
                        .groups
                        .iter()
                        .flat_map(|group| &group.entries)
                        .any(|(_, item)| matches(item))
            })
    }

    fn next_trigger_group(&self) -> Option<&TriggerGroup<'a>> {
        self.priority_triggers
            .as_ref()?
            .groups
            .iter()
            .find(|group| !group.ordered && group.entries.len() > 1)
    }

    pub(super) fn needs_priority_trigger_order(&self) -> bool {
        self.next_trigger_group().is_some()
    }

    pub(super) fn pending_trigger_order(&self) -> Option<TriggerOrder> {
        let group = self.next_trigger_group()?;
        Some(TriggerOrder {
            chooser: group.chooser,
            entries: group
                .entries
                .iter()
                .map(|(controller, item)| TriggerOrderEntry {
                    controller: *controller,
                    source: match item {
                        StackItem::DiceTrigger(trigger) => trigger.source_card,
                        StackItem::PhaseTrigger(trigger) => Some(trigger.source_card()),
                        StackItem::DonateCreature(trigger) => Some(trigger.source_card()),
                        StackItem::SourcedAbility(origin, _) => origin.visit.map(Visit::card_id),
                        StackItem::TargetedPermanents(p) => p.source_card(),
                        StackItem::EntryGraveyard(p) => p.source_card(),
                        StackItem::LifeChange(p) => Some(p.source_card()),
                        _ => None,
                    },
                })
                .collect(),
        })
    }

    pub(super) fn order_priority_triggers(
        &mut self,
        chooser: Seat,
        order: &[usize],
    ) -> Result<(), &'static str> {
        let group = self
            .priority_triggers
            .as_mut()
            .and_then(|batch| {
                batch
                    .groups
                    .iter_mut()
                    .find(|group| !group.ordered && group.entries.len() > 1)
            })
            .filter(|group| group.chooser == chooser)
            .ok_or("that player has no simultaneous triggers to order")?;
        let mut permutation = order.to_vec();
        permutation.sort_unstable();
        if permutation.into_iter().ne(0..group.entries.len()) {
            return Err("trigger order must include each entry exactly once");
        }
        let mut entries: Vec<_> = group.entries.drain(..).map(Some).collect();
        group.entries.extend(
            order
                .iter()
                .map(|&index| entries[index].take().expect("each index appears once")),
        );
        group.ordered = true;
        Ok(())
    }

    pub(super) fn ready_priority_triggers(
        &mut self,
        order: impl IntoIterator<Item = (Seat, Option<Seat>)>,
    ) -> Option<Vec<TriggerGroup<'a>>> {
        let batch = self.priority_triggers.as_mut()?;
        if batch.groups.is_empty() {
            for (chooser, partner) in order {
                let mut entries = Vec::new();
                for controller in std::iter::once(chooser).chain(partner) {
                    entries.extend(
                        batch.pending[controller as usize]
                            .drain(..)
                            .map(|item| (controller, item)),
                    );
                }
                if !entries.is_empty() {
                    batch.groups.push(TriggerGroup {
                        chooser,
                        entries,
                        ordered: false,
                    });
                }
            }
        }
        if batch.groups.is_empty() {
            self.priority_triggers = None;
            return None;
        }
        if self.needs_priority_trigger_order() {
            return None;
        }
        Some(std::mem::take(&mut self.priority_triggers.as_mut()?.groups))
    }

    pub(super) fn place_priority_triggers(&mut self, active: Seat, groups: Vec<TriggerGroup<'a>>) {
        self.begin_target_batch();
        for group in groups {
            for (controller, item) in group.entries {
                self.push(controller, AbilityKind::Triggered, item, None);
            }
        }
        // Triggers generated during placement (e.g. Ward) go in the next batch.
        self.finish_target_batch(active);
    }
    pub(super) fn hold_triggers(&mut self) {
        debug_assert!(self.held_triggers.is_none());
        self.held_triggers = Some(Box::default());
    }
    pub(super) fn release_triggers(&mut self, active: Seat) {
        let mut held = self.held_triggers.take().expect("holding triggers");
        self.begin_target_batch();
        for seat in order_from(active) {
            self.triggers(seat, held[seat as usize].drain(..));
        }
        self.finish_target_batch(active);
    }
    pub(super) fn triggers(
        &mut self,
        controller: Seat,
        items: impl IntoIterator<Item = StackItem<'a>>,
    ) {
        for item in items {
            self.trigger(controller, item);
        }
    }
    pub(super) fn abilities(&self) -> impl DoubleEndedIterator<Item = StackAbility> + '_ {
        self.entries.iter().filter_map(|(ability, _)| *ability)
    }
    pub(super) fn top_ability(&self) -> Option<StackAbility> {
        self.entries.last()?.0
    }

    pub(super) fn ability_item(&self, id: u64) -> Option<&StackItem<'a>> {
        self.entries.iter().find_map(|(ability, item)| {
            ability
                .is_some_and(|ability| ability.id == id)
                .then_some(item)
        })
    }
    pub(super) fn ability(&self, id: u64) -> Option<(StackAbility, &StackItem<'a>)> {
        self.entries.iter().find_map(|(ability, item)| {
            let ability = ability.filter(|ability| ability.id == id)?;
            Some((ability, item))
        })
    }
    pub(super) fn targets(&self) -> impl DoubleEndedIterator<Item = (Seat, super::Target)> + '_ {
        self.entries
            .iter()
            .filter_map(|(ability, item)| match (ability, item) {
                (Some(a), _) => Some((a.controller, super::Target::Ability(a.id))),
                (None, StackItem::Spell(s)) => Some((s.caster, super::Target::Spell(s.id))),
                _ => None,
            })
    }
    pub(super) fn counter_ability(&mut self, id: u64) {
        if let Some(i) = self
            .entries
            .iter()
            .position(|(a, _)| a.is_some_and(|a| a.id == id))
        {
            let (_, original) = self.entries.remove(i);
            let mut snapshot = None;
            for (_, item) in &mut self.entries {
                if let StackItem::CopyActivation(copy) = item
                    && copy.original == id
                {
                    copy.template = snapshot
                        .get_or_insert_with(|| std::sync::Arc::new(original.clone()))
                        .clone();
                }
            }
        }
    }
    pub(super) fn iter(&self) -> impl DoubleEndedIterator<Item = &StackItem<'a>> + '_ {
        self.entries.iter().map(|(_, item)| item)
    }
    pub(super) fn iter_mut(&mut self) -> impl Iterator<Item = &mut StackItem<'a>> + '_ {
        self.entries.iter_mut().map(|(_, item)| item)
    }
    pub(super) fn len(&self) -> usize {
        self.entries.len()
    }
    pub(super) fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
    pub(super) fn last(&self) -> Option<&StackItem<'a>> {
        self.entries.last().map(|(_, item)| item)
    }
    pub(super) fn last_mut(&mut self) -> Option<&mut StackItem<'a>> {
        self.entries.last_mut().map(|(_, item)| item)
    }
    pub(super) fn pop(&mut self) -> Option<StackItem<'a>> {
        self.close_target_choices();
        self.entries.pop().map(|(_, item)| item)
    }
    pub(super) fn remove(&mut self, index: usize) -> StackItem<'a> {
        self.entries.remove(index).1
    }
}

impl super::Game<'_> {
    pub(super) fn clear_trigger_repeats(&mut self) {
        if !self.stack.repeats.is_empty() {
            self.stack.clear_repeats();
        }
    }
}

impl<'a> Stack<'a> {
    fn collect_target_triggers(
        &mut self,
        controller: Seat,
        subject: super::Target,
        item: &StackItem,
    ) {
        for &source in &self.ward_sources {
            if source.opponents & (1 << controller as u8) != 0
                && item.targets_permanent(source.permanent, source.visit, controller)
            {
                self.batched_triggers.push((
                    source.permanent.controller,
                    StackItem::Ward(super::ward::Pending {
                        subject,
                        payer: controller,
                        cost: source.cost,
                    }),
                ));
            }
        }
        for &source in &self.target_sources {
            if source.observes(controller, item) {
                self.batched_triggers.extend(std::iter::repeat_n(
                    (
                        source.permanent.controller,
                        StackItem::TargetTrigger(source.prepare(subject, controller)),
                    ),
                    source.copies,
                ));
            }
        }
    }

    pub(super) fn has_target_sources(&self) -> bool {
        !self.ward_sources.is_empty() || !self.target_sources.is_empty()
    }

    pub(super) fn queue_batched_triggers(
        &mut self,
        controller: Seat,
        item: StackItem<'a>,
        count: usize,
    ) {
        self.batched_triggers
            .extend(std::iter::repeat_n((controller, item), count));
    }

    pub(super) fn begin_target_batch(&mut self) {
        self.target_batch += 1;
    }
    pub(super) fn finish_target_batch(&mut self, active: Seat) {
        self.target_batch -= 1;
        self.flush_unbatched_triggers(active);
    }

    fn flush_unbatched_triggers(&mut self, actor: Seat) {
        if self.target_batch == 0 && !self.batched_triggers.is_empty() {
            self.begin_target_batch();
            for seat in order_from(actor) {
                self.flush_batched_triggers_for(seat);
            }
            self.target_batch -= 1;
        }
    }
    pub(super) fn flush_batched_triggers_for(&mut self, controller: Seat) {
        if !self
            .batched_triggers
            .iter()
            .any(|(seat, _)| *seat == controller)
        {
            return;
        }
        let items: Vec<_> = self
            .batched_triggers
            .extract_if(.., |(seat, _)| *seat == controller)
            .collect();
        for (_, trigger) in items {
            self.trigger(controller, trigger);
        }
    }

    fn announcement_index(&self) -> Option<usize> {
        let index = self
            .entries
            .iter()
            .rposition(|(_, item)| item.target_trigger_subject().is_none())?;
        let (ability, item) = &self.entries[index];
        if ability.is_some_and(|a| a.target_choices_closed) {
            return None;
        }
        let subject = match (ability, item) {
            (Some(a), _) => super::Target::Ability(a.id),
            (_, StackItem::Spell(s)) => super::Target::Spell(s.id),
            _ => return None,
        };
        self.entries[index + 1..]
            .iter()
            .all(|(_, s)| s.target_trigger_subject() == Some(subject))
            .then_some(index)
    }
    fn close_target_choices(&mut self) {
        if let Some(index) = self.announcement_index()
            && let Some(ability) = &mut self.entries[index].0
        {
            ability.target_choices_closed = true;
        }
    }
    pub(super) fn announced(&self) -> Option<&StackItem<'a>> {
        Some(&self.entries[self.announcement_index()?].1)
    }
    /// Replace the default targets as part of the same announcement, before any response.
    pub(super) fn revise_targets(&mut self, change: impl FnOnce(&mut StackItem<'a>)) {
        let index = self.announcement_index().expect("validated announcement");
        let copies: Vec<_> = self
            .entries
            .drain(index + 1..)
            .filter(|(_, item)| matches!(item, StackItem::CopyActivation(_)))
            .collect();
        let (Some(a), mut item) = self.entries.pop().expect("announced ability") else {
            unreachable!()
        };
        change(&mut item);
        self.collect_target_triggers(a.controller, super::Target::Ability(a.id), &item);
        self.entries.push((Some(a), item));
        self.flush_unbatched_triggers(a.controller);
        self.entries.extend(copies);
    }
}

impl StackItem<'_> {
    pub(super) fn with_permanent_source(self, body: &InPlay) -> Self {
        Self::SourcedAbility(AbilityOrigin::permanent(body), Box::new(self))
    }

    fn ability_origin(&self) -> Option<AbilityOrigin> {
        let source = match self {
            Self::BoardAbility(pending) => pending.damage,
            Self::PhaseTrigger(pending) => pending.damage,
            Self::CountedPlayerDamage(_, _, source) => *source,
            Self::Damage(_, _, source)
            | Self::Prevent(_, _, source)
            | Self::DividedCreatureDamage(source, _) => *source,
            Self::EntryDamage(pending) => pending.source,
            Self::TargetedOpponent(pending) => pending.source,
            Self::DamageReceived(pending) => pending.damage_source,
            Self::TargetedPermanents(pending) => return pending.origin(),
            Self::Entry { source_visit, .. } => return source_visit.map(AbilityOrigin::visit),
            Self::ExilePlayerGraveyard(pending) => return pending.source.map(AbilityOrigin::visit),
            Self::CumulativeUpkeep(_, source, _) => return Some(AbilityOrigin::visit(*source)),
            _ => return None,
        };
        Some(AbilityOrigin::damage(source))
    }
    fn target_trigger_subject(&self) -> Option<super::Target> {
        match self {
            Self::Ward(trigger) => Some(trigger.subject),
            Self::TargetTrigger(trigger) => Some(trigger.subject),
            Self::CopyActivation(trigger) => Some(super::Target::Ability(trigger.original)),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::{Card, Game, Player, Seat::One, control::Visit};

    fn keys() -> [TriggerKey; 2] {
        let mut p = Player::default();
        p.put_in_play(Card::plain("First source"));
        p.put_in_play(Card::plain("Second source"));
        let game = Game::new([p, Player::default()]);
        [0, 1].map(|i| {
            TriggerKey::Enchantment(Visit::of(&game.player(One).battlefield[i]).unwrap(), 0)
        })
    }
    fn trigger(stack: &mut Stack, key: TriggerKey) {
        stack.trigger(
            One,
            StackItem::MandatoryTrigger(key, Box::new(StackItem::Draw(One, 1))),
        );
    }
    #[test]
    fn simultaneous_instances_and_distinct_hosts_do_not_share_a_repeat_count() {
        let [a, b] = keys();
        let mut stack = Stack::default();
        for _ in 0..60 {
            trigger(&mut stack, a);
        }
        assert_eq!(stack.len(), 60);
        while stack.pop().is_some() {}
        for _ in 0..49 {
            for key in [a, b] {
                trigger(&mut stack, key);
                stack.pop();
            }
        }
        trigger(&mut stack, b);
        assert!(!stack.mandatory_draw);
        stack.pop();
        trigger(&mut stack, a);
        assert!(stack.mandatory_draw);
    }
    #[test]
    fn a_thousand_objects_can_wait_and_the_next_addition_draws() {
        let mut stack = Stack::default();
        for _ in 0..1000 {
            stack.trigger(One, StackItem::Draw(One, 1));
        }
        assert_eq!(stack.len(), 1000);
        assert!(!stack.mandatory_draw);
        stack.activate(One, StackItem::Draw(One, 1));
        assert!(stack.mandatory_draw);
        assert_eq!(stack.len(), 1000);
    }
}
