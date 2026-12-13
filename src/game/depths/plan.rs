use super::{Action, Game, InPlay, Outcome, PermanentRef, Seat};
use crate::game::Player;

#[derive(Clone, Copy, Default, Debug, Eq, PartialEq)]
pub enum Piece {
    #[default]
    Other,
    Depths,
    Stage,
    CounterWiper,
    LandTutor,
}
impl Piece {
    pub fn read(name: &str, types: &str, script: &str) -> Self {
        use crate::ability::field;
        match name {
            "Dark Depths" => return Self::Depths,
            "Thespian's Stage" => return Self::Stage,
            "Vampire Hexmage" => return Self::CounterWiper,
            _ => (),
        }
        if types.split_whitespace().any(|t| t == "Land") {
            return Self::Other;
        }
        let spell = types
            .split_whitespace()
            .any(|t| matches!(t, "Instant" | "Sorcery"));
        for a in script
            .lines()
            .take_while(|l| *l != "ALTERNATE")
            .filter_map(|l| l.strip_prefix("A:"))
        {
            if field(a, "AB").or_else(|| field(a, "SP")) == Some("RemoveCounter")
                && field(a, "CounterNum") == Some("All")
                && field(a, "CounterType") == Some("All")
            {
                return Self::CounterWiper;
            }
            if spell
                && field(a, "SP") == Some("ChangeZone")
                && field(a, "Origin") == Some("Library")
                && field(a, "Destination") == Some("Battlefield")
                && field(a, "ChangeType").is_some_and(|v| v.contains("Land"))
                && field(a, "Cost").is_some_and(|v| v.contains("Sac<"))
            {
                return Self::LandTutor;
            }
        }
        Self::Other
    }
    fn takes_off_ice(self) -> bool {
        matches!(self, Self::CounterWiper | Self::Stage)
    }
}

impl Player<'_> {
    fn has_lage(&self) -> bool {
        self.battlefield.iter().any(|b| b.card.name == "Marit Lage")
    }
    fn icy_depths(&self) -> Option<&InPlay<'_>> {
        self.battlefield
            .iter()
            .find(|b| b.card.name == "Dark Depths" && b.ice_counters > 0)
    }
    fn has_counter_answer(&self) -> bool {
        self.hand
            .iter()
            .chain(self.battlefield.iter().map(|b| &b.card))
            .any(|c| c.opening.depths_piece.takes_off_ice())
    }
    fn independent_depths_source(&self, b: &InPlay) -> bool {
        b.card.is_land()
            && b.card.name != "Thespian's Stage"
            && (b.card.mana_abilities().next().is_some()
                || b.card.dynamic_mana.is_some()
                || !b.card.mana_filters.is_empty())
    }
    pub fn depths_progress(&self) -> i32 {
        if !self.deck_plan.dark_depths || self.has_lage() {
            return 0;
        }
        let board = |piece| {
            self.battlefield
                .iter()
                .any(|b| b.card.opening.depths_piece == piece)
        };
        let hand = |piece| self.hand.iter().any(|c| c.opening.depths_piece == piece);
        let wiper = board(Piece::CounterWiper);
        let stage = board(Piece::Stage);
        let answer = wiper || stage || hand(Piece::CounterWiper) || hand(Piece::Stage);
        if self.icy_depths().is_some() {
            let mana = self
                .battlefield
                .iter()
                .filter(|b| self.independent_depths_source(b))
                .count();
            if wiper {
                300
            } else if stage && mana >= 2 {
                280
            } else if hand(Piece::CounterWiper) && mana >= 2 {
                220
            } else if stage || hand(Piece::Stage) {
                120
            } else {
                40
            }
        } else if hand(Piece::Depths) {
            if answer { 90 } else { 30 }
        } else if hand(Piece::LandTutor) && self.library.iter().any(|c| c.name == "Dark Depths") {
            if answer { 110 } else { 50 }
        } else if wiper {
            25
        } else {
            0
        }
    }
    pub fn depths_land_drop(&self, playable: &[usize]) -> Option<usize> {
        if !self.deck_plan.dark_depths
            || playable.len() < 2
            || self.has_lage()
            || self
                .battlefield
                .iter()
                .filter(|b| self.independent_depths_source(b))
                .count()
                < 2
        {
            return None;
        }
        let wanted = if self.icy_depths().is_none() && self.has_counter_answer() {
            Piece::Depths
        } else if self.icy_depths().is_some()
            && !self
                .battlefield
                .iter()
                .any(|b| b.card.name == "Thespian's Stage")
        {
            Piece::Stage
        } else {
            return None;
        };
        playable.iter().copied().find(|&i| {
            self.hand
                .get(i)
                .is_some_and(|c| c.opening.depths_piece == wanted)
        })
    }
    pub fn depths_search_land(&self) -> Option<&'static str> {
        if !self.deck_plan.dark_depths || self.has_lage() {
            return None;
        }
        if self.icy_depths().is_none() && !self.hand.iter().any(|c| c.name == "Dark Depths") {
            Some("Dark Depths")
        } else if self.icy_depths().is_some() && !self.has_counter_answer() {
            Some("Thespian's Stage")
        } else {
            None
        }
    }
    pub fn hold_land_tutor(&self) -> bool {
        if !self.deck_plan.dark_depths
            || self.icy_depths().is_some()
            || self.has_lage()
            || self.hand.iter().any(|c| c.name == "Dark Depths")
            || !self.library.iter().any(|c| c.name == "Dark Depths")
        {
            return false;
        }
        let wiper_out = self
            .battlefield
            .iter()
            .any(|b| b.card.opening.depths_piece == Piece::CounterWiper);
        let needed = if wiper_out { 1 } else { 3 };
        !self.has_counter_answer()
            || self
                .battlefield
                .iter()
                .filter(|b| !b.tapped && self.independent_depths_source(b))
                .count()
                < needed
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ruling {
    Skip,
    NoOpinion,
    Play(Action),
}
impl Game<'_> {
    pub fn depths_ruling(&self, source: PermanentRef) -> Ruling {
        let p = self.player(source.controller);
        if !p.deck_plan.dark_depths || p.has_lage() {
            return Ruling::NoOpinion;
        }
        let (Some(host), Some(depths)) = (self.permanent_by_ref(source), p.icy_depths()) else {
            return Ruling::NoOpinion;
        };
        let target = PermanentRef {
            id: depths.id,
            ..source
        };
        let action = match host.card.opening.depths_piece {
            Piece::Depths if host.card.remove_ice_cost.is_some() && p.has_counter_answer() => {
                return Ruling::Skip;
            }
            Piece::Stage => Action::CopyLand(target),
            Piece::CounterWiper => Action::Wipe(target),
            _ => return Ruling::NoOpinion,
        };
        if self.counter_land_payment(source, action).is_some() {
            Ruling::Play(action)
        } else {
            Ruling::NoOpinion
        }
    }
    pub(crate) fn play_depths_abilities(
        &mut self,
        seat: Seat,
        limit: usize,
        spend_spare_mana: bool,
    ) -> Result<(), &'static str> {
        for _ in 0..limit {
            let p = self.player(seat);
            if self.outcome != Outcome::InProgress
                || p.icy_depths().is_none()
                || crate::ai_timeout::check().is_err()
            {
                break;
            }
            let mut single = None;
            let mut combo = None;
            for b in &p.battlefield {
                let source = PermanentRef {
                    controller: seat,
                    id: b.id,
                };
                match self.depths_ruling(source) {
                    Ruling::Play(action) => {
                        combo = Some((source, action));
                        break;
                    }
                    Ruling::NoOpinion
                        if spend_spare_mana
                            && b.ice_counters > 0
                            && b.card.remove_ice_cost.is_some_and(|cost| cost > 0)
                            && self
                                .counter_land_payment(source, Action::RemoveIce)
                                .is_some() =>
                    {
                        single = Some((source, Action::RemoveIce));
                    }
                    _ => (),
                }
            }
            let Some((source, action)) = combo.or(single) else {
                break;
            };
            self.activate_permanent_ability(source, action)?;
            self.resolve_with_responses()?;
        }
        Ok(())
    }
}
