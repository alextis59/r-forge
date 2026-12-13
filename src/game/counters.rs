//! Collect placements on one recipient before applying each eligible replacement once.
use super::{Card, Game, InPlay, Player, Seat};
use super::{StackItem, control::Visit, depths::PermanentRef};

impl Game<'_> {
    /// The controller chooses among their creatures tied for lowest toughness.
    pub fn bolster_choices(&self, seat: Seat) -> Vec<PermanentRef> {
        let creatures = self
            .player(seat)
            .battlefield
            .iter()
            .filter_map(|body| Some((body.id, body.signed_power_toughness()?.1)));
        let Some(minimum) = creatures.clone().map(|(_, toughness)| toughness).min() else {
            return Vec::new();
        };
        creatures
            .filter(|&(_, toughness)| toughness == minimum)
            .map(|(id, _)| PermanentRef {
                controller: seat,
                id,
            })
            .collect()
    }

    pub fn resolve_top_choosing_bolster(
        &mut self,
        chosen: PermanentRef,
    ) -> Result<(), &'static str> {
        let bolster = match self.stack.last() {
            Some(StackItem::Bolster(..)) => true,
            Some(StackItem::Spell(spell)) => spell
                .card
                .spell
                .iter()
                .any(|effect| matches!(effect, super::Effect::Bolster(_))),
            Some(StackItem::Entry { trigger, .. }) => {
                matches!(trigger.action, super::EntryAction::Bolster(_))
            }
            _ => false,
        };
        if !bolster {
            return Err("expected a bolster ability");
        }
        let mut next = self.clone();
        next.resolve_top_choices(super::ResolutionChoice::Bolster(chosen), None)?;
        self.commit_game_copy(next);
        Ok(())
    }

    pub(super) fn resolve_bolster(
        &mut self,
        seat: Seat,
        count: u16,
        choice: super::ResolutionChoice,
    ) -> Result<(), &'static str> {
        let candidates = self.bolster_choices(seat);
        let chosen = match choice {
            super::ResolutionChoice::Bolster(chosen) => {
                if !candidates.contains(&chosen) {
                    return Err("choose a creature with the lowest toughness");
                }
                Some(chosen)
            }
            _ => candidates.first().copied(),
        };
        if let Some(chosen) = chosen {
            self.put_plus_counters(seat, chosen.controller, chosen.id, count);
        }
        Ok(())
    }
}

#[derive(PartialEq, Clone, Copy, Debug)]
pub(super) enum PendingLifeTrigger<'a> {
    OnSource(u64, u16),
    Targeted {
        source: Visit,
        colors: u8,
        count: u16,
    },
    Recover(super::life_recovery::Pending),
    Changed(super::life_trigger::Pending<'a>),
}

#[derive(Clone, Copy, Debug)]
pub(super) struct TargetedLifeCounter {
    controller: Seat,
    source: Visit,
    colors: u8,
    count: u16,
    pub(super) target: Visit,
}

impl TargetedLifeCounter {
    fn controlled_target(body: &InPlay, controller: Seat, colors: u8) -> bool {
        (body.card.has_type("Creature") || body.card.has_type("Enchantment"))
            && body.permanent_targetable_from(controller, controller, colors)
    }
    fn legal(self, game: &Game, target: PermanentRef) -> bool {
        target.controller == self.controller
            && game.permanent_by_ref(target).is_some_and(|body| {
                Self::controlled_target(
                    body,
                    self.controller,
                    self.source.source_colors(game, self.colors),
                )
            })
    }
    pub(super) fn resolve(self, game: &mut Game) {
        if let Some(target) = self.target.find(game)
            && self.legal(game, target)
        {
            game.put_plus_counters(self.controller, target.controller, target.id, self.count);
        }
    }
}

impl Game<'_> {
    pub(super) fn life_trigger_stack_item<'a>(
        &self,
        controller: Seat,
        trigger: PendingLifeTrigger<'a>,
    ) -> Option<StackItem<'a>> {
        let (source, colors, count) = match trigger {
            PendingLifeTrigger::OnSource(id, n) => {
                return Some(StackItem::PutPlusCounters(controller, id, n));
            }
            PendingLifeTrigger::Targeted {
                source,
                colors,
                count,
            } => (source, colors, count),
            PendingLifeTrigger::Recover(pending) => {
                return Some(StackItem::LifeGainRecovery(pending));
            }
            PendingLifeTrigger::Changed(pending) => return pending.announce(self),
        };
        let current_colors = source.source_colors(self, colors);
        let target = self
            .player(controller)
            .battlefield
            .iter()
            .filter(|b| TargetedLifeCounter::controlled_target(b, controller, current_colors))
            .max_by_key(|b| crate::state_evaluator::creature(b))?;
        Some(StackItem::TargetedLifeCounter(TargetedLifeCounter {
            controller,
            source,
            colors,
            count,
            target: Visit::of(target)?,
        }))
    }
    pub fn choose_life_gain_counter_target(
        &mut self,
        target: PermanentRef,
    ) -> Result<(), &'static str> {
        let Some(&StackItem::TargetedLifeCounter(pending)) = self.stack.last() else {
            return Err("expected a targeted life gain trigger");
        };
        if !pending.legal(self, target) {
            return Err("illegal life gain counter target");
        }
        let visit = self
            .permanent_by_ref(target)
            .and_then(Visit::of)
            .ok_or("missing life gain counter target")?;
        if let Some(StackItem::TargetedLifeCounter(item)) = self.stack.iter_mut().last() {
            item.target = visit;
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CounterScope {
    SelfCard,
    ControlledCreature,
    ControlledPermanent,
    ControlledArtifactOrCreature,
    ControlledPlayer,
    AnyCreature,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CounterModifier {
    Add(u16),
    Subtract(u16),
    Double,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CounterFilter {
    All,
    Plus,
    Minus,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CounterReplacement {
    pub scope: CounterScope,
    pub filter: CounterFilter,
    pub modifier: CounterModifier,
    pub only_effects: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TokenMultiplier {
    Controller,
    BothPlayers,
}
impl TokenMultiplier {
    pub(super) fn applies(self, source: Seat, recipient: Seat) -> bool {
        self == Self::BothPlayers || source == recipient
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct EntryCounters<'a> {
    pub excluded_creature_type: &'a str,
    pub amount: u16,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AttackTrigger {
    PayEnergyForCounters { energy: u16, counters: u16 },
    DoubleCreatureCounters,
    CountersOnTappedCreatures(u16),
    TargetCounters { count: u16, attacking_only: bool },
    GiveAnotherAttackerFlying,
    DefenderRevealsLand,
    DefenderExilesTop(u16),
    PlayFromGraveyard,
    ProtectOtherAttackers,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AttackCounterDoubler {
    Source,
    ControlledWithCounters,
    Equipped,
    Attached,
}

impl AttackCounterDoubler {
    fn matches(
        self,
        controller: Seat,
        source: &InPlay,
        target: PermanentRef,
        attacker: &InPlay,
    ) -> bool {
        match self {
            Self::Source => controller == target.controller && source.id == target.id,
            Self::ControlledWithCounters => {
                controller == target.controller && attacker.plus_one_counters > 0
            }
            Self::Equipped => {
                source.is_equipment() && source.equipment_target(controller) == Some(target)
            }
            Self::Attached => {
                source.enchanted == Some(target)
                    || source.equipment_target(controller) == Some(target)
            }
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) enum EntryOrigin {
    Hand,
    Command,
    AttractionDeck,
    Library,
    LibraryWithCounters(u16),
    Exile,
    ExileWithCounters(u16),
    Stack {
        from_hand: bool,
        from_graveyard: bool,
        bloodthirst_granted: u16,
    },
    Token,
    Graveyard {
        counter: Option<super::zone::ReturnCounter>,
        creatures: usize,
    },
}
impl EntryOrigin {
    pub(super) fn from_graveyard(
        cards: &[Card],
        counter: Option<super::zone::ReturnCounter>,
    ) -> Self {
        Self::Graveyard {
            counter,
            creatures: cards.iter().filter(|c| c.has_type("Creature")).count(),
        }
    }
}

#[derive(Clone, Copy, Default)]
pub(super) struct Counters {
    pub plus: u16,
    pub minus: u16,
    pub charge: u16,
    pub depletion: u16,
    pub mining: u16,
    pub storage: u16,
    pub wish: u16,
    pub ice: u16,
    pub loyalty: u16,
    pub defense: u16,
    pub age: u16,
    pub fade: u16,
    pub stun: u16,
    pub shield: u16,
    pub finality: u16,
    pub lore: u16,
    pub burden: u16,
    pub time: u16,
    pub(super) energy: u16,
    pub(super) experience: u16,
    pub(super) tickets: u16,
    pub(super) poison: u16,
}

#[derive(Clone, Copy)]
pub(super) enum Recipient<'a> {
    Card(&'a Card<'a>, Option<u64>),
    Player,
}

impl Recipient<'_> {
    pub(super) fn prohibited_by(self, source: &Card) -> bool {
        match self {
            Self::Player => source.prevent_player_counters,
            Self::Card(card, _) => {
                source.prevent_permanent_counters
                    && ["Creature", "Artifact", "Enchantment", "Land"]
                        .iter()
                        .any(|ty| card.has_type(ty))
            }
        }
    }
}

impl CounterScope {
    fn matches(self, recipient: Recipient, host: Option<(u64, bool)>) -> bool {
        let controlled = host.is_none_or(|(_, owned)| owned);
        match recipient {
            Recipient::Player => controlled && self == Self::ControlledPlayer,
            Recipient::Card(card, id) => match self {
                Self::SelfCard => controlled && id == host.map(|(source, _)| source),
                Self::ControlledCreature => controlled && card.has_type("Creature"),
                Self::ControlledPermanent => controlled,
                Self::ControlledArtifactOrCreature => {
                    controlled && (card.has_type("Creature") || card.has_type("Artifact"))
                }
                Self::AnyCreature => card.has_type("Creature"),
                Self::ControlledPlayer => false,
            },
        }
    }
}

impl CounterModifier {
    fn apply(self, amount: &mut u16) -> bool {
        if *amount == 0 {
            return false;
        }
        *amount = match self {
            Self::Add(n) => amount.saturating_add(n),
            Self::Subtract(n) => amount.saturating_sub(n),
            Self::Double => amount.saturating_mul(2),
        };
        true
    }
}

impl CounterReplacement {
    fn apply(self, amounts: &mut Counters) -> bool {
        match self.filter {
            CounterFilter::Plus => return self.modifier.apply(&mut amounts.plus),
            CounterFilter::Minus => return self.modifier.apply(&mut amounts.minus),
            CounterFilter::All => {}
        }
        let mut applied = false;
        for count in [
            &mut amounts.plus,
            &mut amounts.minus,
            &mut amounts.charge,
            &mut amounts.depletion,
            &mut amounts.mining,
            &mut amounts.storage,
            &mut amounts.wish,
            &mut amounts.ice,
            &mut amounts.loyalty,
            &mut amounts.defense,
            &mut amounts.age,
            &mut amounts.fade,
            &mut amounts.stun,
            &mut amounts.shield,
            &mut amounts.finality,
            &mut amounts.lore,
            &mut amounts.burden,
            &mut amounts.time,
            &mut amounts.energy,
            &mut amounts.experience,
            &mut amounts.tickets,
            &mut amounts.poison,
        ] {
            applied |= self.modifier.apply(count);
        }
        applied
    }
}

// Forge's AI selects the first applicable replacement and visits the candidates
// again after each change. An entry grant can enable an earlier replacement.
// Once used, a replacement cannot modify any later grant in that same move.
#[derive(Default)]
struct Placement {
    amounts: Counters,
    waiting: Vec<CounterReplacement>,
}

impl Placement {
    fn grant(&mut self, plus: u16, minus: u16, charge: u16, ice: u16, fade: u16) {
        self.amounts.plus = self.amounts.plus.saturating_add(plus);
        self.amounts.minus = self.amounts.minus.saturating_add(minus);
        self.amounts.charge = self.amounts.charge.saturating_add(charge);
        self.amounts.ice = self.amounts.ice.saturating_add(ice);
        self.amounts.fade = self.amounts.fade.saturating_add(fade);
        if plus != 0 || minus != 0 || charge != 0 || ice != 0 || fade != 0 {
            self.waiting.retain(|rule| !rule.apply(&mut self.amounts));
        }
    }

    fn rules(&mut self, card: &Card, recipient: Recipient, host: Option<(u64, bool)>) {
        for &rule in &card.counter_replacements {
            if (host.is_some() || rule.scope == CounterScope::SelfCard)
                && rule.scope.matches(recipient, host)
                && !rule.apply(&mut self.amounts)
            {
                self.waiting.push(rule);
            }
        }
    }

    fn entering_card(&mut self, card: &Card, bonus_counters: u16) {
        self.rules(card, Recipient::Card(card, None), None);
        if card.has_type("Saga") && !card.chapters.is_empty() {
            self.amounts.lore = 1;
            self.waiting.retain(|rule| !rule.apply(&mut self.amounts));
        }
        if let super::Permanent::Planeswalker { starting_loyalty } = card.permanent {
            self.amounts.loyalty = self.amounts.loyalty.saturating_add(starting_loyalty);
            self.waiting.retain(|rule| !rule.apply(&mut self.amounts));
            if card.keywords.compleated {
                // Forge applies the Compleated entry replacement after placing starting loyalty.
                self.amounts.loyalty = self
                    .amounts
                    .loyalty
                    .saturating_sub(u16::try_from(card.phyrexian_life_paid).unwrap_or(u16::MAX));
            }
        }
        if let super::Permanent::Siege { starting_defense } = card.permanent {
            self.amounts.defense = self.amounts.defense.saturating_add(starting_defense);
            self.waiting.retain(|rule| !rule.apply(&mut self.amounts));
        }
        let rules = card.entry_rule_counters;
        if rules != Default::default() {
            self.amounts.shield = self.amounts.shield.saturating_add(rules.shield);
            self.amounts.stun = self.amounts.stun.saturating_add(rules.stun);
            self.amounts.finality = self.amounts.finality.saturating_add(rules.finality);
            self.waiting.retain(|rule| !rule.apply(&mut self.amounts));
        }
        for amount in card.modular.iter() {
            self.grant(amount.counters(card.cast_mana), 0, 0, 0, 0);
        }
        if let Some((kind, multiplier)) = card.sunburst {
            let n = card.cast_mana.color_count().saturating_mul(multiplier);
            self.grant_stat(kind, n);
        }
        if let Some(super::TapOnEntry::TappedWithCounters(kind, n)) = card.tap_on_entry {
            self.grant_stat(kind, n);
        }
        self.grant_stat(super::StatCounter::Mining, card.enters_with_mining);
        self.grant_stat(super::StatCounter::Depletion, card.enters_with_depletion);
        self.grant_stat(super::StatCounter::Storage, card.enters_with_storage);
        self.grant_stat(super::StatCounter::Wish, card.enters_with_wish);
        self.grant(
            card.enters_with_counters
                .saturating_add(bonus_counters)
                .saturating_add(if card.enters_with_x_plus {
                    card.x_paid
                } else {
                    0
                })
                .saturating_add(card.escape_entry_counters.map_or(0, |(normal, escaped)| {
                    if card.escaped { escaped } else { normal }
                })),
            card.enters_with_minus_counters,
            card.enters_with_charge
                .saturating_add(if card.enters_with_x_charge {
                    card.x_paid
                } else {
                    0
                }),
            card.enters_with_ice,
            card.fading.unwrap_or(0),
        );
    }

    fn grant_stat(&mut self, kind: super::StatCounter, n: u16) {
        if n != 0 {
            let amount = self.amounts.stat_mut(kind);
            *amount = amount.saturating_add(n);
            self.waiting.retain(|rule| !rule.apply(&mut self.amounts));
        }
    }
}

impl Counters {
    pub(super) fn stat(mut self, kind: super::StatCounter) -> u16 {
        *self.stat_mut(kind)
    }

    pub(super) fn stat_mut(&mut self, kind: super::StatCounter) -> &mut u16 {
        match kind {
            super::StatCounter::Plus => &mut self.plus,
            super::StatCounter::Minus => &mut self.minus,
            super::StatCounter::Charge => &mut self.charge,
            super::StatCounter::Depletion => &mut self.depletion,
            super::StatCounter::Mining => &mut self.mining,
            super::StatCounter::Storage => &mut self.storage,
            super::StatCounter::Wish => &mut self.wish,
            super::StatCounter::Time => &mut self.time,
            super::StatCounter::Stun => &mut self.stun,
        }
    }

    pub(super) fn entering<const N: usize>(
        players: [Option<&Player>; N],
        seat: Seat,
        card: &Card,
        origin: EntryOrigin,
        riot_counters: u16,
        copy_counters: super::entry_copy::CopyEntryCounters,
        opponent_damage: u32,
    ) -> Self {
        let mut event = Placement::default();
        let returning = match origin {
            EntryOrigin::Graveyard { counter, .. } => counter,
            _ => None,
        };
        match returning {
            Some(super::zone::ReturnCounter::PlusOne) => event.amounts.plus = 1,
            Some(super::zone::ReturnCounter::MinusOne) => event.amounts.minus = 1,
            Some(super::zone::ReturnCounter::Stun(amount)) => event.amounts.stun = amount,
            None => {}
        }
        if let EntryOrigin::ExileWithCounters(amount) | EntryOrigin::LibraryWithCounters(amount) =
            origin
        {
            event.amounts.plus = amount;
        }
        use super::entry_copy::CopyEntryCounters;
        match copy_counters {
            CopyEntryCounters::None => {}
            CopyEntryCounters::Plus(n) => event.amounts.plus = event.amounts.plus.saturating_add(n),
            CopyEntryCounters::CreatureOrWalker => {
                if card.has_type("Creature") {
                    event.amounts.plus = event.amounts.plus.saturating_add(1);
                }
                if card.has_type("Planeswalker") {
                    event.amounts.loyalty = 1;
                }
            }
        }
        let creature = matches!(card.permanent, super::Permanent::Creature { .. });
        if !creature
            && card.chapters.is_empty()
            && !matches!(
                card.permanent,
                super::Permanent::Planeswalker { .. } | super::Permanent::Siege { .. }
            )
            && riot_counters == 0
            && card.enters_with_counters == 0
            && !card.counters_for_delved_spells
            && card.modular.is_empty()
            && card.entry_rule_counters == Default::default()
            && card.counters_unless_cast_from_hand == 0
            && card.enters_with_minus_counters == 0
            && card.enters_with_ice == 0
            && card.fading.is_none()
            && !card.enters_with_x_charge
            && card.enters_with_charge == 0
            && card.enters_with_depletion == 0
            && card.enters_with_mining == 0
            && card.enters_with_storage == 0
            && card.enters_with_wish == 0
            && card.sunburst.is_none()
            && !matches!(
                card.tap_on_entry,
                Some(super::TapOnEntry::TappedWithCounters(..))
            )
            && !matches!(
                origin,
                EntryOrigin::ExileWithCounters(_) | EntryOrigin::LibraryWithCounters(_)
            )
            && returning.is_none()
        {
            return event.amounts;
        }
        let grave_counters = if card.graveyard_creature_counters {
            let count = match origin {
                EntryOrigin::Graveyard { creatures, .. } => creatures,
                _ => players[seat as usize].map_or(0, |p| {
                    p.graveyard
                        .iter()
                        .filter(|c| c.has_type("Creature"))
                        .count()
                }),
            };
            u16::try_from(count).unwrap_or(u16::MAX)
        } else {
            0
        };
        let bonus_counters = if matches!(
            origin,
            EntryOrigin::Stack {
                from_hand: true,
                ..
            }
        ) {
            grave_counters
        } else {
            grave_counters.saturating_add(card.counters_unless_cast_from_hand)
        };
        let bloodthirst = if opponent_damage == 0 || card.intrinsic_abilities_removed {
            0
        } else {
            let granted = match origin {
                EntryOrigin::Stack {
                    bloodthirst_granted,
                    ..
                } => bloodthirst_granted,
                _ => 0,
            };
            granted
                .saturating_add(card.keywords.bloodthirst)
                .saturating_add(
                    u16::try_from(opponent_damage)
                        .unwrap_or(u16::MAX)
                        .saturating_mul(card.keywords.bloodthirst_x),
                )
        };
        let bonus_counters = bonus_counters.saturating_add(bloodthirst);
        let bonus_counters = bonus_counters.saturating_add(
            if card.counters_for_delved_spells
                && !card.intrinsic_abilities_removed
                && matches!(origin, EntryOrigin::Stack { .. })
            {
                let count = card
                    .delve_cards
                    .iter()
                    .flat_map(|cards| cards.iter())
                    .filter(|link| {
                        players
                            .get(link.owner as usize)
                            .copied()
                            .flatten()
                            .is_some_and(|player| {
                                player.exile.iter().any(|exiled| {
                                    exiled.exile_id == Some(link.exile_id)
                                        && !exiled.face_down
                                        && (exiled.has_type("Instant")
                                            || exiled.has_type("Sorcery"))
                                })
                            })
                    })
                    .count();
                u16::try_from(count).unwrap_or(u16::MAX)
            } else {
                0
            },
        );
        for (i, p) in players.into_iter().enumerate() {
            let Some(p) = p else { continue };
            let own = i == seat as usize;
            // Graveyards and hands precede battlefields in Game.forEachCardInGame.
            if own
                && matches!(
                    origin,
                    EntryOrigin::Graveyard { .. }
                        | EntryOrigin::Hand
                        | EntryOrigin::Library
                        | EntryOrigin::LibraryWithCounters(_)
                )
            {
                event.entering_card(card, bonus_counters);
            }
            for source in &p.battlefield {
                if Recipient::Card(card, None).prohibited_by(&source.card) {
                    return Self::default();
                }
                event.rules(
                    &source.card,
                    Recipient::Card(card, None),
                    Some((source.id, own)),
                );
                if own
                    && creature
                    && let Some(grant) = source.card.grant_entry_counters
                    && !card.has_type(grant.excluded_creature_type)
                {
                    event.grant(grant.amount, 0, 0, 0, 0);
                }
            }
            // Inbound tokens follow their controller's battlefield.
            if own
                && matches!(
                    origin,
                    EntryOrigin::Token
                        | EntryOrigin::Exile
                        | EntryOrigin::ExileWithCounters(_)
                        | EntryOrigin::Command
                )
            {
                event.entering_card(card, bonus_counters);
            }
        }
        if matches!(origin, EntryOrigin::Stack { .. }) {
            event.entering_card(card, bonus_counters);
        }
        for _ in 0..riot_counters {
            event.grant(1, 0, 0, 0, 0);
        }
        if creature
            && players[seat as usize]
                .is_some_and(|p| p.battlefield.iter().any(|b| b.card.damage_rules.no_minus))
        {
            event.amounts.minus = 0;
        }
        event.amounts
    }
}
impl super::InPlay<'_> {
    /// One stun counter replaces an untap event. An already untapped permanent has no such event.
    pub(super) fn set_tapped_by_effect(
        &mut self,
        tapped: bool,
        events: &mut super::events::EventLog,
    ) {
        if tapped {
            self.set_tapped(true, events);
        } else {
            self.untap(events);
        }
    }

    pub(crate) fn untap(&mut self, events: &mut super::events::EventLog) {
        if self.tapped {
            if self.has_rule_counter_replacement(super::rule_counters::Replacement::Untap) {
                self.stun_counters -= 1;
            } else {
                self.set_tapped(false, events);
            }
        }
    }
}

impl Game<'_> {
    pub(super) fn replace_counters(
        &self,
        seat: Seat,
        recipient: Recipient,
        mut counts: Counters,
        by_effect: bool,
    ) -> Counters {
        let mut eligible_effect = by_effect;
        let mut deferred = Vec::new();
        let partner = self.shared_partner(seat).map(|p| p as usize);
        for (i, p) in self.players.iter().enumerate() {
            for source in &p.battlefield {
                match recipient {
                    Recipient::Player
                        if (i == seat as usize || Some(i) == partner)
                            && source.card.damage_rules.no_poison =>
                    {
                        counts.poison = 0
                    }
                    Recipient::Card(card, _)
                        if i == seat as usize
                            && card.has_type("Creature")
                            && source.card.damage_rules.no_minus =>
                    {
                        counts.minus = 0;
                    }
                    _ => {}
                }
                if recipient.prohibited_by(&source.card) {
                    return Counters::default();
                }
                for &rule in &source.card.counter_replacements {
                    if !rule
                        .scope
                        .matches(recipient, Some((source.id, i == seat as usize)))
                    {
                        continue;
                    }
                    if rule.only_effects && !eligible_effect {
                        deferred.push(rule);
                    } else if rule.apply(&mut counts) && !eligible_effect {
                        // CR 614.16: a replacement effect has now modified the placement.
                        eligible_effect = true;
                        for earlier in deferred.drain(..) {
                            earlier.apply(&mut counts);
                        }
                    }
                }
            }
        }
        counts
    }

    pub(crate) fn put_plus_counters(&mut self, placer: Seat, seat: Seat, id: u64, n: u16) {
        self.place_stat_counters(placer, seat, id, super::StatCounter::Plus, n);
    }

    pub(super) fn give_poison(&mut self, seat: Seat, n: u16, by_effect: bool) {
        let count = self.replace_counters(
            seat,
            Recipient::Player,
            Counters {
                poison: n,
                ..Default::default()
            },
            by_effect,
        );
        self.add_poison(seat, count.poison);
    }

    /// Add poison counters as an effect and then check state-based actions.
    pub fn put_poison_counters(&mut self, seat: Seat, amount: u16) {
        self.give_poison(seat, amount, true);
        self.check_losses();
    }

    pub(super) fn add_poison(&mut self, seat: Seat, amount: u16) {
        let poison = self.player(seat).poison.saturating_add(amount);
        self.player_mut(seat).poison = poison;
        if let Some(partner) = self.shared_partner(seat) {
            self.player_mut(partner).poison = poison;
        }
    }

    pub fn gain_tickets(&mut self, seat: Seat, n: u16) {
        let delta = self.replace_counters(
            seat,
            Recipient::Player,
            Counters {
                tickets: n,
                ..Default::default()
            },
            true,
        );
        let p = self.player_mut(seat);
        p.tickets = p.tickets.saturating_add(delta.tickets);
    }
    pub fn gain_experience(&mut self, seat: Seat, n: u16) {
        let delta = self.replace_counters(
            seat,
            Recipient::Player,
            Counters {
                experience: n,
                ..Default::default()
            },
            true,
        );
        let p = self.player_mut(seat);
        p.experience = p.experience.saturating_add(delta.experience);
    }

    pub(super) fn gain_energy(&mut self, seat: Seat, n: u16) {
        let count = self.replace_counters(
            seat,
            Recipient::Player,
            Counters {
                energy: n,
                ..Default::default()
            },
            true,
        );
        let p = self.player_mut(seat);
        p.energy = p.energy.saturating_add(count.energy);
    }

    pub(super) fn token_count(&self, seat: Seat, amount: usize) -> Result<usize, &'static str> {
        let mut amount = amount;
        for source in self.seat_order_from(seat) {
            for body in &self.player(source).battlefield {
                if body
                    .card
                    .token_multiplier
                    .is_some_and(|m| m.applies(source, seat))
                {
                    amount = amount.checked_mul(2).ok_or("token count overflow")?;
                }
            }
        }
        Ok(amount)
    }

    pub(crate) fn attacking_counter_triggers(
        &self,
        attackers: impl IntoIterator<Item = PermanentRef>,
        modifiers: &super::trigger_sources::Sources,
    ) -> Vec<(Seat, super::control::Visit, usize)> {
        let mut pending = Vec::new();
        if !self.players.iter().any(|p| p.seen_attack_counter_doubler) {
            return pending;
        }
        for target in attackers {
            let Some(attacker) = self.permanent_by_ref(target) else {
                continue;
            };
            let Some(visit) = super::control::Visit::of(attacker) else {
                continue;
            };
            for controller in self.turn_order() {
                let player = self.player(controller);
                if !player.seen_attack_counter_doubler {
                    continue;
                }
                for source in &player.battlefield {
                    if source
                        .card
                        .attack_counter_doubler
                        .is_some_and(|rule| rule.matches(controller, source, target, attacker))
                    {
                        pending.push((controller, visit, modifiers.count(controller, source)));
                    }
                }
            }
        }
        pending
    }

    pub(crate) fn double_attacker_counters(&mut self, placer: Seat, visit: super::control::Visit) {
        if let Some(target) = visit.find(self) {
            let count = self
                .permanent_by_ref(target)
                .map_or(0, |body| body.plus_one_counters);
            if count > 0 {
                self.put_plus_counters(placer, target.controller, target.id, count);
            }
        }
    }

    pub(crate) fn resolve_attack_trigger(
        &mut self,
        seat: Seat,
        id: u64,
        defending: Seat,
        trigger: AttackTrigger,
        pay: bool,
    ) {
        match trigger {
            AttackTrigger::PayEnergyForCounters { energy, counters } => {
                if pay && self.player(seat).energy >= energy {
                    self.player_mut(seat).energy -= energy;
                    self.put_plus_counters(seat, seat, id, counters);
                }
            }
            AttackTrigger::DefenderRevealsLand => self.reveal_top_land(defending),
            AttackTrigger::DefenderExilesTop(count) => {
                for _ in 0..count {
                    let Some(card) = self.player_mut(defending).library.pop() else {
                        break;
                    };
                    self.move_card(defending, card, super::Destination::Exile);
                }
            }
            AttackTrigger::GiveAnotherAttackerFlying => {
                unreachable!("requires another attacking creature as a target")
            }
            AttackTrigger::PlayFromGraveyard => {
                unreachable!("resolves with a graveyard cast choice")
            }
            AttackTrigger::ProtectOtherAttackers => {
                unreachable!("requires the source's battlefield visit")
            }
            AttackTrigger::TargetCounters {
                count,
                attacking_only,
            } => {
                let Some(host) = self.permanent_by_ref(PermanentRef {
                    controller: seat,
                    id,
                }) else {
                    return;
                };
                let mut pending = super::targeted_permanents::Pending::counters(seat, host, count)
                    .with_attacking_only(attacking_only);
                if pending.announce_target(self) {
                    self.resolve_targeted_permanents(pending, super::ResolutionChoice::Auto)
                        .expect("attack counter placement has no resolving choices");
                }
            }
            AttackTrigger::CountersOnTappedCreatures(_) | AttackTrigger::DoubleCreatureCounters => {
                let affected: Vec<_> = self
                    .player(seat)
                    .battlefield
                    .iter()
                    .filter(|b| b.power_toughness().is_some())
                    .filter_map(|b| match trigger {
                        AttackTrigger::CountersOnTappedCreatures(n) if b.tapped => Some((b.id, n)),
                        AttackTrigger::DoubleCreatureCounters if b.plus_one_counters > 0 => {
                            Some((b.id, b.plus_one_counters))
                        }
                        _ => None,
                    })
                    .collect();
                let placed: Vec<_> = affected
                    .into_iter()
                    .map(|(id, n)| {
                        (
                            id,
                            self.apply_stat_counters(seat, id, super::StatCounter::Plus, n),
                        )
                    })
                    .collect();
                self.observe_placed_plus_counters(seat, seat, &placed);
            }
        }
    }
}
