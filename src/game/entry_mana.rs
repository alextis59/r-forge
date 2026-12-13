use super::{Game, ResolutionChoice, Seat, StackItem, control::Visit};
use crate::mana::{Color, ManaOutput, PoolMana, RestrictedMana, SpendingRule};

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EntryMana {
    pub(crate) output: ManaOutput,
    pub(crate) spending: Option<SpendingRule>,
    pub(crate) life_loss: u16,
}

impl EntryMana {
    pub(super) fn allows_one_color(&self, color: Color) -> bool {
        matches!(
            self.output,
            ManaOutput::OneColor { .. } | ManaOutput::Combination { .. }
        ) && self.output.colors() & (1 << color as u8) != 0
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) struct SharedCreatureTypeMana {
    pub(super) controller: Seat,
    pub(super) entrant: Visit,
    pub(super) optional: bool,
}

impl Game<'_> {
    /// Choose the colors produced by the top triggered ability.
    pub fn resolve_entry_mana(&mut self, colors: &[Color]) -> Result<(), &'static str> {
        let Some(StackItem::Entry { trigger, .. }) = self.stack.last() else {
            return Err("expected a triggered mana effect");
        };
        let super::EntryAction::Mana(mana) = &trigger.action else {
            return Err("expected a triggered mana effect");
        };
        let units: Vec<_> = colors.iter().map(|&c| 1u8 << c as u8).collect();
        if !mana.output.permits(&units) {
            return Err("invalid mana production choice");
        }
        self.resolve_top_choices(ResolutionChoice::EntryMana(&units), None)
    }

    pub(super) fn resolve_entry_mana_effect(
        &mut self,
        controller: Seat,
        mana: &EntryMana,
        selection: ResolutionChoice,
    ) {
        if mana.life_loss > 0 {
            self.change_life_from_ability(controller, -i32::from(mana.life_loss), controller);
        }
        let player = self.player_mut(controller);
        let automatic;
        let units = match (&mana.output, selection) {
            (_, ResolutionChoice::EntryMana(units)) => units,
            (ManaOutput::Fixed(units), _) => units,
            (output, choice) => {
                let mask = if let ResolutionChoice::Color(color) = choice {
                    1 << color as u8
                } else {
                    (0..6)
                        .filter(|&color| output.colors() & (1 << color) != 0)
                        .max_by_key(|&color| {
                            let mask = 1 << color;
                            (
                                player
                                    .hand
                                    .iter()
                                    .filter(|c| !c.is_land() && c.colors & mask != 0)
                                    .count(),
                                std::cmp::Reverse(
                                    player
                                        .mana_pool
                                        .iter()
                                        .filter(|&&m| {
                                            m & !crate::mana::TREASURE_ORIGIN
                                                == PoolMana::from(mask)
                                        })
                                        .count(),
                                ),
                                std::cmp::Reverse(color),
                            )
                        })
                        .map_or(0, |color| 1 << color)
                };
                automatic = vec![mask; output.amount()];
                &automatic
            }
        };
        if let Some(rule) = mana.spending {
            player
                .restricted_mana_pool
                .extend(units.iter().map(|&unit| RestrictedMana {
                    mana: PoolMana::from(unit),
                    rule,
                    chosen_type: None,
                }));
        } else {
            player
                .mana_pool
                .extend(units.iter().copied().map(PoolMana::from));
        }
    }

    pub(super) fn resolve_shared_creature_type_mana(&mut self, trigger: SharedCreatureTypeMana) {
        let SharedCreatureTypeMana {
            controller,
            entrant,
            ..
        } = trigger;
        let entrant = entrant.last_known(self).or_else(|| {
            self.players
                .iter()
                .flat_map(|player| &player.phased)
                .map(|phased| &phased.body)
                .find(|body| Visit::of(body) == Some(entrant))
        });
        let Some(entrant) = entrant else {
            return;
        };
        let count = self
            .player(controller)
            .battlefield
            .iter()
            .filter(|body| {
                body.card.has_type("Creature")
                    && super::validity::shared_creature_type(&body.card, &entrant.card)
            })
            .count();
        self.player_mut(controller)
            .mana_pool
            .extend(std::iter::repeat_n(1 << Color::Colorless as u8, count));
    }
}
