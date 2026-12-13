//! Build the deck reader's explanation only when requested. Java prints role sets in scan order.
use super::{Card, Combo, DeckPlan, Setting};
use std::collections::{BTreeMap, BTreeSet, HashMap};

#[derive(Default)]
pub(crate) struct Details {
    values: BTreeMap<Combo, String>,
    order: HashMap<String, usize>,
}
impl Details {
    pub(super) fn insert(&mut self, kind: Combo, detail: String) {
        self.values.insert(kind, detail);
    }
    pub(crate) fn names<T: AsRef<str>>(&self, names: &BTreeSet<T>) -> String {
        let mut sorted: Vec<_> = names.iter().map(AsRef::as_ref).collect();
        sorted.sort_by_key(|name| self.order.get(*name).copied().unwrap_or(usize::MAX));
        format!("[{}]", sorted.join(", "))
    }

    pub(super) fn other_details<'a: 'c, 'c>(
        &mut self,
        cards: impl Iterator<Item = &'c Card<'a>> + Clone,
    ) {
        let note = crate::game::replenish::Plan::description(cards.clone(), self);
        self.insert(Combo::Replenish, note);
        let mut winners = BTreeSet::new();
        let mut outlets = BTreeSet::new();
        let (mut doomsdays, mut pile) = (0, 0);
        let lists = crate::ai_lists::AiLists::bundled();
        for c in cards.filter(|c| !c.is_token && !c.is_land()) {
            let has = |role| lists.has(role, Some(c.name));
            if has("LIBRARY_OUT_PAYOFF") {
                winners.insert(c.name);
            } else if has("SELF_MILL_OUTLET") {
                outlets.insert(c.name);
            }
            if has("DOOMSDAY") {
                doomsdays += 1;
            } else if !has("LIBRARY_OUT_PAYOFF") && (has("DOOMSDAY_DRAW") || has("DOOMSDAY_MANA")) {
                pile += 1;
            }
        }
        self.insert(
            Combo::LibraryOut,
            format!(
                "winners={}, outlets={}",
                self.names(&winners),
                self.names(&outlets)
            ),
        );
        self.insert(
            Combo::Doomsday,
            format!(
                "doomsday={doomsdays}, winners={}, pile cards={pile}",
                self.names(&winners)
            ),
        );
    }
}

impl Combo {
    pub fn label(self) -> &'static str {
        use Combo::*;
        match self {
            MassReanimation => "MASS_REANIMATION",
            Reanimator => "REANIMATOR",
            Storm => "STORM",
            TutorStorm => "TUTOR_STORM",
            CreatureCopy => "CREATURE_COPY",
            CascadePayoff => "CASCADE_PAYOFF",
            CheatFatty => "CHEAT_FATTY",
            GoWide => "GO_WIDE",
            Mill => "MILL",
            Affinity => "AFFINITY",
            Dredge => "DREDGE",
            Madness => "MADNESS",
            Atog => "ATOG",
            Replenish => "REPLENISH",
            DarkDepths => "DARK_DEPTHS",
            FreeCast => "FREE_CAST",
            ArtifactEngine => "ARTIFACT_ENGINE",
            LibraryOut => "LIBRARY_OUT",
            Pair => "PAIR",
            LibraryCut => "LIBRARY_CUT",
            Doomsday => "DOOMSDAY",
        }
    }
}

impl DeckPlan {
    /// Explain the main-deck classification, including each retained combo's strength and evidence.
    pub fn describe<'a: 'c, 'c>(
        cards: impl Iterator<Item = &'c Card<'a>> + Clone,
        setting: Setting,
    ) -> String {
        let mut notes = Details::default();
        for (i, c) in cards.clone().filter(|c| !c.is_token).enumerate() {
            if !notes.order.contains_key(c.name) {
                notes.order.insert(c.name.to_owned(), i);
            }
        }
        let plan = Self::read_with_report(cards, setting, Some(&mut notes));
        let base = format!("{:?}", plan.archetype).to_ascii_uppercase();
        if plan.combos.is_empty() {
            return base;
        }
        let combos = plan
            .combos
            .iter()
            .map(|(kind, strength)| format!("{}({strength}: {})", kind.label(), notes.values[kind]))
            .collect::<Vec<_>>()
            .join(", ");
        format!("{base}[{combos}]")
    }
}
