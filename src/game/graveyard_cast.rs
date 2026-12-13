//! Graveyard permissions distinguish the card's owner, the caster and the player paying costs.
use super::{
    AttackTrigger, Card, CastCosts, CastFrom, Game, GraveyardCost, Player, ResolutionChoice, Seat,
    StackItem, Target,
    commander::GraveyardPlay,
    library_play::{Cast, SpellFace},
    player_effect::PlayerEffect,
};

#[derive(Clone, Copy, Debug)]
pub struct AttackCast<'c> {
    pub id: u64,
    pub cast: Cast<'c>,
}

fn attack_spell(card: &Card) -> bool {
    ["Artifact", "Instant", "Sorcery"]
        .iter()
        .any(|kind| card.has_type(kind))
}

impl Player<'_> {
    pub(crate) fn may_recast(&self, card: &Card) -> bool {
        self.play_from_graveyard
            || self.has_graveyard_cast_permission(card)
            || self.enables_grave_permission(card)
    }
    fn has_graveyard_cast_permission(&self, card: &Card) -> bool {
        card.graveyard_id
            .is_some_and(|id| self.graveyard_cast_permissions.contains(&id))
    }

    fn enables_grave_permission(&self, card: &Card) -> bool {
        card.sticker_graveyard_life().is_some() || self.printed_grave_permission(card)
    }
    fn printed_grave_permission(&self, card: &Card) -> bool {
        card.self_graveyard_cast
            || card
                .grave_cast_with_type
                .is_some_and(|ty| self.battlefield.iter().any(|b| b.card.has_type(ty)))
    }

    pub(super) fn has_trance(&self) -> bool {
        self.has_cast_restrictions && self.has_effect(PlayerEffect::ShamansTrance)
    }
}

impl CastFrom {
    pub(super) fn sticker_life(self, game: &Game, caster: Seat, card: &Card) -> u16 {
        if !matches!(
            self,
            Self::Graveyard(_)
                | Self::OtherGraveyard {
                    cost: GraveyardCost::Printed,
                    ..
                }
        ) || game.player(caster).play_from_graveyard
            || (self.zone_owner(caster) == caster
                && game.player(caster).has_graveyard_cast_permission(card))
            || game
                .player(self.zone_owner(caster))
                .printed_grave_permission(card)
        {
            return 0;
        }
        card.sticker_graveyard_life().unwrap_or(0)
    }

    pub(crate) fn zone_owner(self, caster: Seat) -> Seat {
        match self {
            Self::EffectGraveyard(grant) => grant.owner,
            Self::EffectExile(grant) => grant.owner.unwrap_or(caster),
            Self::OtherGraveyard { owner, .. }
            | Self::GrantedExile { owner, .. }
            | Self::FreeExile { owner, .. }
            | Self::CreatureGraveyard { owner, .. }
            | Self::GrantedEscape { owner, .. }
            | Self::Escape { owner, .. } => owner,
            _ => caster,
        }
    }

    /// Resolve the source against both players' zones. A foreign source expires when the card moves.
    pub fn card_in<'g, 'a>(self, game: &'g Game<'a>, caster: Seat) -> Option<&'g Card<'a>> {
        match self {
            Self::Escape { owner, id } => {
                if game.another_player_has_trance(caster)
                    || owner != caster && !game.player(caster).has_trance()
                {
                    return None;
                }
                game.player(owner)
                    .graveyard
                    .iter()
                    .find(|c| c.graveyard_id == Some(id) && c.escape.is_some())
            }
            Self::GrantedEscape { owner, id, exiles } => {
                if game.another_player_has_trance(caster)
                    || owner != caster && !game.player(caster).has_trance()
                {
                    return None;
                }
                let player = game.player(owner);
                player.graveyard.iter().find(|card| {
                    card.graveyard_id == Some(id)
                        && player
                            .escape_grants()
                            .any(|grant| grant.exiles == exiles && grant.applies(card))
                })
            }
            Self::CreatureGraveyard { owner, id, cost } => {
                if game.another_player_has_trance(caster)
                    || owner != caster && !game.player(caster).has_trance()
                {
                    return None;
                }
                game.player(owner).graveyard.iter().find(|c| {
                    c.graveyard_id == Some(id) && c.graveyard_keyword_cost(cost.keyword()).is_some()
                })
            }
            Self::OtherGraveyard { owner, id, cost } => {
                if owner == caster
                    || !game.player(caster).has_trance()
                    || game.another_player_has_trance(caster)
                {
                    return None;
                }
                game.player(owner).graveyard.iter().find(|c| {
                    c.graveyard_id == Some(id)
                        && c.has_spell_ability()
                        && (cost != GraveyardCost::Printed
                            || (game.player(caster).play_from_graveyard
                                || game.player(owner).enables_grave_permission(c)))
                })
            }
            Self::EffectGraveyard(grant) if grant.free => {
                game.spell_from_play_effect(grant.owner, grant.id)
            }
            Self::EffectGraveyard(grant) => game
                .player(grant.owner)
                .graveyard
                .iter()
                .find(|c| c.graveyard_id == Some(grant.id)),
            Self::EffectExile(grant) => self.card(game.player(grant.owner.unwrap_or(caster))),
            Self::GrantedExile { owner, id } => game
                .player(owner)
                .exile
                .iter()
                .find(|c| c.exile_id == Some(id) && game.may_cast_from_exile(caster, owner, c)),
            Self::FreeExile { owner, id } => game
                .player(owner)
                .exile
                .iter()
                .find(|c| c.exile_id == Some(id) && game.may_cast_exiled_free(caster, owner, c)),
            _ => self.card(game.player(caster)),
        }
    }
}
impl<'a> Game<'a> {
    pub(super) fn another_player_has_trance(&self, caster: Seat) -> bool {
        self.seat_order_from(caster)
            .skip(1)
            .any(|seat| self.player(seat).has_trance())
    }

    /// Forge's flat Monte Carlo controller commits to Will when enough mana remains for
    /// a prized replay. It checks the colors for Will itself when making this decision.
    pub fn sure_will_replay(
        &self,
        seat: Seat,
        candidates: impl IntoIterator<Item = CastFrom>,
    ) -> Option<CastFrom> {
        if seat != self.active || !self.main_with_priority() {
            return None;
        }
        let p = self.player(seat);
        let mut wills = candidates
            .into_iter()
            .filter_map(|source| {
                let CastFrom::Hand(i) = source else {
                    return None;
                };
                let card = p.hand.get(i)?;
                (card.name == "Yawgmoth's Will").then_some((source, card))
            })
            .peekable();
        wills.peek()?;
        let cheapest = p
            .graveyard
            .iter()
            .filter(|card| {
                matches!(
                    card.name,
                    "Time Walk"
                        | "Ancestral Recall"
                        | "Timetwister"
                        | "Black Lotus"
                        | "Mox Pearl"
                        | "Mox Sapphire"
                        | "Mox Jet"
                        | "Mox Ruby"
                        | "Mox Emerald"
                        | "Mox Diamond"
                        | "Chrome Mox"
                        | "Mana Crypt"
                        | "Sol Ring"
                        | "Mana Vault"
                        | "Lion's Eye Diamond"
                        | "Time Vault"
                        | "Voltaic Key"
                        | "Manifold Key"
                )
            })
            .map(Card::printed_mana_value)
            .min()?;
        let mana = p.available_mana_estimate();
        wills.find_map(|(source, card)| {
            let needed = card.printed_mana_value() + cheapest;
            (needed > 0
                && mana >= needed as usize
                && self
                    .payment_for_cast(seat, source, Target::None, Default::default())
                    .is_ok())
            .then_some(source)
        })
    }

    /// The basic spell a resolving play effect may offer for a particular graveyard object.
    /// The effect supplies its casting permission and cost when its controller accepts the offer.
    pub fn spell_from_play_effect(&self, owner: Seat, id: u64) -> Option<&Card<'a>> {
        self.player(owner)
            .graveyard
            .iter()
            .find(|c| c.graveyard_id == Some(id) && c.is_castable_spell())
    }

    /// Enumerate printed and keyword casting options for one graveyard object before mana and target checks.
    pub fn graveyard_casts_for(
        &self,
        caster: Seat,
        owner: Seat,
        id: u64,
    ) -> impl Iterator<Item = CastFrom> + use<> {
        let (basic, creature_costs) = self
            .player(owner)
            .graveyard
            .iter()
            .enumerate()
            .find(|(_, c)| c.graveyard_id == Some(id))
            .map(|(index, c)| {
                (
                    self.graveyard_cast_options(caster, owner, index, c),
                    self.graveyard_keyword_options(
                        caster,
                        owner,
                        c,
                        &self.player(owner).escape_grants().collect::<Vec<_>>(),
                    ),
                )
            })
            .unwrap_or_default();
        basic.into_iter().flatten().chain(creature_costs)
    }

    fn graveyard_cast_options(
        &self,
        caster: Seat,
        owner: Seat,
        index: usize,
        card: &Card,
    ) -> [Option<CastFrom>; 2] {
        let Some(id) = card.graveyard_id else {
            return [None; 2];
        };
        let p = self.player(caster);
        if !card.has_spell_ability()
            || self.another_player_has_trance(caster)
            || owner != caster && !p.has_trance()
        {
            return [None; 2];
        }
        let source = |cost| {
            if owner != caster {
                return CastFrom::OtherGraveyard { owner, id, cost };
            }
            match cost {
                GraveyardCost::Printed => CastFrom::Graveyard(id),
                GraveyardCost::FlashbackMana => CastFrom::ManaFlashback(index),
                GraveyardCost::FlashbackSacrifice(sacrifice) => {
                    CastFrom::Flashback { index, sacrifice }
                }
                GraveyardCost::FlashbackThree(sacrifices) => {
                    CastFrom::FlashbackThree { index, sacrifices }
                }
            }
        };
        let flashback = if card.flashback_mana.is_some() {
            Some(GraveyardCost::FlashbackMana)
        } else if card.flashback_sacrifice {
            crate::state_evaluator::choose_fodder(
                p.battlefield
                    .iter()
                    .filter(|b| b.power_toughness().is_some()),
            )
            .map(|b| GraveyardCost::FlashbackSacrifice(b.id))
        } else if card.flashback_three_creatures {
            p.three_flashback_creatures()
                .map(GraveyardCost::FlashbackThree)
        } else {
            None
        };
        [
            // The self-granted permission is evaluated by the graveyard card's controller.
            (p.play_from_graveyard || self.player(owner).enables_grave_permission(card))
                .then(|| source(GraveyardCost::Printed)),
            flashback.map(source),
        ]
    }

    pub(crate) fn foreign_graveyard_casts(
        &self,
        caster: Seat,
    ) -> impl Iterator<Item = CastFrom> + '_ {
        let permission = self.player(caster).has_trance();
        self.seat_order_from(caster)
            .skip(1)
            .filter(move |_| permission)
            .flat_map(move |owner| {
                self.player(owner)
                    .graveyard
                    .iter()
                    .enumerate()
                    .flat_map(move |(index, c)| {
                        self.graveyard_cast_options(caster, owner, index, c)
                    })
            })
            .flatten()
    }

    pub(super) fn can_play_graveyard_lands(&self, caster: Seat, owner: Seat) -> bool {
        let p = self.player(caster);
        (caster == owner || p.has_trance())
            && !self.another_player_has_trance(caster)
            && (p.play_from_graveyard
                || p.battlefield.iter().any(|b| b.card.grants_graveyard_lands))
    }

    pub(crate) fn graveyard_lands(
        &self,
        caster: Seat,
    ) -> impl Iterator<Item = (Seat, u64, &'_ Card<'a>)> + '_ {
        self.seat_order_from(caster)
            .filter(move |&owner| {
                !self.player(owner).graveyard.is_empty()
                    && self.can_play_graveyard_lands(caster, owner)
            })
            .flat_map(move |owner| {
                self.player(owner)
                    .graveyard
                    .iter()
                    .filter(|c| c.first_land_face().is_some())
                    .filter_map(move |c| Some((owner, c.graveyard_id?, c)))
            })
    }

    pub(crate) fn heuristic_graveyard_lands(
        &self,
        caster: Seat,
    ) -> impl Iterator<Item = (Seat, u64, &'_ Card<'a>)> + '_ {
        let player = self.player(caster);
        self.graveyard_lands(caster).filter(move |(_, _, card)| {
            // ComputerUtilAbility checks mayPlay on the current face. Crucible grants it to
            // land cards. Yawgmoth's Will grants it to every card in the graveyard.
            (card.is_land() || player.play_from_graveyard) && player.wants_land_drop(card)
        })
    }

    pub(crate) fn preferred_graveyard_land(&self) -> Option<(Seat, u64)> {
        self.heuristic_graveyard_lands(self.active)
            .find_map(|(owner, id, _)| {
                self.ai_land_acceptable(self.active, None, |g| {
                    g.play_land_from_graveyard(owner, id)
                })
                .then_some((owner, id))
            })
    }

    pub(super) fn take_graveyard_spell(&mut self, owner: Seat, id: u64) -> Card<'a> {
        let graveyard = &mut self.player_mut(owner).graveyard;
        let i = graveyard
            .iter()
            .position(|c| c.graveyard_id == Some(id))
            .expect("validated graveyard spell");
        let mut card = graveyard.remove(i);
        card.owner.get_or_insert(owner);
        card
    }

    pub(super) fn take_announced_graveyard_spell(
        &mut self,
        caster: Seat,
        origin: CastFrom,
    ) -> Option<Card<'a>> {
        let (owner, id) = match origin {
            CastFrom::Graveyard(id) => (caster, id),
            CastFrom::ManaFlashback(index)
            | CastFrom::Flashback { index, .. }
            | CastFrom::FlashbackThree { index, .. } => (
                caster,
                self.player(caster).graveyard[index]
                    .graveyard_id
                    .expect("validated graveyard visit"),
            ),
            CastFrom::Escape { owner, id }
            | CastFrom::GrantedEscape { owner, id, .. }
            | CastFrom::CreatureGraveyard { owner, id, .. }
            | CastFrom::OtherGraveyard { owner, id, .. } => (owner, id),
            CastFrom::EffectGraveyard(grant) => (grant.owner, grant.id),
            _ => return None,
        };
        let card = self.take_graveyard_spell(owner, id);
        self.graveyard_departure(owner, &card);
        Some(card)
    }

    pub(super) fn replay_opposing_spell(
        &mut self,
        caster: Seat,
        target: Target,
        choice: ResolutionChoice,
    ) -> Result<(), &'static str> {
        let Target::Graveyard {
            owner,
            first,
            second: None,
        } = target
        else {
            return Err("expected a graveyard spell");
        };
        let Some(card) = self.spell_from_play_effect(owner, first) else {
            return Ok(());
        };
        let wanted = if let ResolutionChoice::Replay(target) = choice {
            target
        } else {
            self.exile_target(caster, card)
        };
        if let Some(target) = wanted {
            let source = CastFrom::EffectGraveyard(GraveyardPlay {
                owner,
                id: first,
                free: true,
                exile_instants_and_sorceries: false,
            });
            let result = self.commit_cast(caster, source, target, CastCosts::default(), |_, _| {});
            if matches!(choice, ResolutionChoice::Replay(_)) {
                result?;
            }
        }
        Ok(())
    }

    /// Accept a resolving graveyard play effect with the chosen spell target, or decline it.
    pub fn resolve_replay(&mut self, target: Option<Target>) -> Result<(), &'static str> {
        if !matches!(self.stack.last(), Some(StackItem::Spell(s)) if s.card.spell.contains(&super::Effect::ReplayOpposingSpell))
        {
            return Err("expected a graveyard play effect");
        }
        let mut next = self.clone();
        next.resolve_top_choices(ResolutionChoice::Replay(target), None)?;
        self.commit_game_copy(next);
        Ok(())
    }

    /// Cast a card while the attack trigger resolves, or pass on its offer.
    pub fn resolve_attack_graveyard_cast(
        &mut self,
        choice: Option<AttackCast<'_>>,
    ) -> Result<(), &'static str> {
        if !matches!(
            self.stack.last(),
            Some(StackItem::Attack(
                _,
                _,
                _,
                AttackTrigger::PlayFromGraveyard,
                _
            ))
        ) {
            return Err("expected an attack trigger that casts from the graveyard");
        }
        let mut next = self.clone();
        next.resolve_top_choices(ResolutionChoice::AttackGraveyardCast(choice), None)?;
        self.commit_game_copy(next);
        Ok(())
    }

    pub(super) fn play_graveyard_on_attack(
        &mut self,
        seat: Seat,
        choice: ResolutionChoice,
    ) -> Result<(), &'static str> {
        let source = |id| {
            CastFrom::EffectGraveyard(GraveyardPlay {
                owner: seat,
                id,
                free: false,
                exile_instants_and_sorceries: true,
            })
        };
        if let ResolutionChoice::AttackGraveyardCast(choice) = choice {
            if let Some(AttackCast { id, cast }) = choice {
                let from = source(id);
                if !from
                    .card_in(self, seat)
                    .and_then(|c| cast.face.spell(c))
                    .is_some_and(attack_spell)
                {
                    return Err("choose an artifact, instant or sorcery from your graveyard");
                }
                self.cast_granted_spell(seat, from, cast, false)?;
            }
            return Ok(());
        }
        let mut candidates: Vec<_> = self
            .player(seat)
            .graveyard
            .iter()
            .filter_map(|card| {
                Some((
                    std::cmp::Reverse(crate::state_evaluator::deploy_value(card)),
                    card.graveyard_id?,
                ))
            })
            .collect();
        candidates.sort_unstable();
        for (_, id) in candidates {
            let from = source(id);
            for face in SpellFace::ALL {
                let Some(card) = from
                    .card_in(self, seat)
                    .and_then(|card| face.spell(card))
                    .filter(|card| attack_spell(card))
                else {
                    continue;
                };
                let Some(target) = self.exile_target(seat, card) else {
                    continue;
                };
                let x = if face == SpellFace::Front && card.cost.x_symbols > 0 {
                    self.ai_x_for(seat, from, target)
                } else {
                    0
                };
                if self
                    .cast_granted_spell(
                        seat,
                        from,
                        Cast {
                            face,
                            target,
                            x,
                            ..Default::default()
                        },
                        false,
                    )
                    .is_ok()
                {
                    return Ok(());
                }
            }
        }
        Ok(())
    }
}
