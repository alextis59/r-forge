//! Triggered abilities on a permanent that becomes the target of a spell or ability.
use super::{
    Destination, Game, ResolutionChoice, Seat, StackItem, Target, control::Visit,
    damage::DamageSource, depths::PermanentRef,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Cause {
    Any,
    Spell,
    ControllerSpell,
    ControllerCast,
    OpponentSpell,
    AuraSpell,
    OpponentSpellOrAbility,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Effect {
    Damage(u16),
    Counters(u16),
    Draw { count: u16, optional: bool },
    Sacrifice,
    Move(Destination),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Rule {
    pub(crate) cause: Cause,
    pub(crate) effect: Effect,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct Source {
    pub permanent: PermanentRef,
    pub visit: Visit,
    pub damage: DamageSource,
    pub rule: Rule,
    pub opponents: u8,
    pub copies: usize,
}

impl Source {
    pub(super) fn observes(self, actor: Seat, item: &StackItem) -> bool {
        let is_spell = matches!(item, StackItem::Spell(_));
        let opponent = self.opponents & (1 << actor as u8) != 0;
        let caused_by = match self.rule.cause {
            Cause::Any => true,
            Cause::Spell => is_spell,
            Cause::ControllerSpell => is_spell && actor == self.permanent.controller,
            Cause::ControllerCast => {
                matches!(item, StackItem::Spell(spell) if !spell.copied)
                    && actor == self.permanent.controller
            }
            Cause::OpponentSpell => is_spell && opponent,
            Cause::AuraSpell => matches!(item, StackItem::Spell(s) if s.card.has_type("Aura")),
            Cause::OpponentSpellOrAbility => opponent,
        };
        caused_by && item.targets_permanent(self.permanent, self.visit, actor)
    }

    pub(super) fn prepare(self, subject: Target, actor: Seat) -> Pending {
        Pending {
            subject,
            actor,
            controller: self.permanent.controller,
            visit: self.visit,
            effect: self.rule.effect,
            damage: self.damage,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Pending {
    pub subject: Target,
    actor: Seat,
    controller: Seat,
    visit: Visit,
    effect: Effect,
    pub(super) damage: DamageSource,
}

impl Pending {
    pub(super) fn deals_damage(self) -> bool {
        matches!(self.effect, Effect::Damage(_))
    }
}

impl Game<'_> {
    pub fn resolve_optional_target_draw(&mut self, draw: bool) -> Result<(), &'static str> {
        if !matches!(
            self.stack.last(),
            Some(StackItem::TargetTrigger(Pending {
                effect: Effect::Draw { optional: true, .. },
                ..
            }))
        ) {
            return Err("expected an optional draw triggered by targeting");
        }
        self.resolve_top_choices(ResolutionChoice::TargetDraw(draw), None)
    }

    pub(super) fn resolve_target_trigger(&mut self, trigger: Pending, choice: ResolutionChoice) {
        match trigger.effect {
            Effect::Counters(count) => {
                if let Some(host) = trigger.visit.find(self) {
                    self.put_plus_counters(trigger.controller, host.controller, host.id, count);
                }
            }
            Effect::Damage(amount) => {
                if self.player_result(trigger.actor) == Some(super::PlayerResult::Playing) {
                    self.deal_damage(Target::Player(trigger.actor), amount, true, trigger.damage);
                }
            }
            Effect::Draw { count, optional } => {
                let accept = match choice {
                    ResolutionChoice::TargetDraw(draw) => draw,
                    _ => self.wants_combat_draw(
                        trigger.controller,
                        super::ninjutsu::Hit::Draw { count, optional },
                    ),
                };
                if !optional || accept {
                    self.draw_cards(trigger.controller, count);
                }
            }
            Effect::Sacrifice => {
                if let Some(host) = trigger
                    .visit
                    .find(self)
                    .filter(|r| r.controller == trigger.controller)
                {
                    self.sacrifice_permanent_id(host.controller, host.id);
                }
            }
            Effect::Move(destination) => {
                if let Some(host) = trigger.visit.find(self) {
                    self.remove_target(host.target(), destination);
                }
            }
        }
    }
}
