//! Movement after a spell or ability removes a permanent. Library draws pop the last card.
use super::{Card, Game, InPlay, Seat, StackItem, Target};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum GraveyardShuffle {
    SelfCard,
    AllCards,
}

#[derive(Clone, Copy, Debug)]
pub(super) enum ReturnCounter {
    PlusOne,
    MinusOne,
    Stun(u16),
}

#[derive(Copy, Clone, Debug, Eq, PartialEq)]
pub struct GraveyardReturn<'a> {
    pub(crate) filter: &'a str,
    pub(crate) gain_control: bool,
    pub(crate) tapped: bool,
}
impl<'a> GraveyardReturn<'a> {
    pub fn from_script(script: &'a str) -> Result<Self, String> {
        crate::spell_script::graveyard_return(script)
    }
    fn matches(self, card: &Card, own: bool, from_battlefield: &[u64]) -> bool {
        self.filter.split(',').any(|filter| {
            let (ty, scope) = filter.split_once('.').unwrap_or((filter, ""));
            scope.split('+').all(|q| match q {
                "YouOwn" | "YouCtrl" => own,
                "ThisTurnEnteredFrom_Battlefield" => card
                    .graveyard_id
                    .is_some_and(|id| from_battlefield.binary_search(&id).is_ok()),
                _ => q.is_empty(),
            }) && if ty == "Permanent" {
                [
                    "Land",
                    "Creature",
                    "Artifact",
                    "Enchantment",
                    "Planeswalker",
                    "Battle",
                ]
                .iter()
                .any(|ty| card.has_type(ty))
            } else {
                card.has_type(ty)
            }
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GraveyardExileRule {
    All,
    OpposingNontoken,
    OpposingNontokenWithVoid,
    OpposingCreatureDeaths,
    InstantOrSorcery,
}

#[derive(Clone, Copy, Default)]
struct GraveyardExiles {
    all: bool,
    nontoken: [bool; Seat::MAX],
    with_void: [bool; Seat::MAX],
    creature_deaths: [bool; Seat::MAX],
    instant_or_sorcery: bool,
}
impl GraveyardExiles {
    fn replacements(
        self,
        owner: Seat,
        battlefield_controller: Option<Seat>,
        card: &Card,
        play_from_graveyard: bool,
    ) -> ExileReplacements {
        let plain = self.all
            || (self.nontoken[owner as usize] && !card.is_token)
            || battlefield_controller.is_some_and(|seat| {
                self.creature_deaths[seat as usize] && card.has_type("Creature")
            })
            || (self.instant_or_sorcery && (card.has_type("Instant") || card.has_type("Sorcery")))
            || (!card.is_token && play_from_graveyard);
        ExileReplacements {
            plain,
            with_void: self.with_void[owner as usize] && !card.is_token,
        }
    }
}

#[derive(Clone, Copy)]
struct ExileReplacements {
    plain: bool,
    with_void: bool,
}

#[derive(Clone, Copy)]
struct Arrival {
    zone: Destination,
    void_counter: bool,
}

impl Arrival {
    const VOID_EXILE: Self = Self {
        zone: Destination::Exile,
        void_counter: true,
    };
}

impl From<Destination> for Arrival {
    fn from(zone: Destination) -> Self {
        Self {
            zone,
            void_counter: false,
        }
    }
}

#[derive(Copy, Clone, Debug, Eq, PartialEq)]
pub enum Destination {
    Graveyard,
    Junkyard,
    Exile,
    Hand,
    Library(i16),
    ShuffleIntoLibrary,
}

pub(crate) fn permanent_matches_sweep(body: &InPlay, kinds: &str) -> bool {
    if kinds == "Permanent.nonLand" {
        !body.card.is_land()
    } else {
        kinds.split(',').any(|kind| body.card.has_type(kind))
    }
}

#[derive(Clone, Debug)]
pub(super) struct Departure<'a> {
    controller: Seat,
    destination: Destination,
    observed: std::sync::Arc<InPlay<'a>>,
    copied_view: Option<std::sync::Arc<InPlay<'a>>>,
    attachments: Box<[super::card_identity::CardId]>,
    enchanted: Option<super::control::Visit>,
}

impl<'a> Departure<'a> {
    fn view(&self) -> &InPlay<'a> {
        self.copied_view.as_deref().unwrap_or(&self.observed)
    }

    pub(super) fn same_checkpoint(&self, other: &Self) -> bool {
        self.controller == other.controller
            && self.destination == other.destination
            && self.attachments == other.attachments
            && self.enchanted == other.enchanted
            && (std::sync::Arc::ptr_eq(&self.observed, &other.observed)
                || self.observed.same_checkpoint(&other.observed))
            && match (&self.copied_view, &other.copied_view) {
                (None, None) => true,
                (Some(a), Some(b)) => std::sync::Arc::ptr_eq(a, b) || a.same_checkpoint(b),
                _ => self.view().same_checkpoint(other.view()),
            }
    }
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LifeAmount {
    Literal(u16),
    Power,
    Toughness,
}
impl InPlay<'_> {
    pub(crate) fn permanent_targetable_from(
        &self,
        caster: Seat,
        controller: Seat,
        colors: u8,
    ) -> bool {
        !self.has_shroud()
            && (caster == controller || !self.has_hexproof())
            && !self.keywords().protected_from(colors)
    }
    fn can_exile_for_entry(&self, colors: u8) -> bool {
        !self.card.is_land()
            && !self.has_shroud()
            && !self.has_hexproof()
            && !self.keywords().protected_from(colors)
    }
}
impl<'a> InPlay<'a> {
    pub(super) fn into_physical_card(self) -> Card<'a> {
        if let Some(mut original) = self
            .printed_before_copy
            .or(self.before_temporary_copy)
            .or(self.before_land_type)
        {
            self.card.transfer_physical_modifications(&mut original);
            original.exiled_by = self.card.exiled_by;
            *original
        } else {
            self.card
        }
    }
}
impl<'a> Card<'a> {
    pub(crate) fn destruction_types(&self) -> Option<&'a str> {
        self.spell.iter().find_map(|e| {
            if let super::Effect::DestroyMatchingPermanent { restriction, .. } = e {
                Some(*restriction)
            } else {
                None
            }
        })
    }
}
impl<'a> Game<'a> {
    pub(super) fn leave_battlefield(
        &mut self,
        controller: Seat,
        body: InPlay<'a>,
        to: Destination,
    ) {
        self.leave_together([(controller, body)], to);
    }

    /// The controller of a departing permanent orders competing death replacements.
    pub fn prefer_death_token_replacement(&mut self, affected: Seat, first: bool) {
        self.prefer_death_token_replacement[affected as usize] = first;
    }

    /// Choose exile with a void counter when it competes with another graveyard replacement.
    pub fn prefer_void_counter_replacement(&mut self, affected: Seat, first: bool) {
        self.prefer_void_counter_replacement[affected as usize] = first;
    }

    pub(super) fn reset_departures(&mut self) {
        self.departure_turn = self.turn;
        self.departed.clear();
        for visits in &mut self.battlefield_graveyard_visits {
            visits.clear();
        }
    }

    /// Battlefield characteristics and controller immediately before each departure this turn.
    pub fn left_battlefield_this_turn(
        &self,
    ) -> impl ExactSizeIterator<Item = (Seat, &InPlay<'a>)> + DoubleEndedIterator {
        let history = if self.departure_turn == self.turn {
            self.departed.as_slice()
        } else {
            &[]
        };
        history.iter().map(|entry| (entry.controller, entry.view()))
    }

    pub(super) fn graveyard_entries_this_turn(
        &self,
    ) -> impl Iterator<Item = (Seat, &InPlay<'a>)> + Clone {
        self.departed
            .iter()
            .filter(|entry| {
                self.departure_turn == self.turn && entry.destination == Destination::Graveyard
            })
            .map(|entry| (entry.controller, entry.observed.as_ref()))
    }

    pub(super) fn departed_with_attachment(
        &self,
        host: super::control::Visit,
        attachment: super::card_identity::CardId,
    ) -> bool {
        self.departure_turn == self.turn
            && self.departed.iter().rev().any(|entry| {
                super::control::Visit::of(&entry.observed) == Some(host)
                    && entry.attachments.contains(&attachment)
            })
    }

    fn permanent_including_phased(
        &self,
        reference: super::depths::PermanentRef,
    ) -> Option<&InPlay<'a>> {
        self.player(reference.controller)
            .battlefield_including_phased()
            .find(|body| body.id == reference.id)
    }

    /// Find what a resolving ability's Aura enchants, or last enchanted if the Aura left.
    pub(super) fn enchanted_for_resolution(
        &self,
        source: super::control::Visit,
    ) -> Option<&InPlay<'a>> {
        if let Some(aura) = source.current_including_phased(self) {
            return self.permanent_including_phased(aura.enchanted?);
        }
        if self.departure_turn != self.turn {
            return None;
        }
        self.departed
            .iter()
            .rev()
            .find(|entry| super::control::Visit::of(&entry.observed) == Some(source))?
            .enchanted?
            .current_including_phased(self)
    }

    pub fn revolt(&self, controller: Seat) -> bool {
        self.left_battlefield_this_turn()
            .any(|(seat, _)| seat == controller)
    }

    /// GameCopier takes the copy's last-known information from the physical card's current
    /// zone, then restores its former controller. Vanished tokens supply their copiable face.
    pub(super) fn copy_departure_states(&mut self) {
        let mut history = std::mem::take(&mut self.departed);
        for entry in &mut history {
            let remembered = entry.view();
            let id = remembered.card.game_id;
            let current_body = self
                .players
                .iter()
                .flat_map(|p| p.battlefield_including_phased())
                .find(|b| id.is_some() && b.card.game_id == id);
            let snapshot = if let Some(b) = current_body {
                b.clone()
            } else {
                let card = self
                    .players
                    .iter()
                    .flat_map(|p| p.cards_in_zone_order())
                    .chain(self.stack_cards())
                    .find(|c| id.is_some() && c.game_id == id)
                    .unwrap_or_else(|| remembered.copyable_card());
                InPlay::from_card(remembered.id, card.clone(), Default::default())
            };
            entry.copied_view = Some(std::sync::Arc::new(snapshot));
        }
        self.departed = history;
    }

    pub(super) fn leave_together<B>(&mut self, moved: B, to: Destination)
    where
        B: AsRef<[(Seat, InPlay<'a>)]> + IntoIterator<Item = (Seat, InPlay<'a>)>,
    {
        if to == Destination::Graveyard
            && self
                .players
                .iter()
                .any(|p| p.seen_owned_graveyard_counter_removal)
        {
            self.group_graveyard_moves(|game| game.leave_together_inner(moved, to));
        } else {
            self.leave_together_inner(moved, to);
        }
    }

    fn leave_together_inner<B>(&mut self, moved: B, to: Destination)
    where
        B: AsRef<[(Seat, InPlay<'a>)]> + IntoIterator<Item = (Seat, InPlay<'a>)>,
    {
        let departing = moved.as_ref();
        if departing.is_empty() {
            return;
        }
        // The entire departure batch sees the same attachment relationships.
        let mut attachments = std::collections::HashMap::<_, Vec<_>>::new();
        let before = self.seats().iter().flat_map(|&seat| {
            self.player(seat)
                .battlefield
                .iter()
                .map(move |body| (seat, body))
        });
        for (seat, body) in before.chain(departing.iter().map(|(seat, body)| (*seat, body))) {
            if let Some(target) = body.enchanted.or_else(|| body.equipment_target(seat))
                && let Some(id) = body.card.game_id
                && departing
                    .iter()
                    .any(|(seat, host)| *seat == target.controller && host.id == target.id)
            {
                attachments.entry(target).or_default().push(id);
            }
        }
        use super::zone_triggers::Modifiers;
        let rules = self.zone_trigger_modifiers(super::zone_triggers::Event::Death, departing);
        let exiles = self.graveyard_exiles(departing, to);
        let experience_watchers: [_; Seat::MAX] = std::array::from_fn(|index| {
            let Some(p) = self.players.get(index) else {
                return Vec::new();
            };
            if !p.seen_departure_experience {
                return Vec::new();
            }
            let s = Seat::ALL[index];
            p.battlefield
                .iter()
                .chain(
                    departing
                        .iter()
                        .filter(|(seat, _)| *seat == s)
                        .map(|(_, b)| b),
                )
                .filter_map(|b| {
                    b.card
                        .experience_on_nondeath_departure
                        .map(|n| (n, rules.sources.count(s, b)))
                })
                .collect::<Vec<_>>()
        });
        let sources = &rules.sources;
        let departure_counter_watchers: Vec<_> = self
            .seats()
            .iter()
            .copied()
            .filter(|&seat| self.player(seat).seen_departure_counters)
            .flat_map(|seat| {
                self.player(seat)
                    .battlefield
                    .iter()
                    .chain(
                        departing
                            .iter()
                            .filter(move |(controller, _)| *controller == seat)
                            .map(|(_, b)| b),
                    )
                    .filter_map(move |b| {
                        Some((
                            seat,
                            super::control::Visit::of(b)?,
                            b.card.counters_on_other_departure?,
                            sources.count(seat, b),
                        ))
                    })
            })
            .collect();
        let mut left_without_dying = [false; Seat::MAX];
        let mut watchers = [const { Vec::new() }; Seat::MAX];
        let mut copy_watchers = [const { Vec::new() }; Seat::MAX];
        let mut token_watchers = [const { Vec::new() }; Seat::MAX];
        let mut opposing_token_watchers = Vec::new();
        let mut transform_watchers = [const { Vec::new() }; Seat::MAX];
        let mut artifact_recovery_watchers = [const { Vec::new() }; Seat::MAX];
        let mut sticker_watchers = [const { Vec::new() }; Seat::MAX];
        let mut damage_watchers = Vec::new();
        let mut replacements = [None; Seat::MAX];
        let mut energy_watchers = [const { Vec::new() }; Seat::MAX];
        if to == Destination::Graveyard {
            for &seat in self.seats() {
                let prior_board = |s: Seat| {
                    self.player(s).battlefield.iter().chain(
                        departing
                            .iter()
                            .filter(move |(controller, _)| *controller == s)
                            .map(|(_, b)| b),
                    )
                };
                if self.player(seat).seen_opposing_death_tokens
                    && departing
                        .iter()
                        .any(|(s, body)| !self.allied(seat, *s) && body.power_toughness().is_some())
                {
                    opposing_token_watchers.extend(prior_board(seat).filter_map(|body| {
                        let rule = *body.card.dies_tokens.as_deref()?;
                        (rule.subject == super::zone_triggers::DeathTokenSubject::OpposingCreature)
                            .then_some((
                                seat,
                                body.card.edition,
                                rule,
                                rules.sources.count(seat, body),
                            ))
                    }));
                }
                if self.player(seat).seen_permanent_graveyard_energy
                    && departing.iter().any(|(controller, _)| *controller == seat)
                {
                    energy_watchers[seat as usize].extend(prior_board(seat).filter_map(|b| {
                        Some((
                            b.card.energy_on_permanent_graveyard?,
                            rules.sources.count(seat, b),
                        ))
                    }));
                }
                if self.player(seat).seen_artifact_death_recovery
                    && departing
                        .iter()
                        .any(|(s, b)| *s == seat && b.card.has_type("Artifact"))
                {
                    artifact_recovery_watchers[seat as usize].extend(prior_board(seat).filter_map(
                        |b| {
                            Some((
                                b.id,
                                b.card.artifact_death_recovery.as_ref()?.clone(),
                                rules.sources.count(seat, b),
                            ))
                        },
                    ));
                }
                if self.player(seat).seen_damage_rules && !self.creature_damage_this_turn.is_empty()
                {
                    damage_watchers.extend(prior_board(seat).filter_map(|b| {
                        b.card
                            .damage_rules
                            .gain_for_creature_death
                            .then(|| super::control::Visit::of(b))
                            .flatten()
                            .map(|v| (seat, v, rules.sources.count(seat, b)))
                    }));
                }
                if departing
                    .iter()
                    .any(|(s, b)| *s == seat && b.power_toughness().is_some())
                {
                    watchers[seat as usize].extend(prior_board(seat).filter_map(|b| {
                        b.card
                            .death_forces_sacrifice
                            .map(|rule| (rule, rules.sources.count(seat, b)))
                    }));
                    for body in prior_board(seat) {
                        for rule in body.active_ability_stickers().filter_map(|s| s.departure) {
                            if rule.your_creatures {
                                sticker_watchers[seat as usize].push((
                                    body.sticker_departure(seat, rule),
                                    rules.sources.count(seat, body),
                                ));
                            }
                        }
                    }
                    token_watchers[seat as usize].extend(prior_board(seat).filter_map(|b| {
                        use super::zone_triggers::DeathTokenSubject;
                        let rule = *b.card.dies_tokens.as_deref()?;
                        matches!(
                            rule.subject,
                            DeathTokenSubject::ThisAndOtherControlled(_)
                                | DeathTokenSubject::ControlledNontokenWithCounters
                        )
                        .then_some((
                            b.id,
                            b.card.edition,
                            rule,
                            rules.sources.count(seat, b),
                        ))
                    }));
                    copy_watchers[seat as usize].extend(prior_board(seat).filter_map(|b| {
                        b.card
                            .legendary_death_copy
                            .map(|changes| (b.id, changes, rules.sources.count(seat, b)))
                    }));
                    transform_watchers[seat as usize].extend(prior_board(seat).filter_map(|b| {
                        let effect = b.card.death_transform?;
                        Some((
                            b.id,
                            super::control::Visit::of(b)?,
                            b.card.edition,
                            effect,
                            rules.sources.count(seat, b),
                        ))
                    }));
                    if let Some((maker, effect, edition)) = self.opponents(seat).find_map(|maker| {
                        prior_board(maker).find_map(|b| {
                            b.card.exile_death_token.map(|e| (maker, e, b.card.edition))
                        })
                    }) {
                        let super::TokenCount::Fixed(base) = effect.count else {
                            unreachable!()
                        };
                        let doublers = self
                            .seats()
                            .iter()
                            .copied()
                            .map(|s| {
                                prior_board(s)
                                    .filter(|b| {
                                        b.card.token_multiplier.is_some_and(|m| m.applies(s, maker))
                                    })
                                    .count()
                            })
                            .sum::<usize>();
                        let amount = 1usize
                            .checked_shl(doublers as u32)
                            .and_then(|factor| factor.checked_mul(usize::from(base)))
                            .expect("token count overflow");
                        replacements[seat as usize] = Some((maker, effect, edition, amount));
                    }
                }
            }
        }
        if departing
            .iter()
            .any(|(_, b)| b.card.damage_rules != super::DamageRules::default())
        {
            self.refresh_damage_rules();
        }
        let watch_lands = self.players.iter().any(|p| {
            p.seen_land_graveyard_trigger
                && p.battlefield
                    .iter()
                    .any(|b| b.card.on_land_graveyard().is_some())
        });
        let mut lands = [const { Vec::new() }; Seat::MAX];
        let emblems = self.player_slots().map(|player| {
            use super::player_effect::{EmblemTrigger, PlayerEffect};
            let (mut artifacts, mut creatures) = (0, 0);
            for card in player.into_iter().flat_map(|p| &p.command_zone) {
                match card.player_effect {
                    Some(PlayerEffect::Emblem {
                        trigger: Some(EmblemTrigger::ArtifactToGraveyard),
                        ..
                    }) => artifacts += 1,
                    Some(PlayerEffect::Emblem {
                        trigger: Some(EmblemTrigger::CreatureDies),
                        ..
                    }) => creatures += 1,
                    _ => {}
                }
            }
            (artifacts, creatures)
        });
        let any_creature_emblems = emblems.iter().any(|&(_, count)| count != 0);
        let mut tokens = Vec::new();
        for (seat, body) in moved {
            let owner = body
                .card
                .commander
                .map_or(body.card.owner.unwrap_or(seat), |id| id.owner);
            let exile_options = exiles.replacements(
                owner,
                Some(seat),
                &body.card,
                self.player(owner).play_from_graveyard,
            );
            let force_exile = body.unearthed
                || to == Destination::Graveyard
                    && body
                        .has_rule_counter_replacement(super::rule_counters::Replacement::Graveyard);
            let mut arrival = if force_exile {
                if to == Destination::Graveyard
                    && exile_options.with_void
                    && self.prefer_void_counter_replacement[seat as usize]
                {
                    Arrival::VOID_EXILE
                } else {
                    Destination::Exile.into()
                }
            } else {
                self.replaced_destination(seat, body.physical_card(), &body.card, to, exile_options)
            };
            if let Some((maker, rule, edition, count)) = replacements[seat as usize]
                && !body.card.is_token
                && body.power_toughness().is_some()
                && (arrival.zone == Destination::Graveyard
                    || self.prefer_death_token_replacement[seat as usize])
            {
                arrival = Destination::Exile.into();
                tokens.push((maker, rule, edition, count));
            }
            let destination = arrival.zone;
            if !experience_watchers[seat as usize].is_empty()
                && destination != Destination::Graveyard
            {
                left_without_dying[seat as usize] |= body.power_toughness().is_some();
            }
            if watch_lands && destination == Destination::Graveyard && !body.card.is_token {
                let physical = body.physical_card();
                if physical.is_land()
                    || physical
                        .morph_face_for(seat, seat)
                        .is_some_and(Card::is_land)
                {
                    lands[owner as usize].push((seat, body.clone()));
                }
            }
            if self.departure_turn != self.turn {
                self.reset_departures();
            }
            let enchanted = body.enchanted.and_then(|reference| {
                let host = self.permanent_including_phased(reference)?;
                if body.power_toughness().is_some()
                    || !host.can_be_enchanted(seat, reference.controller, &body.card, false)
                {
                    return None;
                }
                super::control::Visit::of(host)
            });
            self.departed.push(Departure {
                controller: seat,
                destination,
                attachments: attachments
                    .remove(&super::depths::PermanentRef {
                        controller: seat,
                        id: body.id,
                    })
                    .unwrap_or_default()
                    .into_boxed_slice(),
                observed: std::sync::Arc::new(body.clone()),
                copied_view: None,
                enchanted,
            });
            if !self.delayed_poison.is_empty()
                && let Some(visit) = super::control::Visit::of(&body)
            {
                self.delayed_poison.retain(|&(marked, caster, amount)| {
                    if marked != visit {
                        return true;
                    }
                    if destination == Destination::Graveyard {
                        self.pending_triggers[caster as usize].extend(std::iter::repeat_n(
                            StackItem::Poison(seat, amount),
                            rules.single(caster, false, seat, &body),
                        ));
                    }
                    false
                });
            }
            let copies = rules.single(seat, true, seat, &body);
            let source_count = rules.sources.count(seat, &body);
            let self_copies = Modifiers::with_source_count(copies, source_count);
            if !departure_counter_watchers.is_empty() {
                let departing_visit = super::control::Visit::of(&body);
                for &(controller, source, count, source_count) in &departure_counter_watchers {
                    if Some(source) == departing_visit {
                        continue;
                    }
                    let copies = if destination == Destination::Graveyard {
                        rules.single(controller, true, seat, &body)
                    } else {
                        1
                    };
                    self.pending_triggers[controller as usize].extend(std::iter::repeat_n(
                        StackItem::PutStatCounters {
                            controller,
                            source,
                            counter: super::StatCounter::Plus,
                            count,
                            optional: false,
                        },
                        Modifiers::with_source_count(copies, source_count),
                    ));
                }
            }
            if destination == Destination::Graveyard {
                for &(amount, source_count) in &energy_watchers[seat as usize] {
                    self.pending_triggers[seat as usize].extend(std::iter::repeat_n(
                        StackItem::GainEnergy(seat, amount),
                        Modifiers::with_source_count(copies, source_count),
                    ));
                }
            }
            if destination == Destination::Graveyard && body.card.has_type("Artifact") {
                for (id, rule, count) in &artifact_recovery_watchers[seat as usize] {
                    if *id != body.id {
                        let pending = super::death_recovery::Pending {
                            controller: seat,
                            source: None,
                            cause_mana_value: Some(body.card.printed_mana_value()),
                            rule: rule.clone(),
                            target: None,
                        };
                        self.pending_triggers[seat as usize].extend(std::iter::repeat_n(
                            StackItem::TriggeredRecovery(pending),
                            Modifiers::with_source_count(copies, *count),
                        ));
                    }
                }
            }
            if destination == Destination::Graveyard
                && let Some(spec) = &body.card.death_modes
            {
                let trigger = super::modal::TriggeredModes::new(seat, &body, spec, false);
                self.pending_triggers[seat as usize].extend(std::iter::repeat_n(
                    StackItem::TriggeredModes(trigger),
                    self_copies,
                ));
            }
            for rule in body.active_ability_stickers().filter_map(|s| s.departure) {
                if rule.your_creatures || (rule.death_only && destination != Destination::Graveyard)
                {
                    continue;
                }
                let count = if destination == Destination::Graveyard {
                    self_copies
                } else {
                    source_count
                };
                self.pending_triggers[seat as usize].extend(std::iter::repeat_n(
                    body.sticker_departure(seat, rule),
                    count,
                ));
            }
            if body.card.return_beheld_to_hand
                && let Some(link) = body.card.beheld_card.as_deref()
            {
                let copies = if destination == Destination::Graveyard {
                    self_copies
                } else {
                    source_count
                };
                self.pending_triggers[seat as usize]
                    .extend(std::iter::repeat_n(StackItem::ReturnBeheld(*link), copies));
            }
            if let Some(amount) = body.card.leaves_life_change {
                let count = if destination == Destination::Graveyard {
                    self_copies
                } else {
                    source_count
                };
                self.pending_triggers[seat as usize].extend(std::iter::repeat_n(
                    StackItem::ControllerLifeTrigger(seat, amount),
                    count,
                ));
            }
            if let Some(draw) = body.card.leaves_opponent_draw {
                let count = if destination == Destination::Graveyard {
                    self_copies
                } else {
                    source_count
                };
                let pending = super::targeted_opponent::Pending::new(
                    seat,
                    &body,
                    super::targeted_opponent::Effect::Draw(draw),
                );
                self.pending_triggers[seat as usize].extend(std::iter::repeat_n(
                    StackItem::TargetedOpponent(pending),
                    count,
                ));
            }
            if body.card.lose_on_leaving {
                let count = if destination == Destination::Graveyard {
                    self_copies
                } else {
                    source_count
                };
                self.pending_triggers[seat as usize]
                    .extend(std::iter::repeat_n(StackItem::LoseGame(seat), count));
            }
            let creature_died =
                destination == Destination::Graveyard && body.power_toughness().is_some();
            if creature_died {
                for &(maker, edition, rule, source_count) in &opposing_token_watchers {
                    if !self.allied(maker, seat) {
                        let times = Modifiers::with_source_count(
                            rules.single(maker, true, seat, &body),
                            source_count,
                        );
                        self.pending_triggers[maker as usize].extend(std::iter::repeat_n(
                            rule.on_death(maker, edition, &body),
                            times,
                        ));
                    }
                }
                for (item, count) in &sticker_watchers[seat as usize] {
                    self.pending_triggers[seat as usize].extend(std::iter::repeat_n(
                        item.clone(),
                        Modifiers::with_source_count(copies, *count),
                    ));
                }
                if !damage_watchers.is_empty()
                    && let Some(victim) = super::control::Visit::of(&body)
                    && let Some((_, toughness)) = body.power_toughness()
                {
                    for &(controller, source, count) in &damage_watchers {
                        if self.creature_damage_this_turn.contains(&(source, victim)) {
                            self.pending_triggers[controller as usize].extend(std::iter::repeat_n(
                                StackItem::ChangeLife(controller, i32::from(toughness)),
                                Modifiers::with_source_count(
                                    rules.single(controller, true, seat, &body),
                                    count,
                                ),
                            ));
                        }
                    }
                }
                if rules.single(owner, false, seat, &body) > 0 {
                    self.graveyard_death_triggers(owner, body.card.is_token);
                }
                if body.card.legendary && copies != 0 {
                    for &(_, changes, count) in copy_watchers[seat as usize]
                        .iter()
                        .filter(|(id, ..)| *id != body.id)
                    {
                        let mut copy = body.copiable_characteristics();
                        changes.apply(&mut copy);
                        self.pending_triggers[seat as usize].extend(std::iter::repeat_n(
                            StackItem::CopyCreatureSnapshot(seat, std::sync::Arc::new(copy)),
                            Modifiers::with_source_count(copies, count),
                        ));
                    }
                }
                for &(id, edition, rule, count) in &token_watchers[seat as usize] {
                    if id != body.id && rule.subject.matches_other_controlled(&body) {
                        self.pending_triggers[seat as usize].extend(std::iter::repeat_n(
                            rule.on_death(seat, edition, &body),
                            Modifiers::with_source_count(copies, count),
                        ));
                    }
                }
                if !body.card.is_token {
                    for &(id, source, edition, effect, count) in &transform_watchers[seat as usize]
                    {
                        if id != body.id {
                            self.pending_triggers[seat as usize].extend(std::iter::repeat_n(
                                StackItem::ReturnTransformed(seat, source, edition, effect),
                                Modifiers::with_source_count(copies, count),
                            ));
                        }
                    }
                }
            }
            if destination == Destination::Graveyard
                && emblems[owner as usize].0 > 0
                && body.card.has_type("Artifact")
            {
                // Tokens trigger the emblem and cease to exist before the delayed return.
                let visit = (!body.card.is_token).then(|| super::cauldron::GraveyardCard {
                    owner,
                    id: self.player(owner).next_graveyard,
                });
                self.pending_triggers[owner as usize].extend(std::iter::repeat_n(
                    StackItem::ScheduleGraveyardReturn(
                        owner,
                        super::graveyard_triggers::DelayedReturn::untapped(visit),
                    ),
                    emblems[owner as usize].0 * rules.single(owner, false, seat, &body),
                ));
            }
            if any_creature_emblems && creature_died {
                let visit = (!body.card.is_token).then(|| super::cauldron::GraveyardCard {
                    owner,
                    id: self.player(owner).next_graveyard,
                });
                for (controller, (_, count)) in Seat::ALL.into_iter().zip(emblems) {
                    if count != 0 {
                        self.pending_triggers[controller as usize].extend(std::iter::repeat_n(
                            StackItem::ScheduleGraveyardReturn(
                                controller,
                                super::graveyard_triggers::DelayedReturn::untapped(visit),
                            ),
                            count * rules.single(controller, false, seat, &body),
                        ));
                    }
                }
            }
            let grave_trigger_copies = rules.single(owner, false, seat, &body);
            self.finish_departure(
                seat,
                body,
                arrival,
                &watchers[seat as usize],
                (copies, self_copies),
                grave_trigger_copies,
            );
        }
        self.refresh_creature_ability_loss();
        for (&seat, watchers) in self.seats().iter().zip(experience_watchers) {
            if left_without_dying[seat as usize] {
                self.pending_triggers[seat as usize].extend(watchers.into_iter().flat_map(
                    |(n, count)| std::iter::repeat_n(StackItem::GainExperience(seat, n), count),
                ));
            }
        }
        if watch_lands {
            let modifiers = self.zone_trigger_modifiers(super::zone_triggers::Event::Death, &[]);
            for (&owner, causes) in self.seats().iter().zip(&lands) {
                let copies =
                    modifiers.mixed_instances(owner, true, causes.iter().map(|(s, b)| (*s, b)));
                self.queue_land_grave_triggers(owner, copies);
            }
        }
        for (maker, rule, edition, count) in tokens {
            self.create_token_batch(maker, edition, rule, count)
                .expect("validated replacement tokens");
        }
    }

    fn finish_departure(
        &mut self,
        controller: Seat,
        mut body: InPlay<'a>,
        arrival: Arrival,
        watchers: &[(super::DeathSacrifice, usize)],
        (cause_copies, death_copies): (usize, usize),
        grave_trigger_copies: usize,
    ) {
        let to = arrival.zone;
        for item in self
            .stack
            .iter_mut()
            .chain(self.pending_triggers.iter_mut().flatten())
        {
            item.remember_damage_source(controller, &body);
            if let StackItem::EntryPump(t) = item
                && t.source.controller == controller
                && t.source.id == body.id
            {
                // Forge checks the departed host without battlefield color changes.
                t.colors = body.copyable_card().colors;
            }
            if let super::StackItem::CopySelfToken(pending) = item
                && pending.source.controller == controller
                && pending.source.id == body.id
            {
                *pending.copy = body.copyable_card().copy_characteristics();
            }
            if let super::StackItem::Station(payment) = item
                && payment.tapped.controller == controller
                && payment.tapped.id == body.id
            {
                payment.last_power = body.power_toughness().map_or(0, |v| v.0);
            }
        }
        if let Some(link) = body.prepared {
            self.remove_prepared_spell(link);
        }
        let linked_to = body.card.exiled_by;
        let exiling_visit = body.card.exiled_by_visit;
        body.undo_granted_abilities();
        body.card.exiled_by = linked_to;
        let owner = body
            .card
            .commander
            .map_or(body.card.owner.unwrap_or(controller), |id| id.owner);
        let id = body.id;
        let departing = super::depths::PermanentRef { controller, id };
        if let Some((caster, creature)) = body.reanimated_by_aura {
            self.pending_triggers[caster as usize].push(StackItem::SacrificeReanimated(creature));
        }
        for p in &mut self.players {
            p.command_zone.retain(|c| match c.player_effect {
                Some(
                    super::player_effect::PlayerEffect::CombatRestriction { target, .. }
                    | super::player_effect::PlayerEffect::PreventAllDamageTo(target)
                    | super::player_effect::PlayerEffect::AmassSubtype { target, .. },
                ) => target != departing,
                Some(super::player_effect::PlayerEffect::SplitDamage(s)) => {
                    (s.limit == super::split_damage::Limit::NextEvent || s.from != departing)
                        && s.to != departing.target()
                }
                _ => true,
            });
        }
        for item in self.stack.iter_mut() {
            match item {
                StackItem::Retaliation(effect) if effect.source == departing => {
                    effect.colors = body.card.colors
                }
                StackItem::CounterLandAction(action) => {
                    action.remember_departing_source(controller, &body)
                }
                StackItem::VaultAction(event)
                    if event.source.controller == controller && event.source.id == id =>
                {
                    event.colors = body.card.colors
                }
                StackItem::Burden(event)
                    if event.source.controller == controller && event.source.id == id =>
                {
                    event.last_count = body.burden_counters;
                }
                StackItem::ArtifactRecursion(event)
                    if event.action.source.controller == controller
                        && event.action.source.id == id =>
                {
                    event.colors = body.card.colors;
                }
                StackItem::CauldronExile(e) | StackItem::CauldronCounter(e, _)
                    if e.source.controller == controller && e.source.id == id =>
                {
                    e.colors = body.card.colors;
                }
                StackItem::FadeExile(event)
                    if event.source.controller == controller && event.source.id == id =>
                {
                    event.colors = body.card.colors
                }
                _ => {}
            }
        }
        if body.card.returns_linked_exile {
            self.pending_triggers[controller as usize].push(StackItem::ReturnLinkedExile(
                departing,
                super::control::Visit::of(&body),
            ));
        }
        let releases_exile = body
            .card
            .entry_triggers()
            .any(|t| t.action == super::EntryAction::ExileOpposingNonland);
        if body
            .card
            .hand_entry
            .is_some_and(|a| a.filter == super::EntryFilter::Charge)
        {
            for item in self.stack.iter_mut() {
                if let StackItem::HandEntry(entry) = item
                    && (entry.seat, entry.id) == (controller, id)
                {
                    entry.last_charge = body.charge_counters;
                }
            }
        }
        self.player_mut(controller)
            .mana_reservations
            .retain(|(source, _)| *source != id);
        if body.card.land_type_effect.is_some() || !self.land_effects.is_empty() {
            self.refresh_land_types();
        }
        if body.card.is_land() {
            self.refresh_reflected_mana();
        }
        if body.card.grants_haste {
            self.player_mut(controller).refresh_granted_haste();
        }
        if to == Destination::Graveyard && body.power_toughness().is_some() {
            let duel = self.table.is_none();
            for &(rule, count) in watchers {
                let item = if duel {
                    StackItem::SacrificeCreature(controller.opponent())
                } else {
                    StackItem::DeathSacrifice(controller, rule)
                };
                self.pending_triggers[controller as usize].extend(std::iter::repeat_n(
                    item,
                    super::zone_triggers::Modifiers::with_source_count(cause_copies, count),
                ));
            }
        }
        if to == Destination::Graveyard
            && let Some(tokens) = body.card.dies_tokens.as_deref()
            && tokens.subject.matches_source(&body)
        {
            self.pending_triggers[controller as usize].extend(std::iter::repeat_n(
                tokens.on_death(controller, body.card.edition, &body),
                death_copies,
            ));
        }
        if to == Destination::Graveyard
            && !body.card.intrinsic_abilities_removed
            && let Some(amount) = body.card.dies_open_attractions
        {
            self.pending_triggers[controller as usize].extend(std::iter::repeat_n(
                StackItem::OpenAttractions(controller, amount),
                death_copies,
            ));
        }
        if to == Destination::Graveyard
            && !body.card.intrinsic_abilities_removed
            && let Some(budget) = body.card.death_creature_budget
        {
            self.pending_triggers[controller as usize].extend(std::iter::repeat_n(
                StackItem::FindCreaturesWithinBudget(controller, budget),
                death_copies,
            ));
        }
        if to == Destination::Graveyard
            && let Some(rule) = body.card.return_to_hand_on_death
            && (!rule.only_owned || controller == owner)
            && (!rule.creature || body.card.has_type("Creature"))
        {
            let card = (!body.card.is_token).then_some(super::cauldron::GraveyardCard {
                owner,
                id: self.player(owner).next_graveyard,
            });
            let effect = StackItem::ReturnDyingCard(card, rule.optional);
            let item = match super::control::Visit::of(&body) {
                Some(visit) if !rule.optional => StackItem::MandatoryTrigger(
                    super::stack::TriggerKey::ReturnOnDeath(visit),
                    Box::new(effect),
                ),
                _ => effect,
            };
            self.pending_triggers[controller as usize]
                .extend(std::iter::repeat_n(item, death_copies));
        }
        if to == Destination::Graveyard
            && let Some(time) = body.card.suspend_on_death
        {
            let card = (!body.card.is_token).then_some(super::cauldron::GraveyardCard {
                owner,
                id: self.player(owner).next_graveyard,
            });
            self.pending_triggers[controller as usize].extend(std::iter::repeat_n(
                StackItem::SuspendOnDeath(card, time),
                death_copies,
            ));
        }
        if to == Destination::Graveyard && body.card.dies_exile_permanent {
            self.pending_triggers[controller as usize].extend(std::iter::repeat_n(
                StackItem::TargetedPermanents(super::targeted_permanents::Pending::permanent(
                    controller, &body,
                )),
                death_copies,
            ));
        }
        if to == Destination::Graveyard && body.card.draw_on_death > 0 {
            self.pending_triggers[controller as usize].extend(std::iter::repeat_n(
                StackItem::Draw(controller, body.card.draw_on_death).with_permanent_source(&body),
                death_copies,
            ));
        }
        if to == Destination::Graveyard
            && let Some((cost, cards)) = body.card.paid_draw_on_death
        {
            self.pending_triggers[controller as usize].extend(std::iter::repeat_n(
                StackItem::PayForDeathDraw(controller, cost, cards).with_permanent_source(&body),
                death_copies,
            ));
        }
        if to == Destination::Graveyard && !body.card.modular.is_empty() {
            let trigger = super::modular::Trigger::from_dying(controller, &body);
            self.pending_triggers[controller as usize].extend(std::iter::repeat_n(
                StackItem::Modular(trigger),
                death_copies.saturating_mul(body.card.modular.len()),
            ));
        }
        if to == Destination::Graveyard && body.draws_on_blitz_death() {
            self.pending_triggers[controller as usize].extend(std::iter::repeat_n(
                StackItem::Draw(controller, 1),
                death_copies,
            ));
        }
        let persist = body.card.keywords.persist && body.minus_one_counters == 0;
        if to == Destination::Graveyard
            && let Some(rule) = &body.card.death_recovery
        {
            let source = (!body.card.is_token).then_some(super::cauldron::GraveyardCard {
                owner,
                id: self.player(owner).next_graveyard,
            });
            let pending = super::death_recovery::Pending {
                controller,
                source,
                cause_mana_value: Some(body.card.printed_mana_value()),
                rule: rule.clone(),
                target: None,
            };
            self.pending_triggers[controller as usize].extend(std::iter::repeat_n(
                StackItem::TriggeredRecovery(pending),
                death_copies,
            ));
        }
        let undying = body.has_undying() && body.plus_one_counters == 0;
        let stun = body
            .card
            .return_with_stun_on_death
            .filter(|_| to == Destination::Graveyard && !body.has_counters());
        let can_return = to == Destination::Graveyard
            && death_copies > 0
            && (!body.card.is_token || body.merged_cards().iter().any(|c| !c.is_token))
            && (persist || undying || stun.is_some());
        let first_returning = self.player(owner).next_graveyard;
        if to == Destination::Graveyard
            && let Some(amount) = body.card.life_on_death
        {
            let gain = match amount {
                LifeAmount::Literal(gain) => Some(gain),
                LifeAmount::Power => body.power_toughness().map(|(power, _)| power),
                LifeAmount::Toughness => body.power_toughness().map(|(_, toughness)| toughness),
            };
            if let Some(gain) = gain {
                self.pending_triggers[controller as usize].extend(std::iter::repeat_n(
                    StackItem::ChangeLife(controller, i32::from(gain)),
                    death_copies,
                ));
            }
        }
        let components = body.take_merged_components();
        if components.is_empty() {
            let mut card = body.into_physical_card();
            card.exiled_by_visit = exiling_visit;
            self.move_card_to(
                controller,
                card,
                arrival,
                Some((grave_trigger_copies, departing)),
            );
        } else {
            for mut component in components {
                component.exiled_by_visit = exiling_visit;
                self.move_card_to(
                    controller,
                    component,
                    arrival,
                    Some((grave_trigger_copies, departing)),
                );
            }
        }
        self.release_phased_by(super::depths::PermanentRef { controller, id });
        if releases_exile {
            for seat in self.seat_order_from(controller) {
                while let Some(index) = self.player(seat).exile.iter().position(|c| {
                    c.exiled_by == Some((controller, id)) && self.can_enter_attached(seat, c)
                }) {
                    let card = self.player_mut(seat).exile.remove(index);
                    self.enter_permanents(
                        seat,
                        card,
                        false,
                        1,
                        super::counters::EntryOrigin::Exile,
                    );
                }
            }
        }
        if can_return {
            // A later copy with the same name is a different object, even in the same graveyard.
            for card in self
                .player_mut(owner)
                .graveyard
                .iter_mut()
                .rev()
                .take_while(|c| c.graveyard_id.is_some_and(|visit| visit >= first_returning))
            {
                card.graveyard_source = Some((controller, id));
            }
        }
        for counter in [
            (can_return && persist).then_some(ReturnCounter::MinusOne),
            (can_return && undying).then_some(ReturnCounter::PlusOne),
            stun.map(ReturnCounter::Stun),
        ]
        .into_iter()
        .flatten()
        {
            self.pending_triggers[controller as usize].extend(std::iter::repeat_n(
                StackItem::ReturnOnDeath {
                    owner,
                    source: (controller, id),
                    counter,
                },
                death_copies,
            ));
        }
    }
    pub(super) fn stack_pending_triggers(&mut self) {
        self.collect_activation_copy_triggers();
        while self.announce_pending_triggers() {
            self.settle_battlefield();
        }
    }

    pub(super) fn process_life_triggers(
        &mut self,
        controller: Seat,
        mut announce: impl FnMut(&mut Self, StackItem<'a>),
    ) {
        let seat = controller as usize;
        if self.players[seat].pending_life_triggers.is_empty() {
            return;
        }
        let mut pending = std::mem::take(&mut self.players[seat].pending_life_triggers);
        for trigger in pending.drain(..) {
            if let Some(item) = self.life_trigger_stack_item(controller, trigger) {
                announce(self, item);
            }
        }
        self.players[seat].pending_life_triggers = pending;
    }

    fn announce_pending_triggers(&mut self) -> bool {
        if self.deferring_payment_triggers || self.phase == super::Phase::Restarted {
            return false;
        }
        let mut recheck_state = false;
        if !self.events.fortified_taps.is_empty() {
            self.queue_fortified_taps();
        }
        let target_batch = self.stack.has_target_sources();
        if target_batch {
            self.stack.begin_target_batch();
        }
        if self.players.iter().any(|p| p.life_lost_since_priority) {
            self.clear_trigger_repeats();
            for p in &mut self.players {
                p.life_lost_since_priority = false;
            }
        }
        for controller in self.turn_order() {
            let seat = controller as usize;
            self.process_life_triggers(controller, |game, trigger| {
                game.pending_triggers[seat].push(trigger);
            });
            if self.pending_triggers[seat].is_empty() {
                continue;
            }
            let order = self.players[controller as usize].graveyard_trigger_order;
            super::graveyard_triggers::order_simultaneous(
                &mut self.pending_triggers[controller as usize],
                order,
            );
            let mut pending = std::mem::take(&mut self.pending_triggers[seat]);
            for mut item in pending.drain(..) {
                if let StackItem::UndercityRoom(room) = &mut item
                    && !room.announce(self)
                {
                    continue;
                }
                if let StackItem::Chapter(chapter) = &mut item
                    && !chapter.announce(self)
                {
                    // A final chapter with no legal target never keeps its Saga in play.
                    recheck_state = true;
                    continue;
                }
                if let StackItem::Modular(pending) = &mut item
                    && !pending.announce(self)
                {
                    continue;
                }
                if let StackItem::TriggeredRecovery(p) = &mut item
                    && !p.announce(self)
                {
                    continue;
                }
                if let StackItem::EntryGraveyard(p) = &mut item
                    && !p.announce(self)
                {
                    continue;
                }
                if let StackItem::ExilePlayerGraveyard(p) = &mut item
                    && !p.announce(self)
                {
                    continue;
                }
                if let StackItem::TargetedOpponent(pending) = &mut item
                    && !pending.announce(self)
                {
                    continue;
                }
                if let StackItem::TargetedPermanents(p) = &mut item
                    && !p.announce_target(self)
                {
                    continue;
                }
                if let StackItem::DonateCreature(p) = &mut item
                    && !p.announce(self)
                {
                    continue;
                }
                if let StackItem::TriggeredModes(p) = &mut item
                    && !p.announce(self)
                {
                    continue;
                }
                if let StackItem::AttachmentTransfer(p) = &mut item
                    && !p.announce(self)
                {
                    continue;
                }
                if let StackItem::Blink(p) = &mut item
                    && !p.announce(self)
                {
                    continue;
                }
                if let StackItem::TriggeredDiscard { target, .. } = &mut item {
                    *target = self.announce_discard_target(controller);
                    if target.is_none() {
                        continue;
                    }
                }
                if let StackItem::EntryDamage(p) = &mut item {
                    let Some(target) = p.choose(self) else {
                        continue;
                    };
                    p.target = target;
                }
                self.stack.trigger(controller, item);
            }
            self.pending_triggers[seat] = pending;
        }
        if target_batch {
            self.stack.finish_target_batch(self.active);
        }
        if self.stack.mandatory_draw {
            self.outcome = super::Outcome::Draw;
        }
        recheck_state && !self.stack.mandatory_draw
    }
    fn graveyard_exiles(&self, departing: &[(Seat, InPlay)], to: Destination) -> GraveyardExiles {
        let mut rules = GraveyardExiles::default();
        if to != Destination::Graveyard || !self.players.iter().any(|p| p.seen_graveyard_exile_rule)
        {
            return rules;
        }
        for &seat in self.seats() {
            for rule in self
                .player(seat)
                .battlefield
                .iter()
                .chain(departing.iter().filter(|(s, _)| *s == seat).map(|(_, b)| b))
                .filter_map(|b| b.card.graveyard_exile_rule)
            {
                match rule {
                    GraveyardExileRule::All => rules.all = true,
                    GraveyardExileRule::OpposingNontoken
                    | GraveyardExileRule::OpposingNontokenWithVoid => {
                        let eligible = if rule == GraveyardExileRule::OpposingNontokenWithVoid {
                            &mut rules.with_void
                        } else {
                            &mut rules.nontoken
                        };
                        for opponent in self.opponents(seat) {
                            eligible[opponent as usize] = true;
                        }
                    }
                    GraveyardExileRule::OpposingCreatureDeaths => {
                        for opponent in self.opponents(seat) {
                            rules.creature_deaths[opponent as usize] = true;
                        }
                    }
                    GraveyardExileRule::InstantOrSorcery => rules.instant_or_sorcery = true,
                }
            }
        }
        rules
    }

    fn replaced_destination(
        &self,
        affected: Seat,
        physical: &Card,
        card: &Card,
        to: Destination,
        exiles: ExileReplacements,
    ) -> Arrival {
        if !matches!(to, Destination::Junkyard | Destination::Exile)
            && physical.is_attraction_card()
        {
            return Destination::Junkyard.into();
        }
        if to != Destination::Graveyard {
            return to.into();
        }
        let unmarked = if card.shuffle_instead_of_graveyard {
            Destination::ShuffleIntoLibrary
        } else if exiles.plain {
            Destination::Exile
        } else {
            Destination::Graveyard
        };
        if exiles.with_void
            && (unmarked == Destination::Graveyard
                || self.prefer_void_counter_replacement[affected as usize])
        {
            return Arrival::VOID_EXILE;
        }
        unmarked.into()
    }
    pub(super) fn move_card(&mut self, controller: Seat, card: Card<'a>, to: Destination) {
        let owner = card
            .commander
            .map_or(card.owner.unwrap_or(controller), |c| c.owner);
        let options = self.graveyard_exiles(&[], to).replacements(
            owner,
            None,
            &card,
            self.player(owner).play_from_graveyard,
        );
        let arrival = self.replaced_destination(controller, &card, &card, to, options);
        let land_draw = arrival.zone == Destination::Graveyard
            && self.player(owner).seen_land_graveyard_trigger
            && !card.is_token
            && card.is_land();
        self.move_card_to(controller, card, arrival, None);
        if land_draw {
            if let Some(moves) = &mut self.graveyard_moves {
                moves.lands[owner as usize] = true;
            } else {
                self.queue_land_grave_triggers(owner, 1);
            }
        }
    }

    /// Choose zero or one player when announcing an entry trigger that bottoms a graveyard.
    pub fn choose_graveyard_bottom_target(
        &mut self,
        target: Option<Seat>,
    ) -> Result<(), &'static str> {
        if !matches!(
            self.stack.announced(),
            Some(StackItem::BottomTargetGraveyard(_))
        ) {
            return Err("expected a graveyard-to-library trigger");
        }
        if target.is_some_and(|s| self.player(s).protected_until_next_turn) {
            return Err("player cannot be targeted");
        }
        self.stack
            .revise_targets(|item| *item = StackItem::BottomTargetGraveyard(target));
        Ok(())
    }

    pub(super) fn resolve_graveyard_shuffle(
        &mut self,
        owner: Seat,
        rule: GraveyardShuffle,
        visit: Option<u64>,
    ) {
        match rule {
            GraveyardShuffle::SelfCard => {
                if let Some(i) = visit.and_then(|id| {
                    self.player(owner)
                        .graveyard
                        .iter()
                        .position(|c| c.graveyard_id == Some(id))
                }) {
                    let card = self.player_mut(owner).graveyard.remove(i);
                    self.move_card(owner, card, Destination::Library(0));
                }
            }
            GraveyardShuffle::AllCards => {
                for card in std::mem::take(&mut self.player_mut(owner).graveyard) {
                    self.move_card(owner, card, Destination::Library(0));
                }
            }
        }
        self.shuffle_library(owner);
    }
    pub(super) fn shuffle_graveyard_creatures(&mut self, seat: Seat) {
        let cards = std::mem::take(&mut self.player_mut(seat).graveyard);
        for card in cards {
            if card.has_type("Creature") {
                self.move_card(seat, card, Destination::Library(0));
            } else {
                self.player_mut(seat).graveyard.push(card);
            }
        }
        self.shuffle_library(seat);
    }
    fn move_card_to(
        &mut self,
        controller: Seat,
        mut card: Card<'a>,
        arrival: Arrival,
        from_battlefield: Option<(usize, super::depths::PermanentRef)>,
    ) {
        let to = arrival.zone;
        if to != Destination::Graveyard && card.graveyard_id.is_some() {
            let owner = card
                .commander
                .map_or(card.owner.unwrap_or(controller), |id| id.owner);
            self.graveyard_departure(owner, &card);
        }
        card.beheld_card = None;
        card.stack_enchantment_types = None;
        if let Some(printed) = card.take_printed_face() {
            self.log_reveal(super::GameLogEntry::Revealed {
                player: controller,
                name: printed.name.to_owned(),
            });
            card = printed;
        }
        card.restore_spell_card();
        card.change_face(false);
        card.delve_cards = None;
        card.chosen_mana_colors = 0;
        if card.room.is_some() {
            card.set_room_view(super::rooms::View::Printed);
        }
        let known_top = card.game_id.is_some_and(|id| {
            self.player(controller).revealed_top == Some((id, card.zone_changes))
        });
        if known_top {
            self.player_mut(controller).revealed_top = None;
        }
        card.zone_changes += 1;
        card.x_paid = 0;
        card.escaped = false;
        card.phyrexian_life_paid = 0;
        card.cast_mana = Default::default();
        card.times_kicked = 0;
        card.second_kicker_paid = false;
        card.graveyard_source = None;
        card.graveyard_id = None;
        card.exile_id = None;
        card.silver_counters = 0;
        card.void_counters = u16::from(arrival.void_counter);
        card.exile_cast_by = None;
        card.draw_exile_link = None;
        card.face_down = false;
        card.forecast_turn = None;
        card.forecast_revealed = false;
        card.deferred_on_turn = None;
        card.time_counters = 0;
        card.cast_with_suspend_haste = false;
        card.gained_suspend = false;
        card.library_graveyard_action = None;
        card.revealed_in_hand = known_top && to == Destination::Hand;
        card.seen_in_hand_by = if card.revealed_in_hand {
            self.opponents(controller)
                .next()
                .map(|viewer| (viewer, self.turn))
        } else {
            None
        };
        if to != Destination::Exile {
            card.exiled_by = None;
            card.exiled_by_visit = None;
        }
        if let Some(colors) = card.colors_before_reanimation.take() {
            card.colors = colors;
        }
        let owner = card
            .commander
            .map_or(card.owner.unwrap_or(controller), |id| id.owner);
        if to == Destination::ShuffleIntoLibrary {
            self.log_reveal(super::GameLogEntry::Revealed {
                player: owner,
                name: card.name.into(),
            });
        }
        if to == Destination::Graveyard
            && let Some(rule) = card.graveyard_shuffle_trigger
        {
            let visit = (!card.is_token).then_some(self.player(owner).next_graveyard);
            self.pending_triggers[owner as usize].extend(std::iter::repeat_n(
                StackItem::GraveyardShuffle(owner, rule, visit),
                from_battlefield.map_or(1, |(copies, _)| copies),
            ));
        }
        if card.is_token {
            if to == Destination::ShuffleIntoLibrary {
                self.shuffle_library(owner);
            }
            return;
        }
        let p = &mut self.players[owner as usize];
        if let Some(id) = card.commander {
            match to {
                Destination::Exile | Destination::Graveyard => p.pending_commander_returns.push(id),
                _ if p.commanders[id.index].return_to_command => {
                    p.command_zone.push(card);
                    return;
                }
                _ => {}
            }
        }
        if matches!(
            to,
            Destination::Hand | Destination::Library(_) | Destination::ShuffleIntoLibrary
        ) {
            card.clear_stickers();
        }
        match to {
            Destination::Graveyard => {
                let permanent = card.is_permanent_card();
                if permanent {
                    p.descended_this_turn = p.descended_this_turn.saturating_add(1);
                }
                p.graveyard_has_watched_deaths |= card.watches_deaths_from_graveyard();
                p.graveyard_has_entry_returns |= card.watches_entries_from_graveyard();
                p.graveyard_has_combat_returns |= card.combat_graveyard_return.is_some();
                p.graveyard_has_cast_triggers |= card.returns_on_cast_from_outside_hand;
                p.graveyard_has_land_triggers |= card.returns_on_land_entry;
                p.graveyard_has_life_return |= card.graveyard_life_return.is_some();
                let id = p.next_graveyard;
                card.graveyard_id = Some(id);
                p.has_anthem_source |= card.record_graveyard_anthem(
                    id,
                    &mut p.graveyard_anthem_visits,
                    &mut self.last_effect_timestamp,
                );
                p.next_graveyard += 1;
                p.graveyard.push(card);
                if from_battlefield.is_some() {
                    self.battlefield_graveyard_visits[owner as usize].push(id);
                }
                if permanent {
                    self.record_owned_permanent_graveyard_move(
                        owner,
                        from_battlefield.map(|(_, source)| source),
                    );
                }
            }
            Destination::Junkyard => p.junkyard.push(card),
            Destination::Exile => {
                card.exile_id = Some(p.next_exile);
                p.next_exile += 1;
                p.exile.push(card);
            }
            Destination::Hand => p.hand.push(card),
            Destination::ShuffleIntoLibrary => {
                p.library.push(card);
                self.shuffle_library(owner);
            }
            Destination::Library(position) => {
                let index = if position < 0 {
                    0
                } else {
                    p.library.len().saturating_sub(position as usize)
                };
                p.revealed_bottom.truncate(index);
                p.library.insert(index, card);
            }
        }
    }
    pub(super) fn send_to_graveyard(&mut self, controller: Seat, card: Card<'a>) {
        self.move_card(controller, card, Destination::Graveyard);
    }
    /// Move a permanent card directly from its owner's hand, applying entry
    /// replacements before its triggered abilities are put on the stack.
    pub fn put_from_hand_onto_battlefield(
        &mut self,
        seat: Seat,
        index: usize,
    ) -> Result<(), &'static str> {
        if self.outcome != super::Outcome::InProgress {
            return Err("game over");
        }
        if !self.player(seat).hand.get(index).is_some_and(|c| {
            c.permanent != super::Permanent::Plain
                && !c.is_token
                && self.can_enter_attached(seat, c)
        }) {
            return Err("expected permanent card in hand");
        }
        let card = self.player_mut(seat).hand.remove(index);
        self.enter_permanents(seat, card, false, 1, super::counters::EntryOrigin::Hand);
        self.check_losses();
        Ok(())
    }
    /// Resolve a standalone destruction action, including regeneration and state-based actions.
    pub fn destroy_permanent(
        &mut self,
        permanent: super::depths::PermanentRef,
        allow_regeneration: bool,
    ) -> Result<(), &'static str> {
        self.permanent_by_ref(permanent)
            .ok_or("permanent has left the battlefield")?;
        self.destroy_target(
            Target::Creature {
                controller: permanent.controller,
                id: permanent.id,
            },
            allow_regeneration,
        );
        self.check_losses();
        Ok(())
    }

    pub fn move_from_battlefield(
        &mut self,
        controller: Seat,
        id: u64,
        to: Destination,
    ) -> Result<(), &'static str> {
        let p = self.player_mut(controller);
        let i = p
            .battlefield
            .iter()
            .position(|b| b.id == id)
            .ok_or("permanent has left the battlefield")?;
        let body = p.battlefield.remove(i);
        self.leave_battlefield(controller, body, to);
        self.check_losses();
        Ok(())
    }
    /// The targeted player chooses one creature at resolution, including a creature with shroud.
    pub fn resolve_exiling_creature_and_graveyard(
        &mut self,
        choice: Option<super::depths::PermanentRef>,
    ) -> Result<(), &'static str> {
        let Some(super::StackItem::Spell(spell)) = self.stack.last() else {
            return Err("expected a group exile spell");
        };
        let super::Target::Player(seat) = spell.target else {
            return Err("expected a targeted player");
        };
        if !spell
            .card
            .spell
            .contains(&super::Effect::ExileChosenCreatureAndGraveyard)
        {
            return Err("expected a group exile spell");
        }
        let mut creatures = self
            .player(seat)
            .battlefield
            .iter()
            .filter(|b| b.power_toughness().is_some());
        if !match choice {
            Some(body) => body.controller == seat && creatures.any(|b| b.id == body.id),
            None => creatures.next().is_none(),
        } {
            return Err("choose a creature controlled by the targeted player");
        }
        self.resolve_top_choices(
            super::ResolutionChoice::CreatureToExile(choice.map(|b| b.id)),
            None,
        )
    }

    pub(super) fn exile_chosen_creature_and_graveyard(
        &mut self,
        seat: Seat,
        selection: super::ResolutionChoice,
    ) {
        let chosen = match selection {
            super::ResolutionChoice::CreatureToExile(id) => id,
            _ => self
                .player(seat)
                .battlefield
                .iter()
                .filter_map(|b| {
                    crate::state_evaluator::creature(b)
                        .map(|score| (score, std::cmp::Reverse(b.id)))
                })
                .max()
                .map(|(_, std::cmp::Reverse(id))| id),
        };
        let graveyard = std::mem::take(&mut self.player_mut(seat).graveyard);
        if let Some(id) = chosen {
            self.remove_target(
                super::Target::Creature {
                    controller: seat,
                    id,
                },
                Destination::Exile,
            );
        }
        for card in graveyard {
            self.move_card(seat, card, Destination::Exile);
        }
    }

    pub fn exile_from_graveyard(&mut self, player: Seat, i: usize) -> Result<(), &'static str> {
        self.move_from_graveyard(player, i, Destination::Exile)
    }
    pub(super) fn exile_target_in_graveyard(&mut self, target: Target) {
        if let Target::Graveyard { owner, first, .. } = target
            && let Some(i) = self
                .player(owner)
                .graveyard
                .iter()
                .position(|c| c.graveyard_id == Some(first))
        {
            let card = self.player_mut(owner).graveyard.remove(i);
            self.move_card(owner, card, Destination::Exile);
        }
    }
    pub fn move_from_graveyard(
        &mut self,
        player: Seat,
        i: usize,
        to: Destination,
    ) -> Result<(), &'static str> {
        let graveyard = &mut self.player_mut(player).graveyard;
        if i >= graveyard.len() {
            return Err("missing graveyard card");
        }
        let card = graveyard.remove(i);
        self.move_card(player, card, to);
        self.check_losses();
        Ok(())
    }
    pub(super) fn destroy_damage_dealers(&mut self, seat: Seat) {
        self.move_creatures_to_graveyard(|b, events| {
            b.dealt_damage_to[seat as usize] && b.would_be_destroyed(true, events)
        });
    }
    pub(super) fn destroy_all_creatures(&mut self, allow_regeneration: bool) {
        self.move_creatures_to_graveyard(|b, events| {
            b.would_be_destroyed(allow_regeneration, events)
        });
    }
    fn move_creatures_to_graveyard(
        &mut self,
        mut dies: impl FnMut(&mut InPlay, &mut super::events::EventLog) -> bool,
    ) {
        self.move_permanents_to_graveyard(|b, events| {
            b.power_toughness().is_some() && dies(b, events)
        });
    }
    pub(super) fn move_permanents_to_graveyard(
        &mut self,
        dies: impl FnMut(&mut InPlay, &mut super::events::EventLog) -> bool,
    ) {
        self.move_matching_permanents(Destination::Graveyard, dies);
    }
    pub(super) fn move_matching_permanents(
        &mut self,
        to: Destination,
        mut selected: impl FnMut(&mut InPlay, &mut super::events::EventLog) -> bool,
    ) {
        self.move_battlefield_group(to, |_, body, events| selected(body, events));
    }
    fn move_battlefield_group(
        &mut self,
        to: Destination,
        mut selected: impl FnMut(Seat, &mut InPlay, &mut super::events::EventLog) -> bool,
    ) {
        let mut deaths = Vec::new();
        // Determine every departing permanent on the same board before moving cards or queuing triggers.
        for seat in self.turn_order() {
            let p = &mut self.players[seat as usize];
            deaths.extend(
                p.battlefield
                    .extract_if(.., |b| selected(seat, b, &mut self.events))
                    .map(|b| (seat, b)),
            );
        }
        self.leave_together(deaths, to);
    }

    pub(super) fn destroy_target_group(&mut self, targets: &[(Target, u16)], regenerate: bool) {
        match targets {
            [] => {}
            [(target, _)] => self.destroy_target(*target, regenerate),
            targets => {
                self.move_battlefield_group(Destination::Graveyard, |controller, body, events| {
                    targets.iter().any(|&(target, _)| {
                        target
                            == Target::Creature {
                                controller,
                                id: body.id,
                            }
                    }) && body.would_be_destroyed(regenerate, events)
                })
            }
        }
    }
    pub fn return_from_graveyards(&mut self, caster: Seat, rule: GraveyardReturn) {
        self.return_matching_from_graveyards(caster, rule, |_| true);
    }

    pub(super) fn cast_mass_return(&mut self, caster: Seat, source: super::control::Visit) {
        let mut sacrificed = std::collections::BTreeSet::new();
        self.move_creatures_to_graveyard(|b, _| {
            if super::control::Visit::of(b) == Some(source) {
                return false;
            }
            if let Some(id) = b.card.game_id {
                sacrificed.insert(id);
            }
            true
        });
        let rule = GraveyardReturn {
            filter: "Creature",
            gain_control: false,
            tapped: false,
        };
        self.return_matching_from_graveyards(caster, rule, |c| {
            c.game_id.is_none_or(|id| !sacrificed.contains(&id))
        });
    }

    pub(super) fn return_matching_from_graveyards(
        &mut self,
        caster: Seat,
        rule: GraveyardReturn,
        eligible: impl Fn(&Card) -> bool,
    ) {
        use super::counters::EntryOrigin;
        let seats = self.seats();
        let restrictions = self.graveyard_and_library_entries();
        let mut origins = [EntryOrigin::Hand; Seat::MAX];
        let mut returning = std::array::from_fn(|_| Vec::new());
        for &owner in seats {
            origins[owner as usize] =
                EntryOrigin::from_graveyard(&self.player(owner).graveyard, None);
            let controller = if rule.gain_control { caster } else { owner };
            let stranded: Vec<_> = self
                .player(owner)
                .graveyard
                .iter()
                .filter(|c| c.aura.is_some() && !self.can_enter_attached(controller, c))
                .filter_map(|c| c.graveyard_id)
                .collect();
            let from_battlefield = if self.departure_turn == self.turn {
                self.battlefield_graveyard_visits[owner as usize].as_slice()
            } else {
                &[]
            };
            let moved = self.players[owner as usize]
                .graveyard
                .extract_if(.., |card| {
                    eligible(card)
                        && rule.matches(card, owner == caster, from_battlefield)
                        && restrictions.allows(card)
                        && !card.graveyard_id.is_some_and(|id| stranded.contains(&id))
                });
            for mut card in moved {
                card.owner.get_or_insert(owner);
                returning[controller as usize].push(card);
            }
        }
        self.enter_simultaneously(returning, origins, rule.tapped);
    }

    pub(super) fn living_death(&mut self) {
        use super::counters::EntryOrigin;
        let seats = [Seat::One, Seat::Two];
        let remembered = seats.map(|seat| {
            let p = self.player_mut(seat);
            let first = p.next_exile;
            let creatures: Vec<_> = p
                .graveyard
                .extract_if(.., |c| c.has_type("Creature"))
                .collect();
            for card in creatures {
                self.move_card(seat, card, Destination::Exile);
            }
            first..self.player(seat).next_exile
        });
        self.move_creatures_to_graveyard(|_, _| true);
        let returning = seats.map(|seat| {
            let range = &remembered[seat as usize];
            self.player_mut(seat)
                .exile
                .extract_if(.., |c| c.exile_id.is_some_and(|id| range.contains(&id)))
                .collect()
        });
        self.enter_simultaneously(returning, [EntryOrigin::Exile; 2], false);
    }
    pub(super) fn return_cards_together(
        &mut self,
        controller: Seat,
        mut cards: Vec<Card<'a>>,
        origin: super::counters::EntryOrigin,
        tapped: bool,
    ) {
        if cards.len() == 1 {
            self.enter_permanents(controller, cards.pop().unwrap(), tapped, 1, origin);
        } else if !cards.is_empty() {
            let mut entering: [Vec<Card<'a>>; Seat::MAX] = Default::default();
            entering[controller as usize] = cards;
            self.enter_simultaneously(entering, [origin; Seat::MAX], tapped);
        }
    }

    pub(super) fn enter_simultaneously<const N: usize>(
        &mut self,
        cards: [Vec<Card<'a>>; N],
        origins: [super::counters::EntryOrigin; N],
        tapped_by_effect: bool,
    ) {
        let mut entries = cards.into_iter().zip(origins);
        let cards = std::array::from_fn(|_| {
            let (cards, origin) = entries.next().expect("an entry origin for each seat");
            cards.into_iter().map(move |card| (card, origin))
        });
        self.enter_simultaneously_with_origins::<N>(cards, tapped_by_effect);
    }

    pub(super) fn enter_simultaneously_with_origins<const N: usize>(
        &mut self,
        cards: [impl IntoIterator<Item = (Card<'a>, super::counters::EntryOrigin)>; N],
        tapped_by_effect: bool,
    ) {
        self.enter_simultaneously_with_attachments(cards, tapped_by_effect, |_, _| None);
    }

    pub(super) fn enter_simultaneously_with_attachments<const N: usize>(
        &mut self,
        cards: [impl IntoIterator<Item = (Card<'a>, super::counters::EntryOrigin)>; N],
        tapped_by_effect: bool,
        mut choose: impl FnMut(Seat, &Card<'a>) -> Option<super::cauldron::GraveyardCard>,
    ) {
        // All players apply entry replacements against the same pre-entry battlefield.
        let mut cards = cards.into_iter();
        let entering: [Vec<_>; N] = std::array::from_fn(|i| {
            let seat = Seat::ALL[i];
            cards
                .next()
                .unwrap()
                .into_iter()
                .filter_map(|(mut card, origin)| {
                    if card.game_id.is_none() {
                        card.game_id = Some(self.next_card_id());
                    }
                    let choice =
                        choose(seat, &card).map(super::ResolutionChoice::GraveyardAuraAttachment);
                    let entry = self.prepare_entry(seat, card, origin, tapped_by_effect, choice);
                    self.admit_entry(seat, entry, origin, None)
                })
                .collect::<Vec<_>>()
        });
        let counts = entering.each_ref().map(|cards| cards.len());
        let lands = entering
            .each_ref()
            .map(|cards| cards.iter().any(|entry| entry.card.is_land()));
        let seats = self.seats();
        for (&seat, cards) in seats.iter().zip(entering) {
            let p = self.player_mut(seat);
            for entry in cards {
                p.enter_prepared(entry);
            }
        }
        // Entrants acquire battlefield effects before any seat observes entry triggers.
        self.refresh_graveyard_text();
        self.refresh_chosen_creature_types();
        self.refresh_land_types();
        for &seat in seats.iter().take(N) {
            let i = seat as usize;
            if counts[i] > 0 {
                self.finish_single_entries(seat, counts[i], lands[i], 0, false, None);
            }
        }
        self.queue_entry_groups(&counts);
    }
    pub(crate) fn exile_entry_target(&self, seat: Seat, colors: u8) -> Option<u64> {
        self.player(seat.opponent())
            .battlefield
            .iter()
            .filter(|b| b.can_exile_for_entry(colors))
            .max_by_key(|b| (b.card.printed_mana_value(), b.power_toughness()))
            .map(|b| b.id)
    }
    pub fn choose_entry_exile_target(&mut self, id: u64) -> Result<(), &'static str> {
        let Some(&StackItem::ExileUntilLeaves { seat, colors, .. }) = self.stack.announced() else {
            return Err("expected an exile trigger");
        };
        if !self
            .player(seat.opponent())
            .battlefield
            .iter()
            .any(|b| b.id == id && b.can_exile_for_entry(colors))
        {
            return Err("ineligible exile target");
        }
        self.stack.revise_targets(|item| {
            let StackItem::ExileUntilLeaves { target, .. } = item else {
                unreachable!()
            };
            *target = id;
        });
        Ok(())
    }
    pub(super) fn exile_until_leaves(&mut self, seat: Seat, source: u64, colors: u8, target: u64) {
        if !self.player(seat).battlefield.iter().any(|b| b.id == source) {
            return;
        }
        let other = seat.opponent();
        let board = &mut self.player_mut(other).battlefield;
        if let Some(i) = board
            .iter()
            .position(|b| b.id == target && b.can_exile_for_entry(colors))
        {
            let mut b = board.remove(i);
            b.card.exiled_by = Some((seat, source));
            self.leave_battlefield(other, b, Destination::Exile);
        }
    }
    pub(super) fn exile_other_controlled_permanents(
        &mut self,
        controller: Seat,
        source: super::control::Visit,
    ) {
        let moved: Vec<_> = self
            .player_mut(controller)
            .battlefield
            .extract_if(.., |body| super::control::Visit::of(body) != Some(source))
            .map(|mut body| {
                body.card.exiled_by_visit = Some(source);
                (controller, body)
            })
            .collect();
        self.leave_together(moved, Destination::Exile);
    }
    pub(super) fn destroy_target(&mut self, target: Target, allow_regeneration: bool) {
        if let Target::Creature { controller, id } = target
            && let Some(b) = self.players[controller as usize]
                .battlefield
                .iter_mut()
                .find(|b| b.id == id)
            && b.would_be_destroyed(allow_regeneration, &mut self.events)
        {
            self.remove_target(target, Destination::Graveyard);
        }
    }
    pub(super) fn remove_target(&mut self, target: Target, to: Destination) {
        let Target::Creature { controller, id } = target else {
            return;
        };
        let p = self.player_mut(controller);
        if let Some(i) = p.battlefield.iter().position(|b| b.id == id) {
            let b = p.battlefield.remove(i);
            self.leave_battlefield(controller, b, to);
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ReanimationTarget {
    Creature,
    Planeswalker,
    CreatureOrPlaneswalker,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ReanimationLimit {
    Fixed {
        min_targets: u8,
        max_targets: u8,
        max_mana_value: Option<u32>,
    },
    DistinctUpToX,
}
impl ReanimationLimit {
    pub(crate) const ONE: Self = Self::Fixed {
        min_targets: 1,
        max_targets: 1,
        max_mana_value: None,
    };
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Reanimation {
    pub target_type: ReanimationTarget,
    pub limit: ReanimationLimit,
    pub black_zombies: bool,
    pub any_graveyard: bool,
    pub lose_mana_value: bool,
}
impl Card<'_> {
    pub(crate) fn player_graveyard_exile(
        &self,
    ) -> Option<super::graveyard_exiler::PlayerGraveyardExile> {
        self.spell.iter().find_map(|effect| match effect {
            super::Effect::ExilePlayerGraveyard(rule) => Some(*rule),
            _ => None,
        })
    }

    pub(crate) fn graveyard_exile(&self) -> Option<bool> {
        self.spell.iter().find_map(|effect| match effect {
            super::Effect::ExileGraveyard { creatures_only } => Some(*creatures_only),
            _ => None,
        })
    }
    pub(crate) fn reanimation(&self) -> Option<Reanimation> {
        self.spell.iter().find_map(|effect| match effect {
            super::Effect::Reanimate(r) => Some(*r),
            _ => None,
        })
    }
}

impl Reanimation {
    pub(crate) fn requires_distinct_mana_values(self) -> bool {
        self.limit == ReanimationLimit::DistinctUpToX
    }

    fn eligible(self, card: &Card, x: u16) -> bool {
        let matches = match self.target_type {
            ReanimationTarget::Creature => card.has_type("Creature"),
            ReanimationTarget::Planeswalker => card.has_type("Planeswalker"),
            ReanimationTarget::CreatureOrPlaneswalker => {
                card.has_type("Creature") || card.has_type("Planeswalker")
            }
        };
        let maximum = match self.limit {
            ReanimationLimit::Fixed { max_mana_value, .. } => max_mana_value,
            ReanimationLimit::DistinctUpToX => Some(u32::from(x)),
        };
        matches && maximum.is_none_or(|n| card.printed_mana_value() <= n)
    }

    pub(super) fn valid(self, game: &Game, caster: Seat, target: Target, casting: bool) -> bool {
        let ReanimationLimit::Fixed {
            min_targets,
            max_targets,
            ..
        } = self.limit
        else {
            return target == Target::None;
        };
        if target == Target::None {
            return min_targets == 0;
        }
        let Target::Graveyard {
            owner,
            first,
            second,
        } = target
        else {
            return false;
        };
        if !game.seats().contains(&owner)
            || owner != caster && !self.any_graveyard
            || second == Some(first)
            || (max_targets == 1 && second.is_some())
        {
            return false;
        }
        let legal = |id| {
            game.player(owner)
                .graveyard
                .iter()
                .any(|c| c.graveyard_id == Some(id) && self.eligible(c, 0))
        };
        if casting {
            legal(first) && second.is_none_or(legal)
        } else {
            legal(first) || second.is_some_and(legal)
        }
    }

    pub(crate) fn choose(self, game: &Game, seat: Seat) -> Option<Target> {
        let ReanimationLimit::Fixed { max_targets, .. } = self.limit else {
            return self
                .eligible_cards(game, seat, u16::MAX)
                .next()
                .map(|_| Target::None);
        };
        let mut targets: Vec<_> = self
            .eligible_cards(game, seat, 0)
            .filter(|(_, c)| {
                !game.duplicates_working_legend(seat, c)
                    && (!self.lose_mana_value
                        || game.loss_prevented(seat)
                        || c.cant_lose
                        || c.printed_mana_value() < game.player(seat).life.max(0) as u32)
            })
            .collect();
        targets.sort_by_key(|(_, c)| std::cmp::Reverse((c.printed_mana_value(), c.combo_weight)));
        let (owner, card) = *targets.first()?;
        let first = card.graveyard_id?;
        let second = (max_targets >= 2)
            .then(|| {
                targets
                    .iter()
                    .skip(1)
                    .find_map(|(o, c)| if *o == owner { c.graveyard_id } else { None })
            })
            .flatten();
        Some(Target::Graveyard {
            owner,
            first,
            second,
        })
    }

    fn eligible_cards<'g, 'a>(
        self,
        game: &'g Game<'a>,
        seat: Seat,
        x: u16,
    ) -> impl Iterator<Item = (Seat, &'g Card<'a>)> + use<'g, 'a> {
        game.seat_order_from(seat)
            .filter(move |&owner| self.any_graveyard || owner == seat)
            .flat_map(move |owner| game.player(owner).graveyard.iter().map(move |c| (owner, c)))
            .filter(move |(_, card)| self.eligible(card, x))
    }

    pub(super) fn choose_required_target(
        self,
        game: &Game,
        seat: Seat,
    ) -> Option<super::cauldron::GraveyardCard> {
        self.choose(game, seat)
            .and_then(super::cauldron::GraveyardCard::from_target)
            .or_else(|| {
                self.eligible_cards(game, seat, 0)
                    .find_map(|(owner, card)| {
                        Some(super::cauldron::GraveyardCard {
                            owner,
                            id: card.graveyard_id?,
                        })
                    })
            })
    }

    pub(super) fn eligible_target<'g, 'a>(
        self,
        game: &'g Game<'a>,
        caster: Seat,
        target: super::cauldron::GraveyardCard,
        x: u16,
    ) -> Option<&'g Card<'a>> {
        if !game.seats().contains(&target.owner) || target.owner != caster && !self.any_graveyard {
            return None;
        }
        game.player(target.owner)
            .graveyard
            .iter()
            .find(|card| card.graveyard_id == Some(target.id) && self.eligible(card, x))
    }

    pub(super) fn valid_distinct_targets(
        self,
        game: &Game,
        caster: Seat,
        x: u16,
        targets: &[super::cauldron::GraveyardCard],
    ) -> bool {
        if !self.requires_distinct_mana_values() {
            return false;
        }
        let mut values = std::collections::HashSet::with_capacity(targets.len());
        targets.iter().all(|&target| {
            self.eligible_target(game, caster, target, x)
                .is_some_and(|card| values.insert(card.printed_mana_value()))
        })
    }

    pub(crate) fn preferred_distinct_targets(
        self,
        game: &Game,
        caster: Seat,
        x: u16,
    ) -> Vec<(super::cauldron::GraveyardCard, u32)> {
        let mut choices = std::collections::BTreeMap::new();
        for (owner, card) in self.eligible_cards(game, caster, x) {
            if game.duplicates_working_legend(caster, card) {
                continue;
            }
            if let Some(id) = card.graveyard_id {
                let value = card.printed_mana_value();
                let score = crate::state_evaluator::deploy_value(card);
                let entry = choices.entry(value).or_insert((owner, id, score));
                if score > entry.2 {
                    *entry = (owner, id, score);
                }
            }
        }
        choices
            .into_iter()
            .map(|(value, (owner, id, _))| (super::cauldron::GraveyardCard { owner, id }, value))
            .collect()
    }

    pub(crate) fn has_distinct_target(self, game: &Game, caster: Seat, x: u16) -> bool {
        self.eligible_cards(game, caster, x)
            .any(|(_, card)| !game.duplicates_working_legend(caster, card))
    }
}

impl<'a> Game<'a> {
    /// Cast a spell with an announced X and any number of distinct-mana-value graveyard targets.
    pub fn cast_reanimating_up_to_x(
        &mut self,
        caster: Seat,
        source: super::CastFrom,
        x: u16,
        targets: &[super::cauldron::GraveyardCard],
    ) -> Result<(), &'static str> {
        self.commit_cast(
            caster,
            source,
            Target::None,
            super::CastCosts {
                x,
                graveyard_targets: Some(targets),
                ..Default::default()
            },
            |_, _| {},
        )
    }

    pub(super) fn reanimate(&mut self, caster: Seat, rule: Reanimation, target: Target) {
        let Target::Graveyard {
            owner,
            first,
            second,
        } = target
        else {
            return;
        };
        self.reanimate_targets(
            caster,
            rule,
            0,
            std::iter::once(first)
                .chain(second)
                .map(|id| super::cauldron::GraveyardCard { owner, id }),
        );
    }

    pub(super) fn reanimate_targets(
        &mut self,
        caster: Seat,
        rule: Reanimation,
        x: u16,
        targets: impl IntoIterator<Item = super::cauldron::GraveyardCard>,
    ) {
        let origin =
            super::counters::EntryOrigin::from_graveyard(&self.player(caster).graveyard, None);
        let restrictions = self.graveyard_and_library_entries();
        let mut entering = Vec::with_capacity(2);
        let mut life_loss = 0i32;
        for super::cauldron::GraveyardCard { owner, id } in targets {
            if !self.seats().contains(&owner) || owner != caster && !rule.any_graveyard {
                continue;
            }
            let graveyard = &mut self.player_mut(owner).graveyard;
            if let Some(i) = graveyard
                .iter()
                .position(|c| c.graveyard_id == Some(id) && rule.eligible(c, x))
            {
                if rule.lose_mana_value {
                    life_loss = life_loss.saturating_add(
                        i32::try_from(graveyard[i].printed_mana_value()).unwrap_or(i32::MAX),
                    );
                }
                if !restrictions.allows(&graveyard[i]) {
                    continue;
                }
                let mut card = graveyard.remove(i);
                if owner != caster {
                    card.owner = Some(owner);
                }
                if rule.black_zombies {
                    card.set_lattice_color(false);
                    card.colors_before_reanimation = Some(card.colors);
                    card.colors |= 4;
                }
                let entry = self.prepare_entry(caster, card, origin, false, None);
                entering.extend(self.admit_entry(caster, entry, origin, None));
            }
        }
        let count = entering.len();
        if count == 0 {
            self.change_life(caster, -life_loss);
            return;
        }
        let reanimation_color_at = if rule.black_zombies {
            self.next_effect_timestamp()
        } else {
            0
        };
        let p = self.player_mut(caster);
        let land = entering.iter().any(|entry| entry.card.is_land());
        for entry in entering {
            p.enter_prepared(entry);
            p.battlefield.last_mut().unwrap().reanimation_color_at = reanimation_color_at;
        }
        self.finish_entries(caster, count, land, 0);
        self.change_life(caster, -life_loss);
    }
}
