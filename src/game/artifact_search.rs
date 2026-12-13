//! Artifact searches that exchange a permanent in play for an artifact from the library.
use super::{
    Card, CastCosts, CastFrom, Effect, Game, Player, ResolutionChoice, Seat, StackItem, Target,
    land_search::SacrificeKind,
};

impl Card<'_> {
    fn untaps_artifacts(&self) -> bool {
        self.vault.untap.is_some()
            || self
                .script
                .lines()
                .filter_map(|line| line.strip_prefix("A:"))
                .any(|a| {
                    crate::ability::field(a, "AB") == Some("Untap")
                        && crate::ability::field(a, "ValidTgts")
                            .is_some_and(|v| v.contains("Artifact"))
                })
    }
    pub(super) fn artifact_key(&self) -> bool {
        self.has_type("Artifact") && self.untaps_artifacts()
    }
    pub(super) fn vault_piece(&self) -> bool {
        self.is_time_vault() || self.has_type("Artifact") && self.untaps_artifacts()
    }
}

impl<'a> Player<'a> {
    pub fn has_vault_loop(&self) -> bool {
        let cards = self
            .hand
            .iter()
            .chain(&self.graveyard)
            .chain(&self.library)
            .chain(self.battlefield.iter().map(|b| &b.card));
        cards.clone().any(Card::is_time_vault)
            && cards
                .clone()
                .any(|c| c.has_type("Artifact") && c.untaps_artifacts())
    }
    /// Returns an index in the offered order. Oswald may be restricted to intermediate artifacts.
    pub fn tinker_pick<'b>(
        &self,
        options: impl Iterator<Item = &'b Card<'a>> + Clone,
    ) -> Option<usize>
    where
        'a: 'b,
    {
        let vault_in_play = self.battlefield.iter().any(|b| b.card.is_time_vault());
        let key_in_play = self.battlefield.iter().any(|b| b.card.untaps_artifacts());
        let vault = options.clone().position(Card::is_time_vault);
        if !vault_in_play
            && (key_in_play || self.hand.iter().any(Card::untaps_artifacts))
            && vault.is_some()
        {
            return vault;
        }
        if vault_in_play && !key_in_play {
            return options
                .clone()
                .position(|c| c.has_type("Artifact") && c.untaps_artifacts());
        }
        if vault.is_none() && !vault_in_play && self.has_vault_loop() {
            return options
                .enumerate()
                .filter(|(_, c)| {
                    c.has_type("Artifact")
                        && !c.vault_piece()
                        && !matches!(c.name, "Black Lotus" | "Mana Crypt")
                        && c.printed_mana_value() > 0
                })
                .min_by_key(|(_, c)| c.printed_mana_value())
                .map(|(i, _)| i);
        }
        None
    }
}

impl Game<'_> {
    pub fn cast_sacrificing_artifact(
        &mut self,
        seat: Seat,
        source: CastFrom,
        artifact: u64,
    ) -> Result<(), &'static str> {
        self.commit_cast(
            seat,
            source,
            Target::None,
            CastCosts {
                sacrifice: Some((SacrificeKind::Artifact, artifact)),
                ..Default::default()
            },
            |_, _| {},
        )
    }
    pub fn tinker_completes_loop(&self, seat: Seat, source: CastFrom) -> bool {
        let p = self.player(seat);
        if seat != self.active
            || !self.main_with_priority()
            || !matches!(source, CastFrom::Hand(_))
            || !source
                .card(p)
                .is_some_and(|c| c.spell.contains(&Effect::SearchArtifactSacrificingArtifact))
        {
            return false;
        }
        let Some(pick) = p
            .tinker_pick(p.library.iter().rev())
            .and_then(|i| p.library.iter().rev().nth(i))
        else {
            return false;
        };
        pick.vault_piece()
            && self
                .payment_for_cast(
                    seat,
                    source,
                    Target::None,
                    CastCosts {
                        ai: true,
                        ..Default::default()
                    },
                )
                .is_ok_and(|plan| {
                    plan.iter()
                        .filter(|a| a.sacrifices)
                        .all(|a| !p.battlefield[a.index].card.vault_piece())
                })
    }
    pub(super) fn preferred_search_artifact(&self, seat: Seat) -> Option<usize> {
        let p = self.player(seat);
        p.tinker_pick(p.library.iter().rev()).or_else(|| {
            p.library
                .iter()
                .rev()
                .enumerate()
                .filter(|(_, c)| c.has_type("Artifact"))
                .max_by_key(|(_, c)| crate::state_evaluator::deploy_value(c))
                .map(|(i, _)| i)
        })
    }
    pub fn resolve_artifact_search(&mut self, depth: Option<usize>) -> Result<(), &'static str> {
        let Some(StackItem::Spell(s)) = self.stack.last() else {
            return Err("expected artifact search");
        };
        if !s
            .card
            .spell
            .contains(&Effect::SearchArtifactSacrificingArtifact)
        {
            return Err("expected artifact search");
        }
        if depth.is_some_and(|i| {
            !self
                .player(s.caster)
                .library
                .iter()
                .rev()
                .nth(i)
                .is_some_and(|c| c.has_type("Artifact"))
        }) {
            return Err("choose an artifact in the library");
        }
        self.resolve_top_choices(ResolutionChoice::Artifact(depth), None)
    }
}
