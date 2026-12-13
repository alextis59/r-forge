//! Creature types noted for a battlefield object survive copying the game and control changes.
use super::{Card, Game, InPlay, ResolutionChoice, Seat, StackItem, control::Visit};
use std::{collections::HashMap, sync::Arc};

#[derive(Clone, Debug)]
pub(super) enum Options {
    All,
    Listed(Arc<[&'static str]>),
}

impl Options {
    pub(super) fn for_card(card: &Card) -> Self {
        if card.all_creature_types {
            return Self::All;
        }
        Self::Listed(Self::printed_types(card).collect())
    }

    pub(super) fn printed_types<'b>(card: &'b Card<'_>) -> impl Iterator<Item = &'static str> + 'b {
        let types = card.current_types();
        let mut words = types.split_whitespace().peekable();
        std::iter::from_fn(move || {
            let word = words.next()?;
            Some(if word == "Time" && words.next_if_eq(&"Lord").is_some() {
                "Time Lord"
            } else {
                word
            })
        })
        .filter_map(super::animation::canonical_creature_type)
    }
}

#[derive(Clone, Debug)]
pub(super) struct Note {
    pub source: Visit,
    pub controller: Seat,
    pub options: Options,
}

impl InPlay<'_> {
    pub fn noted_creature_types(&self) -> &[&'static str] {
        self.noted_types.as_deref().map_or(&[], Vec::as_slice)
    }
}

impl Game<'_> {
    fn note_options(&self, note: &Note) -> Vec<&'static str> {
        let Some(body) = note
            .source
            .find(self)
            .and_then(|r| self.permanent_by_ref(r))
        else {
            return Vec::new();
        };
        let is_new = |ty: &&str| !body.noted_creature_types().contains(ty);
        match &note.options {
            Options::All => crate::deck_hints::creature_type_names(include_str!(
                "../../resources/lists/TypeLists.txt"
            ))
            .filter(is_new)
            .collect(),
            Options::Listed(types) => types.iter().copied().filter(is_new).collect(),
        }
    }

    pub fn creature_type_note_options(&self) -> Vec<&'static str> {
        match self.stack.last() {
            Some(StackItem::NoteCreatureType(note)) => self.note_options(note),
            _ => Vec::new(),
        }
    }

    pub fn resolve_noting_creature_type(&mut self, choice: &str) -> Result<(), &'static str> {
        let choice = super::animation::canonical_creature_type(choice)
            .filter(|t| self.creature_type_note_options().contains(t))
            .ok_or("illegal creature type to note")?;
        self.resolve_top_choices(ResolutionChoice::NoteCreatureType(choice), None)
    }

    pub(super) fn resolve_creature_type_note(&mut self, note: &Note, selection: ResolutionChoice) {
        let options = self.note_options(note);
        let Some(&first) = options.first() else {
            return;
        };
        let choice = match selection {
            ResolutionChoice::NoteCreatureType(ty) => ty,
            _ if options.len() > 1 => self
                .preferred_note(note.controller, &options)
                .unwrap_or(first),
            _ => first,
        };
        if let Some(r) = note.source.find(self)
            && let Some(body) = self
                .player_mut(r.controller)
                .battlefield
                .iter_mut()
                .find(|b| b.id == r.id)
        {
            Arc::make_mut(body.noted_types.get_or_insert_with(Default::default)).push(choice);
        }
    }

    fn preferred_note(&self, seat: Seat, choices: &[&str]) -> Option<&'static str> {
        let player = self.player(seat);
        let cards = player
            .battlefield
            .iter()
            .map(|b| (&b.card, 1))
            .chain(
                player
                    .library
                    .iter()
                    .chain(&player.graveyard)
                    .map(|c| (c, 1)),
            )
            .chain(player.hand.iter().map(|c| (c, 2)))
            .chain(
                player
                    .exile
                    .iter()
                    .chain(&player.command_zone)
                    .map(|c| (c, 1)),
            )
            .chain(self.stack.iter().filter_map(|s| match s {
                StackItem::Spell(s) if s.caster == seat => Some((&s.card, 1)),
                _ => None,
            }));
        let mut counts = HashMap::new();
        for (card, weight) in cards {
            if card.is_token
                || card.all_creature_types
                || card.copy_creature_on_entry
                || !(card.has_type("Creature")
                    || card.has_type("Kindred")
                    || card.has_type("Tribal"))
            {
                continue;
            }
            for ty in Options::printed_types(card) {
                let order = counts.len();
                counts.entry(ty).or_insert((0, order)).0 +=
                    if card.commander.is_some() { 2 } else { weight };
            }
        }
        let types = counts.len();
        choices
            .iter()
            .copied()
            .filter_map(|ty| {
                let (ty, &(count, order)) = counts.get_key_value(ty)?;
                Some((*ty, count, order))
            })
            .max_by_key(|(ty, count, order)| {
                (
                    *count,
                    std::cmp::Reverse(super::cast_restriction::type_bucket(ty, types)),
                    std::cmp::Reverse(*order),
                )
            })
            .map(|(ty, _, _)| ty)
    }
}
