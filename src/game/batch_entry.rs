//! Entry effects refer to individual battlefield objects even when a whole batch enters at once.
use super::{
    Card, Destination, Game, Seat, StackItem, counters::EntryOrigin, depths::PermanentRef,
    entry_copy::Entry,
};
use crate::game::ability_loss::TemporaryKeyword;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ForestPump {
    pub(crate) other_forests: u16,
    pub(crate) power: i16,
    pub(crate) toughness: i16,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TargetPump {
    pub(crate) power: i16,
    pub(crate) toughness: i16,
    pub(crate) beneficiary: Option<bool>,
    pub(crate) other: bool,
    pub(crate) curse: bool,
    pub(crate) keywords: super::Keywords,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct PumpTrigger {
    pub entering: u64,
    pub source: PermanentRef,
    pub target: PermanentRef,
    pub colors: u8,
    pub rule: TargetPump,
    pub other_forests: u16,
    pub optional: bool,
}

impl TargetPump {
    pub(super) fn apply(self, target: &mut super::InPlay, stamp: u64) {
        self.apply_with_bonus(target, stamp, 0, 0);
    }

    pub(super) fn apply_with_bonus(
        self,
        target: &mut super::InPlay,
        stamp: u64,
        power: i32,
        toughness: i32,
    ) {
        let rule = self;
        let kw = rule.keywords;
        target.until_end_power = target
            .until_end_power
            .saturating_add(i32::from(rule.power).saturating_add(power));
        target.until_end_toughness = target
            .until_end_toughness
            .saturating_add(i32::from(rule.toughness).saturating_add(toughness));
        if kw.flying {
            target.flying_granted_at = stamp;
        }
        if kw.protection_qualities != 0 {
            target.grant_until_cleanup(
                TemporaryKeyword::ProtectionQualities(kw.protection_qualities),
                stamp,
            );
        }
        for (granted, keyword) in [
            (kw.menace, TemporaryKeyword::Menace),
            (kw.shroud, TemporaryKeyword::Shroud),
            (kw.shadow, TemporaryKeyword::Shadow),
            (kw.fear, TemporaryKeyword::Fear),
            (kw.intimidate, TemporaryKeyword::Intimidate),
            (kw.horsemanship, TemporaryKeyword::Horsemanship),
            (kw.reach, TemporaryKeyword::Reach),
            (kw.skulk, TemporaryKeyword::Skulk),
            (kw.trample, TemporaryKeyword::Trample),
            (kw.first_strike, TemporaryKeyword::FirstStrike),
            (kw.double_strike, TemporaryKeyword::DoubleStrike),
            (kw.vigilance, TemporaryKeyword::Vigilance),
            (kw.deathtouch, TemporaryKeyword::Deathtouch),
            (kw.lifelink, TemporaryKeyword::Lifelink),
            (kw.haste, TemporaryKeyword::Haste),
            (kw.hexproof, TemporaryKeyword::Hexproof),
            (kw.indestructible, TemporaryKeyword::Indestructible),
            (kw.wither, TemporaryKeyword::Wither),
        ] {
            if granted {
                target.grant_until_cleanup(keyword, stamp);
            }
        }
        target.until_end_cant_block |= kw.cant_block;
        target.until_end_unblockable |= kw.unblockable;
    }

    pub(super) fn share_keywords(&mut self, mask: super::Keywords, available: super::Keywords) {
        let kw = &mut self.keywords;
        kw.deathtouch |= mask.deathtouch && available.deathtouch;
        kw.double_strike |= mask.double_strike && available.double_strike;
        kw.first_strike |= mask.first_strike && available.first_strike;
        kw.flying |= mask.flying && available.flying;
        kw.haste |= mask.haste && available.haste;
        kw.hexproof |= mask.hexproof && available.hexproof;
        kw.indestructible |= mask.indestructible && available.indestructible;
        kw.lifelink |= mask.lifelink && available.lifelink;
        kw.menace |= mask.menace && available.menace;
        kw.reach |= mask.reach && available.reach;
        kw.shroud |= mask.shroud && available.shroud;
        kw.skulk |= mask.skulk && available.skulk;
        kw.trample |= mask.trample && available.trample;
        kw.vigilance |= mask.vigilance && available.vigilance;
        kw.wither |= mask.wither && available.wither;
        kw.cant_block |= mask.cant_block && available.cant_block;
        kw.unblockable |= mask.unblockable && available.unblockable;
    }
    pub(super) fn legal(
        self,
        game: &Game,
        source: PermanentRef,
        target: PermanentRef,
        colors: u8,
    ) -> bool {
        (!self.other || target != source)
            && self
                .beneficiary
                .is_none_or(|own| own == (target.controller == source.controller))
            && game.permanent_by_ref(target).is_some_and(|body| {
                body.targetable_from(source.controller, target.controller, colors)
            })
    }
    pub(super) fn choose(
        self,
        game: &Game,
        source: PermanentRef,
        colors: u8,
    ) -> Option<PermanentRef> {
        game.seat_order_from(source.controller)
            .flat_map(|owner| {
                game.player(owner).battlefield.iter().filter_map(move |b| {
                    let target = PermanentRef {
                        controller: owner,
                        id: b.id,
                    };
                    if !self.legal(game, source, target, colors) {
                        return None;
                    }
                    let preferred = (owner != source.controller) == self.curse;
                    let (power, toughness) = b.power_toughness()?;
                    let lethal =
                        self.toughness < 0 && i32::from(toughness) + i32::from(self.toughness) <= 0;
                    let value = i64::from(power) * 65536 + i64::from(toughness);
                    Some((
                        (
                            preferred,
                            preferred && lethal,
                            if preferred { value } else { -value },
                        ),
                        target,
                    ))
                })
            })
            .max_by_key(|(score, _)| *score)
            .map(|(_, target)| target)
    }
}
impl<'a> Game<'a> {
    pub(super) fn apply_entry_pump(
        &mut self,
        trigger: PumpTrigger,
        choice: super::ResolutionChoice,
    ) {
        let controller = trigger.source.controller;
        if trigger.optional
            && !match choice {
                super::ResolutionChoice::OptionalPermanentTrigger(accept) => accept,
                _ => self.allied(controller, trigger.target.controller) != trigger.rule.curse,
            }
        {
            return;
        }
        if trigger.other_forests != 0
            && self
                .player(controller)
                .battlefield
                .iter()
                .filter(|b| b.id != trigger.entering && b.card.has_type("Forest"))
                .count()
                < usize::from(trigger.other_forests)
        {
            return;
        }
        let colors = self
            .permanent_by_ref(trigger.source)
            .map_or(trigger.colors, |b| b.card.colors);
        let rule = trigger.rule;
        if !rule.legal(self, trigger.source, trigger.target, colors) {
            return;
        }
        let stamp = self.next_effect_timestamp();
        let target = self
            .player_mut(trigger.target.controller)
            .battlefield
            .iter_mut()
            .find(|b| b.id == trigger.target.id)
            .unwrap();
        rule.apply(target, stamp);
    }
    pub fn choose_entry_pump_target(&mut self, target: PermanentRef) -> Result<(), &'static str> {
        let Some(&StackItem::EntryPump(t)) = self.stack.announced() else {
            return Err("expected a targeted entry pump");
        };
        let colors = self
            .permanent_by_ref(t.source)
            .map_or(t.colors, |b| b.card.colors);
        if !t.rule.legal(self, t.source, target, colors) {
            return Err("invalid creature for entry trigger");
        }
        self.stack.revise_targets(|item| {
            let StackItem::EntryPump(t) = item else {
                unreachable!()
            };
            t.target = target;
        });
        Ok(())
    }
    pub fn choose_forest_pump_target(&mut self, id: u64) -> Result<(), &'static str> {
        let Some(&StackItem::EntryPump(t)) = self.stack.announced() else {
            return Err("expected a Forest entry trigger");
        };
        self.choose_entry_pump_target(PermanentRef {
            controller: t.source.controller,
            id,
        })
    }
    /// Return the source of a targeted entry pump or a Kodama hand-deployment trigger on top of the stack.
    pub fn top_entry_trigger_source(&self) -> Option<PermanentRef> {
        match self.stack.last()? {
            StackItem::HandPermanentUpToValue { source, .. } => Some(*source),
            StackItem::EntryPump(t) => Some(t.source),
            _ => None,
        }
    }
    pub(super) fn eligible_hand_permanent(&self, seat: Seat, card: &Card, limit: u32) -> bool {
        card.permanent != super::Permanent::Plain
            && !card.is_token
            && card.printed_mana_value() <= limit
            && self.can_enter_attached(seat, card)
    }
    pub(super) fn choose_hand_permanent(&self, seat: Seat, limit: u32) -> Option<usize> {
        self.player(seat)
            .hand
            .iter()
            .enumerate()
            .filter(|(_, c)| self.eligible_hand_permanent(seat, c, limit))
            .max_by_key(|(_, c)| {
                (
                    c.printed_mana_value(),
                    crate::state_evaluator::deploy_value(c),
                )
            })
            .map(|(i, _)| i)
    }
    pub(super) fn put_hand_permanent(&mut self, source: PermanentRef, chosen: Option<usize>) {
        if let Some(i) = chosen {
            let card = self.player_mut(source.controller).hand.remove(i);
            self.enter_permanents_from(
                source.controller,
                card,
                false,
                1,
                EntryOrigin::Hand,
                Some(source.id),
            );
        }
    }
    /// Choose the hand card or decline a resolving Kodama trigger.
    pub fn resolve_hand_permanent_up_to_value(
        &mut self,
        chosen: Option<usize>,
    ) -> Result<(), &'static str> {
        let Some(&StackItem::HandPermanentUpToValue { source, limit }) = self.stack.last() else {
            return Err("expected a hand permanent trigger");
        };
        if chosen.is_some_and(|i| {
            self.player(source.controller)
                .hand
                .get(i)
                .is_none_or(|c| !self.eligible_hand_permanent(source.controller, c, limit))
        }) {
            return Err("card cannot enter for this trigger");
        }
        self.stack.pop();
        self.put_hand_permanent(source, chosen);
        self.check_losses();
        Ok(())
    }
    /// Choose a land to discard as the spell enters or decline and put it in its owner's graveyard.
    pub fn resolve_land_discard_entry(
        &mut self,
        chosen: Option<usize>,
    ) -> Result<(), &'static str> {
        let Some(StackItem::Spell(spell)) = self.stack.last() else {
            return Err("expected a permanent spell");
        };
        if !spell.card.discard_land_to_enter
            || chosen.is_some_and(|i| {
                !self
                    .player(spell.caster)
                    .hand
                    .get(i)
                    .is_some_and(Card::is_land)
            })
        {
            return Err("invalid land discard choice");
        }
        self.resolve_top_choices(super::ResolutionChoice::DiscardLandForEntry(chosen), None)
    }
    pub(super) fn admit_entry(
        &mut self,
        seat: Seat,
        mut entry: Entry<'a>,
        origin: EntryOrigin,
        chosen: Option<Option<usize>>,
    ) -> Option<Entry<'a>> {
        if matches!(origin, EntryOrigin::Stack { .. })
            && entry.original.is_some()
            && entry.card.aura.is_some()
            && entry.enchanted.is_none()
            && entry.enchanted_player.is_none()
            && entry.enchanted_graveyard.is_none()
        {
            self.reject_entry(seat, entry, origin);
            return None;
        }
        if let Some(paid) = self.apply_land_entry_replacement(seat, &entry.card) {
            if !paid {
                self.reject_entry(seat, entry, origin);
                return None;
            }
            let (counters, enters_tapped, tap_on_entry) =
                self.entry_setup(seat, &entry.card, origin, entry.copy_counters);
            entry.counters = counters;
            entry.tapped = entry.tapped_by_effect || enters_tapped;
            entry.tap_on_entry = tap_on_entry;
        }
        self.apply_riot(seat, &mut entry, origin);
        if let Some((_, timestamp)) = &mut entry.mana_haste {
            *timestamp = self.next_effect_timestamp();
        }
        if entry.card.turn_down_others_on_entry {
            self.turn_down_other_nontoken_creatures();
        }
        match entry.tap_on_entry {
            Some(super::TapOnEntry::UnlessPayLife(n)) => {
                entry.tapped |= !self.pay_entry_life(seat, &entry.card, n)
            }
            Some(super::TapOnEntry::UnlessReveal(types)) => {
                entry.tapped |= !self.pay_entry_reveal(seat, types)
            }
            Some(super::TapOnEntry::UnlessRevealOrControls(types)) => {
                entry.tapped |= !self.pay_entry_reveal(seat, types)
                    && !self.player(seat).controls_entry_reveal_type(types);
            }
            _ => {}
        }
        if entry.card.discard_land_to_enter {
            let Some(index) =
                chosen.unwrap_or_else(|| self.player(seat).hand.iter().rposition(Card::is_land))
            else {
                self.reject_entry(seat, entry, origin);
                return None;
            };
            let card = self.player_mut(seat).hand.remove(index);
            self.discard_one(seat, card);
        }
        if matches!(origin, EntryOrigin::Graveyard { .. }) {
            let card = entry.original.as_deref().unwrap_or(&entry.card);
            self.graveyard_departure(card.owner.unwrap_or(seat), card);
        }
        self.look_before_naming(seat, entry.card.entry_choice);
        Some(entry)
    }

    fn reject_entry(&mut self, seat: Seat, entry: Entry<'a>, origin: EntryOrigin) {
        let card = entry.original.map(|c| *c).unwrap_or(entry.card);
        if matches!(origin, EntryOrigin::Graveyard { .. })
            && let Some(id) = card.graveyard_id
        {
            // A failed move from the graveyard back to that graveyard keeps its original object.
            let yard = &mut self.player_mut(card.owner.unwrap_or(seat)).graveyard;
            let i = yard
                .iter()
                .position(|c| c.graveyard_id.is_some_and(|v| v > id))
                .unwrap_or(yard.len());
            yard.insert(i, card);
        } else {
            self.move_card(seat, card, Destination::Graveyard);
        }
    }
}
