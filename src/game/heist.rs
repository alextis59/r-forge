//! Heist remembers the visit to exile. The grant survives the permanent that created it.
use super::{
    Card, Destination, Game, InPlay, Outcome, Seat, StackItem, card_identity::CardId,
    player_effect::PlayerEffect,
};
use crate::duel::Rng;

#[derive(Clone, Copy, Debug)]
pub(super) struct Heist<'a> {
    caster: Seat,
    target: Seat,
    permanent: u64,
    source: Option<(&'a str, CardId)>,
    edition: &'a str,
}

impl<'a> Heist<'a> {
    pub(super) fn new(caster: Seat, target: Seat, host: &InPlay<'a>) -> Self {
        Self {
            caster,
            target,
            permanent: host.id,
            source: host.card.game_id.map(|id| (host.card.name, id)),
            edition: host.card.edition,
        }
    }
}

fn sample(library: &[Card], rng: &mut Rng) -> Vec<usize> {
    // Forge samples from the top of the library without reordering any unchosen card.
    let mut indices = Vec::with_capacity(3);
    for (seen, (index, _)) in library
        .iter()
        .enumerate()
        .rev()
        .filter(|(_, c)| !c.is_land())
        .enumerate()
    {
        if seen < 3 {
            indices.push(index);
        } else {
            let slot = (rng.next() % (seen as u64 + 1)) as usize;
            if slot < 3 {
                indices[slot] = index;
            }
        }
    }
    indices
}

pub(super) fn choose_nonland_to_exile(cards: &[Card], choices: &[usize]) -> Option<usize> {
    // Forge asks the caster to choose for themselves. Its exile chooser takes the
    // cheapest eligible artifact or enchantment, then the lowest-scoring creature.
    let cheapest = |indices: &[usize]| {
        indices
            .iter()
            .rev()
            .copied()
            .min_by_key(|&i| cards[i].printed_mana_value())
    };
    let permanents: Vec<_> = choices
        .iter()
        .copied()
        .filter(|&i| cards[i].has_type("Artifact") || cards[i].has_type("Enchantment"))
        .collect();
    if !permanents.is_empty() {
        let expendable: Vec<_> = permanents
            .into_iter()
            .filter(|&i| crate::ability::svar(cards[i].script, "DoNotDiscardIfAble").is_none())
            .collect();
        return cheapest(&expendable).or_else(|| choices.first().copied());
    }
    choices
        .iter()
        .copied()
        .filter_map(|i| {
            crate::state_evaluator::creature_score(&cards[i], None).map(|score| (i, score))
        })
        .min_by_key(|&(_, score)| score)
        .map(|(i, _)| i)
        .or_else(|| cheapest(choices))
}

impl<'a> Game<'a> {
    pub(super) fn heist_target(&self, caster: Seat) -> Option<Seat> {
        self.opponents(caster)
            .find(|&target| !self.player(target).protected_until_next_turn)
    }

    /// Let the trigger's controller choose from the sampled nonlands during resolution.
    pub fn resolve_heist_choosing(
        &mut self,
        caster: Seat,
        choose: impl FnOnce(&[&Card<'a>]) -> usize,
    ) -> Result<(), &'static str> {
        let Some(&StackItem::Heist(h)) = self.stack.last() else {
            return Err("expected a heist trigger");
        };
        if h.caster != caster || self.outcome != Outcome::InProgress {
            return Err("cannot resolve this heist");
        }
        let owner = h.target;
        if !self.opponents(caster).any(|target| target == owner)
            || self.player(owner).protected_until_next_turn
        {
            return self.resolve_top();
        }
        let mut rng = self.rng.clone();
        let indices = sample(&self.player(owner).library, &mut rng);
        let mut chosen = None;
        if !indices.is_empty() {
            let cards: Vec<_> = indices
                .iter()
                .map(|&i| &self.player(owner).library[i])
                .collect();
            chosen = Some(
                *indices
                    .get(choose(&cards))
                    .ok_or("heist choice outside the sample")?,
            );
        }
        self.rng = rng;
        self.stack.pop();
        if let Some(index) = chosen {
            self.exile_heisted(h, index);
        }
        self.check_losses();
        Ok(())
    }

    pub(super) fn finish_heist(&mut self, h: Heist<'a>) {
        let owner = h.target;
        if !self.opponents(h.caster).any(|target| target == owner)
            || self.player(owner).protected_until_next_turn
        {
            return;
        }
        let library = &self.players[owner as usize].library;
        let mut choices = sample(library, &mut self.rng);
        self.rng.shuffle(&mut choices);
        if let Some(index) = choose_nonland_to_exile(library, &choices) {
            self.exile_heisted(h, index);
        }
    }

    fn exile_heisted(&mut self, h: Heist<'a>, index: usize) {
        let owner = h.target;
        let mut card = self.player_mut(owner).library.remove(index);
        card.owner.get_or_insert(owner);
        card.exiled_by = Some((h.caster, h.permanent));
        let id = card.game_id;
        self.move_card(owner, card, Destination::Exile);
        let Some(card) = self
            .player_mut(owner)
            .exile
            .last_mut()
            .filter(|c| c.game_id == id)
        else {
            return;
        };
        card.exile_cast_by = Some(h.caster);
        card.face_down = true;
        let exile_id = card.exile_id.expect("exile visit");
        self.player_mut(h.caster).has_granted_exile = true;
        self.add_source_effect(
            h.caster,
            PlayerEffect::Heist { owner, exile_id },
            h.source,
            h.edition,
        );
    }

    pub(super) fn expire_exile_effects(&mut self) {
        for &caster in self.seats() {
            let (player, others) = self.player_and_others(caster);
            if player.has_granted_exile {
                let own_exile = &player.exile;
                player
                    .command_zone
                    .retain(|effect| match effect.player_effect {
                        Some(
                            PlayerEffect::Adventure {
                                owner: victim,
                                exile_id,
                            }
                            | PlayerEffect::CastExiledThisTurn {
                                owner: victim,
                                exile_id,
                                ..
                            }
                            | PlayerEffect::PlayExiledThisTurn {
                                owner: victim,
                                exile_id,
                            }
                            | PlayerEffect::PlayExiledFreeThisTurn {
                                owner: victim,
                                exile_id,
                            }
                            | PlayerEffect::PlaySearchResult {
                                owner: victim,
                                exile_id,
                            },
                        ) => {
                            let exile = if victim == caster {
                                own_exile
                            } else {
                                let Some(owner) = others[victim as usize] else {
                                    return false;
                                };
                                &owner.exile
                            };
                            exile.iter().any(|c| c.exile_id == Some(exile_id))
                        }
                        Some(
                            PlayerEffect::Airbent { exile_id }
                            | PlayerEffect::Warped { exile_id, .. },
                        ) => own_exile.iter().any(|c| c.exile_id == Some(exile_id)),
                        Some(PlayerEffect::Heist { owner, exile_id }) => others[owner as usize]
                            .is_some_and(|owner| {
                                owner.exile.iter().any(|c| {
                                    c.exile_id == Some(exile_id) && c.exile_cast_by == Some(caster)
                                })
                            }),
                        _ => true,
                    });
            }
        }
    }
}
