//! A source can be an object on the battlefield or command zone, a stack source,
//! or an object referred to by a stack item.
use super::{
    Card, Game, InPlay, ResolutionChoice, Seat, StackItem, Target, card_identity::CardId,
    control::Visit, damage::DamageSource, depths::PermanentRef, pact::Source,
    player_effect::PlayerEffect,
};
use std::collections::HashSet;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Section {
    Battlefield,
    Stack,
    Referenced,
    Command,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Row {
    Heading(Section),
    Card { id: CardId, name: String },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Recipients {
    Activator,
    Opponents,
    All,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum DamageFilter {
    Color(u8),
    Artifact,
    Land,
}

impl DamageFilter {
    pub(super) fn matches(self, damage: DamageSource) -> bool {
        match self {
            Self::Color(color) => damage.colors & color != 0,
            Self::Artifact => damage.artifact,
            Self::Land => damage.land,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct Rule<'a> {
    pub amount: u16,
    pub filter: Option<&'a str>,
    pub recipients: Recipients,
    pub remember: bool,
    pub prevent_once: Option<DamageFilter>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum SourceKey {
    Card(Visit),
    Spell(u64),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Shield {
    source: SourceKey,
    filter: DamageFilter,
}

impl Shield {
    pub(super) fn prevents(self, source: DamageSource) -> bool {
        let key = match source.identity {
            Source::Spell(id) => Some(SourceKey::Spell(id)),
            _ => source.visit().map(SourceKey::Card),
        };
        key == Some(self.source) && self.filter.matches(source)
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Pending<'a> {
    pub activator: Seat,
    pub source: Visit,
    pub name: &'a str,
    pub edition: &'a str,
    pub rule: Rule<'a>,
}

impl<'a> Pending<'a> {
    pub(super) fn on(activator: Seat, host: &InPlay<'a>, rule: Rule<'a>) -> Option<Self> {
        Some(Self {
            activator,
            rule,
            source: Visit::of(host)?,
            name: host.card.name,
            edition: host.card.edition,
        })
    }
}

pub(super) type Chooser<'c> = dyn Fn(Seat, &[Row]) -> Option<CardId> + 'c;

#[derive(Clone, Copy)]
struct Candidate<'g, 'a> {
    card: &'g Card<'a>,
    permanent: Option<&'g InPlay<'a>>,
    controller: Seat,
    key: SourceKey,
}

impl<'g, 'a> Candidate<'g, 'a> {
    fn permanent(controller: Seat, body: &'g InPlay<'a>) -> Option<Self> {
        Some(Self {
            card: &body.card,
            permanent: Some(body),
            controller,
            key: SourceKey::Card(Visit::of(body)?),
        })
    }

    fn card(controller: Seat, card: &'g Card<'a>) -> Option<Self> {
        Some(Self {
            card,
            permanent: None,
            controller,
            key: SourceKey::Card(Visit::from_card(card)?),
        })
    }

    fn spell(spell: &'g super::counter::Spell<'a>) -> Self {
        Self {
            card: &spell.card,
            permanent: None,
            controller: spell.caster,
            key: SourceKey::Spell(spell.id),
        }
    }
}

impl<'a> Game<'a> {
    fn source_for_permanent(&self, reference: PermanentRef) -> Option<Candidate<'_, 'a>> {
        Candidate::permanent(reference.controller, self.permanent_by_ref(reference)?)
    }

    fn source_for_item<'g>(&'g self, item: &'g StackItem<'a>) -> Option<Candidate<'g, 'a>> {
        match item {
            StackItem::Spell(spell) => Some(Candidate::spell(spell)),
            StackItem::ChooseSource(pending) => pending
                .source
                .find(self)
                .and_then(|reference| self.source_for_permanent(reference)),
            _ => {
                let source = item.damage_source()?;
                let visit = source.visit()?;
                if let Some(reference) = visit.find(self) {
                    return self.source_for_permanent(reference);
                }
                if let Some(body) = visit.last_known(self) {
                    return Candidate::permanent(source.controller, body);
                }
                let card = self.card_by_id(visit.card_id())?;
                if !visit.matches_card(card) {
                    return None;
                }
                Some(Candidate {
                    card,
                    permanent: None,
                    controller: source.controller,
                    key: SourceKey::Card(visit),
                })
            }
        }
    }

    fn source_for_referenced_target(&self, target: Target) -> Option<Candidate<'_, 'a>> {
        match target {
            Target::Creature { controller, id } => {
                self.source_for_permanent(PermanentRef { controller, id })
            }
            Target::Spell(id) => self.spell(id).map(Candidate::spell),
            Target::Ability(id) => self.source_for_item(self.stack.ability_item(id)?),
            Target::Gift { permanent, .. } => self.source_for_permanent(permanent),
            Target::HandCard { controller, index } => {
                Candidate::card(controller, self.player(controller).hand.get(index)?)
            }
            Target::Graveyard { owner, first, .. } => {
                let card = self
                    .player(owner)
                    .graveyard
                    .iter()
                    .find(|c| c.graveyard_id == Some(first))?;
                Candidate::card(owner, card)
            }
            _ => None,
        }
    }

    fn source_rows(&self, pending: Pending<'a>) -> (Vec<Row>, Vec<(CardId, SourceKey)>) {
        let source_controller = pending
            .source
            .find(self)
            .map_or(pending.activator, |r| r.controller);
        let source_id = pending.source.card_id();
        let mut rows = Vec::new();
        let mut keys = Vec::new();
        let mut seen = HashSet::new();
        let mut previous = None;
        let mut add = |group, candidate: Candidate| {
            let Some(id) = candidate.card.game_id else {
                return;
            };
            if pending.rule.filter.is_some_and(|filter| {
                !super::validity::source_card_matches(
                    candidate.card,
                    candidate.permanent,
                    matches!(candidate.key, SourceKey::Spell(_)),
                    filter,
                    candidate.controller,
                    source_controller,
                    source_id,
                )
            }) || !seen.insert(id)
            {
                return;
            }
            if previous != Some(group) {
                rows.push(Row::Heading(group));
                previous = Some(group);
            }
            rows.push(Row::Card {
                id,
                name: candidate.card.display_name().into(),
            });
            keys.push((id, candidate.key));
        };
        for &seat in self.seats() {
            for body in &self.player(seat).battlefield {
                if let Some(candidate) = Candidate::permanent(seat, body) {
                    add(Section::Battlefield, candidate);
                }
            }
        }
        for candidate in self
            .stack
            .iter()
            .rev()
            .filter_map(|item| self.source_for_item(item))
        {
            add(Section::Stack, candidate);
        }
        for item in self.stack.iter().rev() {
            match item {
                StackItem::Spell(spell) => {
                    for target in spell.recipients() {
                        if let Some(candidate) = self.source_for_referenced_target(target) {
                            add(Section::Referenced, candidate);
                        }
                        if let Target::Graveyard {
                            owner,
                            second: Some(first),
                            ..
                        } = target
                            && let Some(candidate) =
                                self.source_for_referenced_target(Target::Graveyard {
                                    owner,
                                    first,
                                    second: None,
                                })
                        {
                            add(Section::Referenced, candidate);
                        }
                    }
                }
                StackItem::BoardAbility(ability) => {
                    for target in ability.targets.iter() {
                        if let Some(candidate) = self.source_for_permanent(target) {
                            add(Section::Referenced, candidate);
                        }
                    }
                }
                StackItem::EntryDamage(ability) => {
                    if let Some(candidate) = self.source_for_referenced_target(ability.target) {
                        add(Section::Referenced, candidate);
                    }
                }
                _ => {}
            }
        }
        for &seat in self.seats() {
            for card in &self.player(seat).command_zone {
                if !card.face_down
                    && let Some(candidate) = Candidate::card(seat, card)
                {
                    add(Section::Command, candidate);
                }
            }
        }
        (rows, keys)
    }

    /// Resolve a source selection with a chooser. Section headings are display rows.
    pub fn resolve_source_choices_with(
        &mut self,
        choose: impl Fn(Seat, &[Row]) -> Option<CardId>,
    ) -> Result<(), &'static str> {
        if !matches!(self.stack.last(), Some(StackItem::ChooseSource(_))) {
            return Err("expected a choose-source ability");
        }
        let mut next = self.clone();
        next.resolve_top_choices(ResolutionChoice::SourceChoices(&choose), None)?;
        self.commit_game_copy(next);
        Ok(())
    }

    pub(super) fn resolve_source_choices(
        &mut self,
        pending: Pending<'a>,
        choose: Option<&Chooser<'_>>,
    ) -> Result<(), &'static str> {
        let (mut rows, mut keys) = self.source_rows(pending);
        if keys.is_empty() {
            return Ok(());
        }
        let seats: Vec<_> = self
            .seat_order_from(pending.activator)
            .filter(|&seat| self.player_result(seat) == Some(super::PlayerResult::Playing))
            .filter(|&seat| match pending.rule.recipients {
                Recipients::Activator => seat == pending.activator,
                Recipients::Opponents => !self.allied(pending.activator, seat),
                Recipients::All => true,
            })
            .collect();
        for recipient in seats {
            let mut chosen = Vec::new();
            for _ in 0..pending.rule.amount {
                let Some(&(first, _)) = keys.first() else {
                    break;
                };
                let preferred = pending
                    .rule
                    .prevent_once
                    .and_then(|_| self.threatening_source(recipient))
                    .and_then(|threat| keys.iter().find(|(_, key)| *key == threat).map(|k| k.0));
                let id = if let Some(choose) = choose {
                    choose(recipient, &rows).ok_or("choose one of the offered source cards")?
                } else {
                    preferred.unwrap_or(first)
                };
                let index = keys
                    .iter()
                    .position(|&(candidate, _)| candidate == id)
                    .ok_or("source is no longer offered")?;
                let (_, key) = keys.remove(index);
                rows.retain(
                    |row| !matches!(row, Row::Card { id: candidate, .. } if *candidate == id),
                );
                chosen.push(id);
                if let Some(filter) = pending.rule.prevent_once {
                    self.add_source_effect(
                        recipient,
                        PlayerEffect::PreventSourceOnce(Shield {
                            source: key,
                            filter,
                        }),
                        Some((pending.name, pending.source.card_id())),
                        pending.edition,
                    );
                }
            }
            if let Some(source) = pending.source.find(self) {
                let body = self
                    .player_mut(source.controller)
                    .battlefield
                    .iter_mut()
                    .find(|body| body.id == source.id)
                    .unwrap();
                if pending.rule.remember {
                    std::sync::Arc::make_mut(
                        body.remembered_sources.get_or_insert_with(Default::default),
                    )
                    .extend(&chosen);
                }
                body.chosen_sources = if pending.rule.prevent_once.is_some() {
                    Default::default()
                } else {
                    chosen.into()
                };
            }
        }
        Ok(())
    }

    fn threatening_source(&self, seat: Seat) -> Option<SourceKey> {
        self.stack.iter().rev().find_map(|item| {
            self.damaging_source(item, seat)?;
            self.source_for_item(item).map(|candidate| candidate.key)
        })
    }

    pub(super) fn wants_source_shield(&self, seat: Seat, pending: Pending<'a>) -> bool {
        let Some(filter) = pending.rule.prevent_once else {
            return false;
        };
        let Some(source) = self.threatening_source(seat) else {
            return false;
        };
        let wanted = Shield { source, filter };
        if self
            .player(seat)
            .has_effect(PlayerEffect::PreventSourceOnce(wanted))
        {
            return false;
        }
        self.source_rows(pending)
            .1
            .iter()
            .any(|&(_, key)| key == source)
    }
}

impl InPlay<'_> {
    pub fn chosen_sources(&self) -> &[CardId] {
        &self.chosen_sources
    }

    pub fn remembered_sources(&self) -> &[CardId] {
        self.remembered_sources
            .as_deref()
            .map_or(&[], Vec::as_slice)
    }
}
