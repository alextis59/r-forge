//! Additional triggers that depend on the permanent with the ability.
use super::{Game, InPlay, Seat, player_effect::PlayerEffect};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Rule<'a> {
    pub valid: &'a str,
    pub enduring_story: bool,
}

#[derive(Clone, Copy)]
struct Active<'a> {
    owner: Seat,
    id: u64,
    chosen: Option<&'static str>,
    rule: Rule<'a>,
}

impl Active<'_> {
    fn matches(self, controller: Seat, source: &InPlay) -> bool {
        self.rule.valid.split(',').any(|clause| {
            let (kind, qualifiers) = clause.split_once('.').unwrap_or((clause, ""));
            (matches!(kind, "Card" | "Permanent") || source.card.has_type(kind))
                && qualifiers
                    .split('+')
                    .filter(|q| !q.is_empty())
                    .all(|q| match q {
                        "YouCtrl" => controller == self.owner,
                        "YouDontOwn" => source.card.owner.unwrap_or(controller) != self.owner,
                        "Other" => (controller, source.id) != (self.owner, self.id),
                        "ChosenType" => self.chosen.is_some_and(|ty| source.card.has_type(ty)),
                        "Legendary" => source.card.legendary,
                        "Colorless" => source.card.colors == 0,
                        q if let Some(max) =
                            q.strip_prefix("powerLE").and_then(|n| n.parse().ok()) =>
                        {
                            source
                                .power_toughness()
                                .is_some_and(|(power, _)| power <= max)
                        }
                        ty => source.card.has_type(ty),
                    })
        })
    }
}

/// A snapshot taken when the event happens, including the last battlefield for deaths.
#[derive(Default)]
pub(crate) struct Sources<'a>(Vec<Active<'a>>);

impl Sources<'_> {
    pub(crate) fn count(&self, controller: Seat, source: &InPlay) -> usize {
        1 + self
            .0
            .iter()
            .filter(|rule| rule.matches(controller, source))
            .count()
    }
}

impl<'a> Game<'a> {
    pub(crate) fn source_trigger_modifiers(&self, departing: &[(Seat, InPlay<'a>)]) -> Sources<'a> {
        let mut active = Vec::new();
        for &seat in self.seats() {
            let player = self.player(seat);
            if !player.seen_source_trigger_rule {
                continue;
            }
            let story = player.has_effect(PlayerEffect::EnduringStory);
            for body in player.battlefield.iter().chain(
                departing
                    .iter()
                    .filter(|(controller, _)| *controller == seat)
                    .map(|(_, b)| b),
            ) {
                active.extend(
                    body.card
                        .source_trigger_rules
                        .iter()
                        .filter(|rule| !rule.enduring_story || story)
                        .map(|&rule| Active {
                            owner: seat,
                            id: body.id,
                            chosen: body.chosen_creature_type(),
                            rule,
                        }),
                );
            }
        }
        Sources(active)
    }
}
