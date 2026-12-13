//! Forge's separate AI and random deck removal hints, and the per-controller combo exemptions.
use crate::{
    ai_lists::AiLists,
    catalog::Catalog,
    deck::Printed,
    deck_plan::{DeckPlan, Setting},
    game::Card,
    printing::PrintDb,
    recognizer::Section,
};
use std::collections::BTreeMap;
#[derive(Debug, Default, Copy, Clone, Eq, PartialEq)]
pub struct Hints {
    pub ai: bool,
    pub random: bool,
    pub non_commander: bool,
}
impl Hints {
    pub fn read(script: &str) -> Self {
        let mut hints = Self::default();
        for marker in script
            .lines()
            .filter_map(|l| l.trim().strip_prefix("AI:RemoveDeck:"))
        {
            hints.ai |= marker.eq_ignore_ascii_case("All");
            hints.random |= marker.eq_ignore_ascii_case("Random");
            hints.non_commander |= marker.eq_ignore_ascii_case("NonCommander");
        }
        hints
    }
    pub fn removed_from_ai(&self, name: &str, flat_allowlist: bool) -> bool {
        self.ai && !(flat_allowlist && AiLists::bundled().playable(name))
    }
    pub fn removed_from_random(&self, name: &str, flat_allowlist: bool) -> bool {
        self.random && !(flat_allowlist && AiLists::bundled().playable(name))
    }
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AiMode {
    Heuristic,
    FlatMonteCarlo,
    FullSimulation,
}
pub type Complaints = BTreeMap<Section, Vec<String>>;

pub(crate) fn complaints(
    sections: &BTreeMap<Section, BTreeMap<String, u32>>,
    db: &Catalog,
    prints: &PrintDb,
    mode: AiMode,
    flat_allowlist: bool,
) -> Result<Complaints, String> {
    let mut flagged = Complaints::new();
    if mode == AiMode::FullSimulation {
        return Ok(flagged);
    }
    let mut deck = Vec::new();
    for (&section, entries) in sections {
        for (request, &count) in entries {
            let paper = prints
                .request(request)
                .ok_or_else(|| format!("missing printing {request}"))?;
            let script = db
                .get(&paper.print.name)
                .ok_or_else(|| format!("missing card rules for {request}"))?;
            if Hints::read(script).removed_from_ai(&paper.print.name, flat_allowlist) {
                flagged.entry(section).or_default().push(request.clone());
            }
            if mode == AiMode::FlatMonteCarlo
                && matches!(section, Section::Main | Section::Commander)
            {
                let printed = Printed::read(script)?;
                let c = Card {
                    types: printed.types,
                    script,
                    ..Card::plain(printed.name)
                };
                deck.push((c, count));
            }
        }
    }
    if mode == AiMode::FlatMonteCarlo && !flagged.is_empty() {
        let plan = DeckPlan::read(
            deck.iter()
                .flat_map(|(c, n)| std::iter::repeat_n(c, *n as usize)),
            Setting::Auto,
        );
        flagged.retain(|_, requests| {
            requests
                .retain(|s| !plan.registered_piece(crate::card_request::Request::parse(s).name));
            !requests.is_empty()
        });
    }
    Ok(flagged)
}

impl Card<'_> {
    pub fn ai_hints(&self) -> Hints {
        self.opening
            .ai_hints
            .unwrap_or_else(|| Hints::read(self.script))
    }
    pub(crate) fn nonland_mana_permanent(&self) -> bool {
        self.permanent != crate::game::Permanent::Plain
            && !self.is_land()
            && (self.mana_ability.is_some()
                || !self.additional_mana.is_empty()
                || !self.mana_filters.is_empty()
                || self.dynamic_mana.is_some()
                || self.library_mana.is_some()
                || self.hand_discard_mana.is_some()
                || self.hand_exile_mana.is_some())
    }
    pub fn rollout_cantrip(&self) -> bool {
        if self.is_land() || self.printed_mana_value() > 2 || !self.ai_hints().ai {
            return false;
        }
        crate::game::dredge::has_linked_effect(self.script, true, |op, line| {
            matches!(
                op,
                "Draw"
                    | "RevealHand"
                    | "Reveal"
                    | "PeekAndReveal"
                    | "Dig"
                    | "DigUntil"
                    | "NameCard"
            ) || op == "ChangeZone" && crate::ability::field(line, "Origin") == Some("Library")
        })
    }
}
impl crate::game::Player<'_> {
    pub fn flat_mc_only_play(&self, c: &Card, enabled: bool) -> bool {
        if !enabled || !c.ai_hints().ai || self.deck_plan.registered_piece(c.name) {
            return false;
        }
        let n = c.spell.iter().find_map(|e| match e {
            crate::game::Effect::LibraryTutor(crate::game::LibraryTutor::Intuition) => Some(3),
            crate::game::Effect::LibraryTutor(crate::game::LibraryTutor::ToHand) => Some(1),
            _ => None,
        });
        !n.is_some_and(|n| {
            self.deck_plan
                .replenish
                .tutor_picks(self, &self.library, n)
                .is_some()
                || self
                    .library
                    .iter()
                    .any(|x| self.deck_plan.registered_piece(x.name))
        })
    }
}

impl<'a> crate::game::Game<'a> {
    pub(crate) fn flat_mc_only_play(
        &self,
        seat: crate::game::Seat,
        card: &Card<'a>,
        enabled: bool,
    ) -> bool {
        if let Some(tutor) = crate::game::hand_search::TutorAbility::spell(card) {
            let p = self.player(seat);
            return enabled
                && card.ai_hints().ai
                && !p.deck_plan.registered_piece(card.name)
                && !self.tutor_has_plan_target(seat, card, tutor);
        }
        self.player(seat).flat_mc_only_play(card, enabled)
    }
}
