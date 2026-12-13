//! Attachment transfers where the items are known or chosen at resolution.
use super::{
    Game, InPlay, ResolutionChoice, Seat, StackItem, Target, aura::Subject, control::Visit,
    depths::PermanentRef, validity::battlefield_matches_in_game,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Items<'a> {
    Source,
    All(&'a str),
    Choose(&'a str),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum RecipientRule<'a> {
    Source,
    Entrant,
    Targeted { permanent: &'a str, player: bool },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Rule<'a> {
    pub(crate) items: Items<'a>,
    pub(crate) recipient: RecipientRule<'a>,
    pub(crate) optional: bool,
}

#[derive(Clone, Copy, Debug)]
pub enum Choice<'a> {
    Decline,
    Accept,
    Select(&'a [PermanentRef]),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Recipient {
    Permanent(Visit),
    Player(Seat),
}

impl Recipient {
    fn find(self, game: &Game) -> Option<Target> {
        match self {
            Self::Permanent(visit) => visit.find(game).map(PermanentRef::target),
            Self::Player(seat) => (game.player_result(seat) == Some(super::PlayerResult::Playing))
                .then_some(Target::Player(seat)),
        }
    }
}

#[derive(Clone, Debug)]
pub(super) struct Pending<'a> {
    controller: Seat,
    source: Visit,
    colors: u8,
    rule: Rule<'a>,
    recipient: Option<Recipient>,
}

impl<'a> Pending<'a> {
    pub(super) fn entry(
        controller: Seat,
        host: &InPlay,
        entrant: &InPlay,
        rule: Rule<'a>,
    ) -> Option<Self> {
        let visit = Visit::of(host)?;
        let recipient = match rule.recipient {
            RecipientRule::Source => Recipient::Permanent(visit),
            RecipientRule::Entrant => Recipient::Permanent(Visit::of(entrant)?),
            RecipientRule::Targeted { .. } => return None,
        };
        Some(Self {
            controller,
            source: visit,
            colors: host.card.colors,
            rule,
            recipient: Some(recipient),
        })
    }

    pub(super) fn combat(controller: Seat, host: &InPlay, rule: Rule<'a>) -> Option<Self> {
        Some(Self {
            controller,
            source: Visit::of(host)?,
            colors: host.card.colors,
            rule,
            recipient: None,
        })
    }

    fn targeted(&self) -> bool {
        matches!(self.rule.recipient, RecipientRule::Targeted { .. })
    }

    pub(super) fn targets(&self, visit: Visit) -> bool {
        self.targeted() && self.recipient == Some(Recipient::Permanent(visit))
    }

    fn legal_recipient(&self, game: &Game, target: Target) -> Option<Recipient> {
        let RecipientRule::Targeted { permanent, player } = self.rule.recipient else {
            return None;
        };
        match target {
            Target::Player(seat) => (player
                && game.player_result(seat) == Some(super::PlayerResult::Playing)
                && !game.player(seat).protected_until_next_turn)
                .then_some(Recipient::Player(seat)),
            Target::Creature { controller, id } => {
                if game.player_result(controller) != Some(super::PlayerResult::Playing) {
                    return None;
                }
                let body = game.permanent_by_ref(PermanentRef { controller, id })?;
                let targeter = if game.allied(self.controller, controller) {
                    controller
                } else {
                    self.controller
                };
                (battlefield_matches_in_game(
                    game,
                    body,
                    permanent,
                    controller,
                    self.controller,
                    Some(self.source),
                ) && body.permanent_targetable_from(
                    targeter,
                    controller,
                    self.source.source_colors(game, self.colors),
                ))
                .then(|| Visit::of(body).map(Recipient::Permanent))
                .flatten()
            }
            _ => None,
        }
    }

    fn items(&self, game: &Game, recipient: Target) -> Vec<PermanentRef> {
        let valid = match self.rule.items {
            Items::Source => {
                return self
                    .source
                    .find(game)
                    .filter(|&item| game.can_transfer_attachment(item, recipient))
                    .into_iter()
                    .collect();
            }
            Items::All(valid) | Items::Choose(valid) => valid,
        };
        game.turn_order()
            .flat_map(|seat| {
                game.player(seat)
                    .battlefield
                    .iter()
                    .filter_map(move |body| {
                        let item = PermanentRef {
                            controller: seat,
                            id: body.id,
                        };
                        (battlefield_matches_in_game(
                            game,
                            body,
                            valid,
                            seat,
                            self.controller,
                            Some(self.source),
                        ) && game.can_transfer_attachment(item, recipient))
                        .then_some(item)
                    })
            })
            .collect()
    }

    fn helps(&self, game: &Game, item: PermanentRef, recipient: Target) -> bool {
        let body = game.permanent_by_ref(item).expect("legal attachment");
        let (seat, current) = match recipient {
            Target::Player(seat) => (seat, body.enchanted_player == Some(seat)),
            Target::Creature { controller, id } => {
                let destination = Some(PermanentRef { controller, id });
                (
                    controller,
                    body.enchanted == destination
                        || body.equipment_target(item.controller) == destination,
                )
            }
            _ => return false,
        };
        let beneficial = body.card.aura.as_deref().is_none_or(|aura| aura.beneficial);
        !current && game.allied(self.controller, seat) == beneficial
    }

    pub(super) fn announce(&mut self, game: &Game) -> bool {
        if !self.targeted() {
            return true;
        }
        let destinations = game.playing_seats().flat_map(|seat| {
            game.player(seat)
                .battlefield
                .iter()
                .map(move |body| Target::Creature {
                    controller: seat,
                    id: body.id,
                })
                .chain(std::iter::once(Target::Player(seat)))
        });
        self.recipient = destinations
            .filter_map(|target| {
                let recipient = self.legal_recipient(game, target)?;
                let gain = self
                    .items(game, target)
                    .into_iter()
                    .filter(|&item| self.helps(game, item, target))
                    .count();
                let attacker = match target {
                    Target::Creature { controller, id } => game
                        .permanent_by_ref(PermanentRef { controller, id })
                        .filter(|b| {
                            controller == self.controller && !b.tapped && !b.attack_forbidden()
                        })
                        .and_then(InPlay::power_toughness)
                        .unwrap_or_default(),
                    _ => (0, 0),
                };
                Some(((gain, attacker), recipient))
            })
            .max_by_key(|(score, _)| *score)
            .map(|(_, recipient)| recipient);
        self.recipient.is_some()
    }

    fn destination(&self, game: &Game) -> Option<Target> {
        let target = self.recipient?.find(game)?;
        (!self.targeted() || self.legal_recipient(game, target).is_some()).then_some(target)
    }
}

impl Game<'_> {
    fn can_transfer_attachment(&self, item: PermanentRef, target: Target) -> bool {
        let Some(body) = self.permanent_by_ref(item) else {
            return false;
        };
        let ordinary_aura = body.card.aura.as_deref().filter(|_| {
            !body.is_equipment()
                && !body.card.has_type("Fortification")
                && body.power_toughness().is_none()
        });
        match (target, ordinary_aura) {
            (Target::Creature { controller, id }, Some(aura))
                if aura.subject != Subject::GraveyardCreature =>
            {
                let recipient = PermanentRef { controller, id };
                item != recipient
                    && self.permanent_by_ref(recipient).is_some_and(|b| {
                        b.can_be_enchanted(item.controller, controller, &body.card, false)
                    })
            }
            (Target::Creature { controller, id }, None) => {
                self.gear_can_attach(item, PermanentRef { controller, id })
            }
            (Target::Player(player), Some(aura)) => {
                aura.subject == Subject::Player
                    && self.player_result(player) == Some(super::PlayerResult::Playing)
                    && !self.player(player).protected_until_next_turn
            }
            _ => false,
        }
    }

    fn transfer_attachment(&mut self, item: PermanentRef, target: Target) {
        let body = self
            .player_mut(item.controller)
            .battlefield
            .iter_mut()
            .find(|body| body.id == item.id)
            .expect("legal attachment");
        match target {
            Target::Creature { controller, id } => {
                let recipient = PermanentRef { controller, id };
                if body.card.aura.is_some() && body.enchanted != Some(recipient) {
                    body.effect_timestamp = 0;
                }
                body.enchanted_player = None;
                body.attach_equipment(item.controller, recipient);
            }
            Target::Player(seat) => {
                if body.enchanted_player != Some(seat) {
                    body.effect_timestamp = 0;
                }
                body.enchanted_player = Some(seat);
            }
            _ => unreachable!("attachment recipient"),
        }
    }

    pub fn attachment_transfer_target(&self) -> Option<Target> {
        let StackItem::AttachmentTransfer(pending) = self.stack.announced()? else {
            return None;
        };
        if pending.targeted() {
            pending.recipient?.find(self)
        } else {
            None
        }
    }

    pub fn choose_attachment_transfer_target(
        &mut self,
        target: Target,
    ) -> Result<(), &'static str> {
        let Some(StackItem::AttachmentTransfer(pending)) = self.stack.announced() else {
            return Err("expected an attachment transfer trigger");
        };
        let recipient = pending
            .legal_recipient(self, target)
            .ok_or("illegal attachment transfer target")?;
        self.stack.revise_targets(|item| {
            let StackItem::AttachmentTransfer(pending) = item else {
                unreachable!()
            };
            pending.recipient = Some(recipient);
        });
        Ok(())
    }

    pub fn attachment_transfer_options(&self) -> Option<Vec<PermanentRef>> {
        let StackItem::AttachmentTransfer(pending) = self.stack.last()? else {
            return None;
        };
        Some(
            pending
                .destination(self)
                .map_or_else(Vec::new, |target| pending.items(self, target)),
        )
    }

    pub fn resolve_attachment_transfer(&mut self, choice: Choice<'_>) -> Result<(), &'static str> {
        let Some(StackItem::AttachmentTransfer(pending)) = self.stack.last() else {
            return Err("expected an attachment transfer trigger");
        };
        match choice {
            Choice::Decline if !pending.rule.optional => {
                return Err("mandatory attachment transfer");
            }
            Choice::Select(items) => {
                let legal = self.attachment_transfer_options().unwrap();
                if !matches!(pending.rule.items, Items::Choose(_))
                    || items
                        .iter()
                        .enumerate()
                        .any(|(i, item)| !legal.contains(item) || items[..i].contains(item))
                {
                    return Err("illegal attachment selection");
                }
            }
            _ => {}
        }
        self.resolve_top_choices(ResolutionChoice::AttachmentTransfer(choice), None)
    }

    pub(super) fn perform_attachment_transfer(
        &mut self,
        pending: Pending<'_>,
        choice: ResolutionChoice,
    ) {
        let Some(recipient) = pending.destination(self) else {
            return;
        };
        let items = pending.items(self, recipient);
        let selected = match choice {
            ResolutionChoice::AttachmentTransfer(Choice::Decline) => return,
            ResolutionChoice::AttachmentTransfer(Choice::Select(chosen)) => chosen.to_vec(),
            ResolutionChoice::AttachmentTransfer(Choice::Accept)
                if !matches!(pending.rule.items, Items::Choose(_)) =>
            {
                items
            }
            _ if pending.rule.optional || matches!(pending.rule.items, Items::Choose(_)) => items
                .into_iter()
                .filter(|&item| pending.helps(self, item, recipient))
                .collect(),
            _ => items,
        };
        for item in selected {
            self.transfer_attachment(item, recipient);
        }
    }
}
