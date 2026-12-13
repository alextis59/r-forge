use super::ability_loss::TemporaryKeyword;
use super::cast_restriction::ChoiceKind;
use super::{Card, Effect, Game, GraveyardReturn, InPlay, ResolutionChoice, Seat, StackItem};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Rule {
    pub(crate) policy: ChoiceKind,
    pub(crate) action: Action,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Action {
    Draw,
    Destroy(Selection),
    Pump {
        selection: Selection,
        power: i32,
        toughness: i32,
        indestructible: bool,
    },
    Return,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct Selection {
    pub(crate) negated: bool,
    pub(crate) controlled: bool,
}

impl Selection {
    fn matches(self, body: &InPlay, ty: &str) -> bool {
        body.card.has_type("Creature") && self.negated != body.card.has_type(ty)
    }
}

impl Rule {
    pub(super) fn resolve(self, game: &mut Game, caster: Seat, choice: ResolutionChoice) {
        let ty = match choice {
            ResolutionChoice::CreatureType(ty) => ty,
            _ => game.choose_creature_type(caster, self.policy),
        };
        match self.action {
            Action::Draw => {
                let count = game
                    .player(caster)
                    .battlefield
                    .iter()
                    .filter(|body| body.card.has_type(ty))
                    .count();
                game.draw_cards(caster, count.try_into().unwrap_or(u16::MAX));
            }
            Action::Destroy(selection) => game.move_permanents_to_graveyard(|body, events| {
                selection.matches(body, ty) && body.would_be_destroyed(true, events)
            }),
            Action::Pump {
                selection,
                power,
                toughness,
                indestructible,
            } => {
                let stamp = game.next_effect_timestamp();
                for &seat in game.seats() {
                    if selection.controlled && seat != caster {
                        continue;
                    }
                    for body in &mut game.player_mut(seat).battlefield {
                        if selection.matches(body, ty) {
                            body.until_end_power = body.until_end_power.saturating_add(power);
                            body.until_end_toughness =
                                body.until_end_toughness.saturating_add(toughness);
                            if indestructible {
                                body.grant_until_cleanup(TemporaryKeyword::Indestructible, stamp);
                            }
                        }
                    }
                }
            }
            Action::Return => game.return_matching_from_graveyards(
                caster,
                GraveyardReturn {
                    filter: "Creature.YouOwn",
                    gain_control: false,
                    tapped: false,
                },
                |card| card.has_type(ty),
            ),
        }
    }
}

impl Game<'_> {
    pub(crate) fn accepts_ai_creature_type_spell(&self, caster: Seat, card: &Card) -> bool {
        card.spell.iter().all(|effect| match effect {
            Effect::ChooseCreatureType(rule) => match rule.policy {
                ChoiceKind::ControllerBattlefieldCreatureType => {
                    self.has_battlefield_creature_type(std::iter::once(caster))
                }
                ChoiceKind::OpponentBattlefieldCreatureType => {
                    self.has_battlefield_creature_type(self.opponents(caster))
                }
                _ => true,
            },
            _ => true,
        })
    }

    pub fn resolve_top_choosing_creature_type(&mut self, choice: &str) -> Result<(), &'static str> {
        let ty =
            super::animation::canonical_creature_type(choice).ok_or("unknown creature type")?;
        if !matches!(self.stack.last(), Some(StackItem::Spell(spell)) if spell.card.spell.iter().any(|effect| matches!(effect, Effect::ChooseCreatureType(_))))
        {
            return Err("expected a spell that chooses a creature type");
        }
        self.resolve_top_choices(ResolutionChoice::CreatureType(ty), None)
    }
}
