//! Modular grants counters on entry and uses the dying object's last known counters.
use super::{Card, Game, InPlay, Seat, StackItem, control::Visit, depths::PermanentRef};
use crate::mana::SpentMana;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Amount {
    Fixed(u16),
    Sunburst,
}

impl std::str::FromStr for Amount {
    type Err = &'static str;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "Sunburst" => Ok(Self::Sunburst),
            n => n
                .parse()
                .map(Self::Fixed)
                .map_err(|_| "invalid modular amount"),
        }
    }
}

impl Amount {
    pub(super) fn counters(self, paid: SpentMana) -> u16 {
        match self {
            Self::Fixed(n) => n,
            Self::Sunburst => paid.color_count(),
        }
    }
}

impl Card<'_> {
    pub fn modular_instances(&self) -> usize {
        self.modular.len()
    }
}

impl Game<'_> {
    /// Edit an intrinsic keyword on the object beneath continuous layers.
    pub fn set_intrinsic_modular(
        &mut self,
        target: PermanentRef,
        amount: Amount,
        enabled: bool,
    ) -> Result<(), &'static str> {
        self.edit_intrinsic_traits(target, |traits| {
            let modular = traits.modular;
            if enabled && !modular.contains(&amount) {
                *modular = modular.iter().copied().chain([amount]).collect();
            } else if !enabled && modular.contains(&amount) {
                *modular = modular
                    .iter()
                    .copied()
                    .filter(|&value| value != amount)
                    .collect();
            }
        })
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Trigger {
    controller: Seat,
    colors: u8,
    counters: u16,
    pub(super) target: Option<Visit>,
    accept: Option<bool>,
}

impl Trigger {
    pub(super) fn from_dying(controller: Seat, body: &InPlay) -> Self {
        Self {
            controller,
            colors: body.card.colors,
            counters: body.plus_one_counters,
            target: None,
            accept: None,
        }
    }

    fn legal(self, owner: Seat, body: &InPlay) -> bool {
        body.card.has_type("Artifact") && body.targetable_from(self.controller, owner, self.colors)
    }

    pub(super) fn announce(&mut self, game: &Game) -> bool {
        for owner in [self.controller, self.controller.opponent()] {
            if let Some(target) = game
                .player(owner)
                .battlefield
                .iter()
                .filter(|b| self.legal(owner, b))
                .max_by_key(|b| crate::state_evaluator::creature(b))
                .and_then(Visit::of)
            {
                self.target = Some(target);
                return true;
            }
        }
        false
    }

    pub(super) fn resolve(self, game: &mut Game) {
        if let Some(target) = self.target.and_then(|v| v.find(game))
            && self.accept.unwrap_or(target.controller == self.controller)
            && game
                .permanent_by_ref(target)
                .is_some_and(|b| self.legal(target.controller, b))
        {
            game.put_plus_counters(self.controller, target.controller, target.id, self.counters);
        }
    }
}

impl Game<'_> {
    pub fn choose_modular_target(&mut self, target: PermanentRef) -> Result<(), &'static str> {
        let Some(StackItem::Modular(trigger)) = self.stack.announced() else {
            return Err("expected a modular trigger");
        };
        let visit = self
            .permanent_by_ref(target)
            .filter(|b| trigger.legal(target.controller, b))
            .and_then(Visit::of)
            .ok_or("expected a targetable artifact creature")?;
        self.stack.revise_targets(|item| {
            let StackItem::Modular(pending) = item else {
                unreachable!()
            };
            pending.target = Some(visit);
        });
        Ok(())
    }

    pub fn resolve_modular(&mut self, put_counters: bool) -> Result<(), &'static str> {
        let Some(StackItem::Modular(pending)) = self.stack.last_mut() else {
            return Err("expected a modular trigger");
        };
        pending.accept = Some(put_counters);
        self.resolve_top()
    }
}
