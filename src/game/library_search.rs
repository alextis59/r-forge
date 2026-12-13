//! Search permissions and zone changes for cards found during a library search.
use super::{Card, Destination, Game, Seat, card_identity::CardId, player_effect::PlayerEffect};

#[derive(Clone, Copy)]
struct Agent<'a> {
    controller: Seat,
    source: (&'a str, CardId),
    permanent: u64,
    edition: &'a str,
}

impl<'a> Game<'a> {
    fn search_agent(&self, searching: Seat) -> Option<Agent<'a>> {
        self.opponents(searching)
            .flat_map(|controller| {
                self.player(controller)
                    .battlefield
                    .iter()
                    .filter(|b| {
                        b.card.controls_opposing_searches && !b.card.intrinsic_abilities_removed
                    })
                    .map(move |body| (controller, body))
            })
            .max_by_key(|(_, body)| body.effect_timestamp)
            .and_then(|(controller, body)| {
                Some(Agent {
                    controller,
                    source: (body.card.name, body.card.game_id?),
                    permanent: body.id,
                    edition: body.card.edition,
                })
            })
    }

    /// The player who makes choices while the library owner searches their own library.
    pub fn library_search_controller(&self, owner: Seat) -> Seat {
        self.search_agent(owner)
            .map_or(owner, |agent| agent.controller)
    }

    fn exile_search_result(&mut self, agent: Agent<'a>, owner: Seat, mut card: Card<'a>) {
        self.priority_barrier("Information revealed");
        card.owner.get_or_insert(owner);
        card.exiled_by = Some((agent.controller, agent.permanent));
        let exile_id = self.player(owner).next_exile;
        self.move_card(owner, card, Destination::Exile);
        let Some(card) = self
            .player_mut(owner)
            .exile
            .last_mut()
            .filter(|c| c.exile_id == Some(exile_id))
        else {
            return;
        };
        card.exile_cast_by = Some(agent.controller);
        self.player_mut(agent.controller).has_granted_exile = true;
        self.add_source_effect(
            agent.controller,
            PlayerEffect::PlaySearchResult { owner, exile_id },
            Some(agent.source),
            agent.edition,
        );
    }

    pub(super) fn move_search_result(
        &mut self,
        owner: Seat,
        card: Card<'a>,
        destination: Destination,
    ) {
        if let Some(card) = self.divert_search_result(owner, card) {
            self.move_card(owner, card, destination);
        }
    }

    pub(super) fn divert_search_result(&mut self, owner: Seat, card: Card<'a>) -> Option<Card<'a>> {
        if let Some(agent) = self.search_agent(owner) {
            self.exile_search_result(agent, owner, card);
            None
        } else {
            Some(card)
        }
    }

    pub(super) fn divert_search_results(&mut self, owner: Seat, cards: &mut Vec<Card<'a>>) -> bool {
        let Some(agent) = self.search_agent(owner) else {
            return false;
        };
        for card in std::mem::take(cards) {
            self.exile_search_result(agent, owner, card);
        }
        true
    }
}
