use super::{Game, GameLogEntry, Outcome, Player, Seat};
use crate::mana::{Color, DynamicMana, ManaEffect, PermanentMana, PoolMana};

impl Player<'_> {
    pub(super) fn artifacts_in_hand(&self, excluded: Option<usize>) -> impl Iterator<Item = usize> {
        self.hand.iter().enumerate().filter_map(move |(i, card)| {
            (Some(i) != excluded && card.has_type("Artifact")).then_some(i)
        })
    }

    pub(crate) fn artifact_reveal_mana(&self, excluded: Option<usize>) -> PermanentMana {
        PermanentMana {
            amount: mana_amount(self.artifacts_in_hand(excluded).count()),
            effect: Some(ManaEffect::RevealArtifactHand { excluded }),
            ..PermanentMana::tap(1 << Color::Colorless as u8)
        }
    }
}

fn mana_amount(revealed: usize) -> u16 {
    u16::try_from(revealed.saturating_mul(2)).unwrap_or(u16::MAX)
}

impl Game<'_> {
    pub(super) fn reveal_artifacts_for_mana(&mut self, seat: Seat, indices: &[usize]) {
        for &index in indices {
            let card = &mut self.player_mut(seat).hand[index];
            card.revealed_in_hand = true;
            let name = card.name.to_owned();
            self.log_reveal(GameLogEntry::Revealed { player: seat, name });
        }
    }

    /// Activate a mana ability that reveals a chosen subset of artifacts from hand.
    /// Choosing no cards still pays the tap cost.
    pub fn activate_artifact_reveal_mana(
        &mut self,
        seat: Seat,
        source: u64,
        indices: &[usize],
    ) -> Result<(), &'static str> {
        if self.outcome != Outcome::InProgress {
            return Err("game over");
        }
        let player = self.player(seat);
        let index = player
            .battlefield
            .iter()
            .position(|body| {
                body.id == source
                    && body.card.dynamic_mana == Some(DynamicMana::RevealHandArtifacts)
                    && player.mana_ability_allowed(&body.card)
                    && body.can_pay_tap_cost()
            })
            .ok_or("unavailable artifact reveal mana ability")?;
        for (i, &chosen) in indices.iter().enumerate() {
            if indices[..i].contains(&chosen)
                || !player
                    .hand
                    .get(chosen)
                    .is_some_and(|c| c.has_type("Artifact"))
            {
                return Err("choose distinct artifacts in hand");
            }
        }
        let card = &player.battlefield[index].card;
        let unit = PoolMana::from(1u8 << Color::Colorless as u8)
            | (u16::from(card.has_type("Snow")) * 64)
            | super::payment::treasure_origin(card);
        let bonus: Vec<_> = player.bonus_mana(card, true).map(PoolMana::from).collect();
        self.clear_trigger_repeats();
        self.players[seat as usize].battlefield[index].set_tapped(true, &mut self.events);
        self.reveal_artifacts_for_mana(seat, indices);
        let pool = &mut self.player_mut(seat).mana_pool;
        pool.extend(std::iter::repeat_n(
            unit,
            usize::from(mana_amount(indices.len())),
        ));
        pool.extend(bonus);
        self.check_losses();
        Ok(())
    }
}
