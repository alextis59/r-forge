use super::{Card, Game, Seat, StackItem, control::Visit, counters::EntryOrigin};

#[derive(Debug, Eq, PartialEq)]
pub(crate) enum VisitAction<'a> {
    Sticker(super::stickers::Put),
    Effects(super::phase_trigger::Rule<'a>),
}

#[derive(Debug, Eq, PartialEq)]
pub struct Attraction<'a> {
    pub(crate) variants: [u8; 6],
    pub(crate) action: VisitAction<'a>,
}

impl Card<'_> {
    pub fn is_attraction_card(&self) -> bool {
        self.attraction.is_some() && !self.is_token
    }

    /// Apply the functional variant from a resolved Forge printing.
    pub fn set_attraction_variant(&mut self, variant: &str) -> Result<(), &'static str> {
        let Some(attraction) = self.attraction.as_deref() else {
            return Ok(());
        };
        if variant.is_empty() {
            return Ok(());
        }
        let index = variant_index(variant).ok_or("invalid Attraction variant")?;
        let lights = attraction.variants[index];
        if lights == 0 {
            return Err("unavailable Attraction variant");
        }
        self.attraction_lights = lights;
        Ok(())
    }

    pub fn attraction_lights(&self) -> impl Iterator<Item = u8> {
        let lights = self.attraction_lights;
        (2..=6).filter(move |&number| lights & (1 << number) != 0)
    }
}

pub(crate) fn variant_index(variant: &str) -> Option<usize> {
    if let [letter @ b'A'..=b'F'] = variant.as_bytes() {
        Some(usize::from(letter - b'A'))
    } else {
        None
    }
}

impl Game<'_> {
    pub(super) fn open_attractions(&mut self, seat: Seat, count: u16) {
        let deck = &mut self.player_mut(seat).attraction_deck;
        let start = deck.len().saturating_sub(usize::from(count));
        if start == deck.len() {
            return;
        }
        let cards = deck.drain(start..).rev().collect();
        self.priority_barrier("An Attraction was revealed");
        self.return_cards_together(seat, cards, EntryOrigin::AttractionDeck, false);
    }

    pub(super) fn roll_for_precombat_attractions(
        &mut self,
        ignore: Option<&super::dice::IgnoreChooser<'_>>,
    ) -> Result<bool, &'static str> {
        let mut rolled = false;
        for seat in self.turn_players() {
            if self
                .player(seat)
                .battlefield
                .iter()
                .any(|body| body.card.attraction.is_some() && body.card.has_type("Attraction"))
            {
                self.roll_to_visit_attractions(seat, ignore)?;
                rolled = true;
            }
        }
        Ok(rolled)
    }

    pub(super) fn roll_to_visit_attractions(
        &mut self,
        seat: Seat,
        ignore: Option<&super::dice::IgnoreChooser<'_>>,
    ) -> Result<(), &'static str> {
        let result = self.roll_d6(seat, true, ignore)?;
        self.queue_attraction_visits(seat, result);
        Ok(())
    }

    pub(super) fn queue_attraction_visits(&mut self, seat: Seat, result: i32) {
        if !(2..=6).contains(&result) {
            return;
        }
        let player = &self.players[seat as usize];
        let triggers = player.battlefield.iter().filter_map(|body| {
            let attraction = body.card.attraction.as_deref()?;
            if body.card.face_down
                || body.card.intrinsic_abilities_removed
                || !body.card.has_type("Attraction")
                || body.card.attraction_lights & (1 << result) == 0
            {
                return None;
            }
            match &attraction.action {
                VisitAction::Sticker(put) => Some(StackItem::TicketSticker(
                    seat,
                    Visit::of(body)?,
                    super::stickers::Entry {
                        tickets: 0,
                        put: *put,
                        max_tickets_from_x: false,
                        follow_up: super::stickers::FollowUp::None,
                        optional_trigger: false,
                    },
                )),
                VisitAction::Effects(rule) => rule.trigger_for(seat, self.active, body),
            }
        });
        self.pending_triggers[seat as usize].extend(triggers);
    }
}
