//! Exile individual graveyard visits or cards in a targeted player's graveyard.
use super::{
    Card, Color, Destination, Game, ManaCost, Outcome, PaymentPlan, PlayerResult, Restrictions,
    Seat, StackItem, TokenEffect, card_identity::CardId,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Filter {
    Any,
    Land,
    InstantOrSorcery,
    Creature,
    Artifact,
    OwnedNonland,
}

impl Filter {
    fn accepts(self, caster: Seat, owner: Seat, c: &Card) -> bool {
        match self {
            Self::Any => true,
            Self::Land => c.is_land(),
            Self::InstantOrSorcery => c.has_type("Instant") || c.has_type("Sorcery"),
            Self::Creature => c.has_type("Creature"),
            Self::Artifact => c.has_type("Artifact"),
            Self::OwnedNonland => caster == owner && !c.is_land(),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Effect<'a> {
    None,
    Mana,
    GainLife(u16),
    GrowOnCreature { counters: u16, life: u16 },
    LoseLife(u16),
    Tokens(TokenEffect<'a>),
    GrantCast,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Cost {
    Mana(ManaCost),
    Tap(ManaCost),
    ExileSource,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Ability<'a> {
    pub cost: Cost,
    pub filter: Filter,
    pub effect: Effect<'a>,
    pub description: &'a str,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Play {
    pub source: u64,
    pub ability: usize,
    pub target: super::cauldron::GraveyardCard,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Pending<'a> {
    caster: Seat,
    play: Play,
    rule: Ability<'a>,
    edition: &'a str,
    snow: bool,
    source: Option<super::control::Visit>,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) enum GraveyardFilter {
    #[default]
    All,
    Creature,
}

impl GraveyardFilter {
    fn matches(self, card: &Card) -> bool {
        match self {
            Self::All => true,
            Self::Creature => card.has_type("Creature"),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) enum FollowUp {
    #[default]
    None,
    Draw(u16),
    GainLifePerCard(u16),
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct PlayerGraveyardExile {
    pub(crate) opponents_only: bool,
    pub(crate) filter: GraveyardFilter,
    pub(crate) shuffle: bool,
    pub(crate) follow_up: FollowUp,
}

impl PlayerGraveyardExile {
    pub(crate) fn legal(self, game: &Game, controller: Seat, target: Seat) -> bool {
        game.player_result(target) == Some(PlayerResult::Playing)
            && (!self.opponents_only || !game.allied(controller, target))
            && !game.player(target).protected_until_next_turn
    }

    pub(crate) fn count(self, game: &Game, target: Seat) -> usize {
        game.player(target)
            .graveyard
            .iter()
            .filter(|card| self.filter.matches(card))
            .count()
    }

    pub(crate) fn preferred_target(self, game: &Game, controller: Seat) -> Option<Seat> {
        game.seat_order_from(controller)
            .filter(|&target| self.legal(game, controller, target))
            .max_by_key(|&target| (!game.allied(controller, target), self.count(game, target)))
    }

    pub(super) fn resolve(
        self,
        game: &mut Game,
        controller: Seat,
        target: Seat,
        source: Option<super::control::Visit>,
    ) {
        if !self.legal(game, controller, target) {
            return;
        }
        let exiled = game.exile_graveyard(target, self.filter, source);
        if self.shuffle {
            game.shuffle_library(target);
        }
        match self.follow_up {
            FollowUp::None => {}
            FollowUp::Draw(n) => game.draw_cards(controller, n),
            FollowUp::GainLifePerCard(n) => {
                let count = i32::try_from(exiled).unwrap_or(i32::MAX);
                game.change_life_from_ability(
                    controller,
                    count.saturating_mul(i32::from(n)),
                    controller,
                );
            }
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) struct PendingPlayer {
    pub(super) controller: Seat,
    pub(super) source: Option<super::control::Visit>,
    pub(super) rule: PlayerGraveyardExile,
    pub(super) target: Option<Seat>,
}

impl PendingPlayer {
    pub(super) fn announce(&mut self, game: &Game) -> bool {
        self.target = self.rule.preferred_target(game, self.controller);
        self.target.is_some()
    }

    pub(super) fn resolve(self, game: &mut Game) {
        if let Some(target) = self.target {
            self.rule
                .resolve(game, self.controller, target, self.source);
        }
    }
}

impl<'a> Game<'a> {
    pub(super) fn exile_graveyard(
        &mut self,
        seat: Seat,
        filter: GraveyardFilter,
        source: Option<super::control::Visit>,
    ) -> usize {
        let cards: Vec<_> = self
            .player_mut(seat)
            .graveyard
            .extract_if(.., |card| filter.matches(card))
            .collect();
        let count = cards.len();
        for mut card in cards {
            card.exiled_by_visit = source;
            self.move_card(seat, card, Destination::Exile);
        }
        count
    }

    pub(super) fn choose_entry_graveyard_exile_player(
        &mut self,
        target: Seat,
    ) -> Result<(), &'static str> {
        let Some(StackItem::ExilePlayerGraveyard(pending)) = self.stack.announced() else {
            return Err("expected a graveyard exile trigger");
        };
        if !pending.rule.legal(self, pending.controller, target) {
            return Err("invalid graveyard exile player");
        }
        self.stack.revise_targets(|item| {
            let StackItem::ExilePlayerGraveyard(p) = item else {
                unreachable!()
            };
            p.target = Some(target);
        });
        Ok(())
    }
    fn graveyard_exile_payment(
        &self,
        seat: Seat,
        index: usize,
        rule: Ability,
    ) -> Option<PaymentPlan> {
        let p = self.player(seat);
        let b = &p.battlefield[index];
        if !self.nonmana_activation_allowed(&b.card) {
            return None;
        }
        if self.outcome != Outcome::InProgress {
            return None;
        }
        let exclude = [index];
        let (fee, restrictions) = match rule.cost {
            Cost::Mana(fee) => (fee, Restrictions::default()),
            Cost::Tap(fee) if b.can_pay_tap_cost() => (fee, Restrictions::exclude(&exclude)),
            Cost::ExileSource => (ManaCost::ZERO, Restrictions::exclude(&exclude)),
            Cost::Tap(_) => return None,
        };
        p.pay_source_ability(b.id, fee, 0, restrictions)
    }

    pub fn activate_graveyard_exile(&mut self, seat: Seat, play: Play) -> Result<(), &'static str> {
        let p = self.player(seat);
        let i = p
            .battlefield
            .iter()
            .position(|b| b.id == play.source)
            .ok_or("missing graveyard exile source")?;
        let source = &p.battlefield[i];
        let &rule = source
            .card
            .graveyard_exilers
            .get(play.ability)
            .ok_or("missing graveyard exile ability")?;
        if self.player_result(play.target.owner) != Some(PlayerResult::Playing)
            || !self.player(play.target.owner).graveyard.iter().any(|c| {
                c.graveyard_id == Some(play.target.id)
                    && rule.filter.accepts(seat, play.target.owner, c)
            })
        {
            return Err("invalid graveyard exile target");
        }
        let payment = self
            .graveyard_exile_payment(seat, i, rule)
            .ok_or("cannot pay graveyard exile cost")?;
        let pending = Pending {
            caster: seat,
            play,
            rule,
            edition: source.card.edition,
            snow: source.card.has_type("Snow"),
            source: super::control::Visit::of(source),
        };
        if matches!(rule.cost, Cost::Tap(_)) {
            self.players[seat as usize].battlefield[i].set_tapped(true, &mut self.events);
        }
        self.stack
            .activate(seat, StackItem::ExileGraveyardCard(pending));
        self.spend_mana_sources(seat, payment);
        if rule.cost == Cost::ExileSource {
            let source = super::Target::Creature {
                controller: seat,
                id: play.source,
            };
            self.remove_target(source, Destination::Exile);
            self.stack_pending_triggers();
        }
        self.check_losses();
        Ok(())
    }

    pub fn resolve_graveyard_mana(&mut self, color: Color) -> Result<(), &'static str> {
        if color == Color::Colorless
            || !matches!(self.stack.last(),Some(StackItem::ExileGraveyardCard(p)) if p.rule.effect==Effect::Mana)
        {
            return Err("expected a mana color for the resolving graveyard ability");
        }
        self.resolve_top_choices(super::ResolutionChoice::GraveyardMana(color), None)
    }

    pub(super) fn finish_graveyard_exile(
        &mut self,
        pending: Pending<'a>,
        chosen: Option<Color>,
    ) -> Result<(), &'static str> {
        let Pending {
            caster,
            play,
            rule,
            edition,
            snow,
            source,
        } = pending;
        let grave = &mut self.player_mut(play.target.owner).graveyard;
        let Some(i) = grave.iter().position(|c| {
            c.graveyard_id == Some(play.target.id)
                && rule.filter.accepts(caster, play.target.owner, c)
        }) else {
            return Ok(());
        };
        let creature = grave[i].has_type("Creature");
        if rule.effect != Effect::GrantCast {
            let card = grave.remove(i);
            self.move_card(play.target.owner, card, Destination::Exile);
        }
        match rule.effect {
            Effect::None => {}
            Effect::GrantCast => {
                let player = self.player_mut(caster);
                if !player.graveyard_cast_permissions.contains(&play.target.id) {
                    player.graveyard_cast_permissions.push(play.target.id);
                }
            }
            Effect::Tokens(effect) => self.make_tokens(caster, edition, effect, 0)?,
            Effect::GainLife(n) => self.change_life_from_ability(caster, i32::from(n), caster),
            Effect::GrowOnCreature { counters, life } if creature => {
                if let Some(target) = source.and_then(|visit| visit.find(self)) {
                    self.put_plus_counters(caster, target.controller, target.id, counters);
                }
                self.change_life_from_ability(caster, i32::from(life), caster);
            }
            Effect::GrowOnCreature { .. } => {}
            Effect::LoseLife(n) => self.change_opponents_life(caster, -i32::from(n)),
            Effect::Mana => {
                let color = chosen.unwrap_or_else(|| self.graveyard_mana_color(caster, snow).0);
                self.player_mut(caster)
                    .mana_pool
                    .push((1 << color as u8) | if snow { 64 } else { 0 });
            }
        }
        Ok(())
    }

    // Prefer a color that pays for a spell currently out of reach, then mana
    // symbols in hand. Reuse the normal solver for hybrids and restricted mana.
    fn graveyard_mana_color(&self, seat: Seat, snow: bool) -> (Color, bool) {
        let p = self.player(seat);
        let mut available = p.clone();
        let mut demand = [0usize; 6];
        let mut waiting = Vec::new();
        for c in p.hand.iter().filter(|c| !c.is_land()) {
            for (n, quantity) in demand.iter_mut().zip(c.cost.color_demand()) {
                *n += quantity;
            }
            if p.plan_spell_payment(c, c.cost, 0).is_none() {
                waiting.push(c);
            }
        }
        let mut best = (0, 0);
        let mut choice = Color::White;
        for color in [
            Color::White,
            Color::Blue,
            Color::Black,
            Color::Red,
            Color::Green,
        ] {
            available
                .mana_pool
                .push((1 << color as u8) | if snow { 64 } else { 0 });
            let enabled = waiting
                .iter()
                .filter(|c| available.plan_spell_payment(c, c.cost, 0).is_some())
                .map(|c| c.printed_mana_value() + 1)
                .max()
                .unwrap_or(0);
            available.mana_pool.pop();
            let rank = (enabled, demand[color as usize]);
            if rank > best {
                best = rank;
                choice = color;
            }
        }
        (choice, best.0 > 0)
    }

    pub fn graveyard_exile_plays(&self, seat: Seat) -> Vec<(CardId, Play)> {
        let p = self.player(seat);
        let mut result = Vec::new();
        if !p.seen_graveyard_exiler && !p.has_ability_grants {
            return result;
        }
        for (i, b) in p.battlefield.iter().enumerate() {
            let Some(card) = b.card.game_id else { continue };
            for (ability, &rule) in b.card.graveyard_exilers.iter().enumerate() {
                if self.graveyard_exile_payment(seat, i, rule).is_none() {
                    continue;
                }
                for owner in self
                    .seat_order_from(seat)
                    .skip(1)
                    .chain(std::iter::once(seat))
                {
                    if self.player_result(owner) != Some(PlayerResult::Playing) {
                        continue;
                    }
                    for c in &self.player(owner).graveyard {
                        if let Some(graveyard_id) = c.graveyard_id
                            && rule.filter.accepts(seat, owner, c)
                        {
                            result.push((
                                card,
                                Play {
                                    source: b.id,
                                    ability,
                                    target: super::cauldron::GraveyardCard {
                                        owner,
                                        id: graveyard_id,
                                    },
                                },
                            ));
                        }
                    }
                }
            }
        }
        result
    }

    pub(crate) fn graveyard_exile_response(&self, seat: Seat) -> Option<crate::duel::PriorityPlay> {
        use super::{CastFrom, board_ability};
        use crate::duel::PriorityPlay;

        let (activator, targets) = match self.stack.last()? {
            StackItem::Spell(spell) => (spell.caster, spell.graveyard_recipients().collect()),
            StackItem::GraveyardRecovery(p) => (p.caster, vec![p.target?]),
            StackItem::TriggeredRecovery(p) => (p.controller, vec![p.target?]),
            StackItem::Chapter(p) => (p.controller, vec![p.graveyard_target?]),
            _ => return None,
        };
        if targets.is_empty() || self.allied(seat, activator) {
            return None;
        }
        if let Some((_, play)) = self
            .graveyard_exile_plays(seat)
            .into_iter()
            .find(|(_, play)| targets.contains(&play.target))
        {
            return Some(PriorityPlay::ExileGraveyardCard(play));
        }
        for target in targets {
            if self.player_result(target.owner) != Some(PlayerResult::Playing) {
                continue;
            }
            let Some(card) = self
                .player(target.owner)
                .graveyard
                .iter()
                .find(|c| c.graveyard_id == Some(target.id))
            else {
                continue;
            };
            if let Some(play) = self
                .board_plays_matching(seat, |ability| match ability.effect {
                    board_ability::Effect::ExilePlayerGraveyard(rule) => rule.filter.matches(card),
                    board_ability::Effect::ExileOpponentsGraveyards => {
                        !self.allied(seat, target.owner)
                    }
                    _ => false,
                })
                .into_iter()
                .find(|play| {
                    matches!(play.targets, board_ability::Targets::All)
                        || play.targets == board_ability::Targets::Player(target.owner)
                })
            {
                return Some(PriorityPlay::BoardAbility(play));
            }
            for (index, spell) in self.player(seat).hand.iter().enumerate() {
                let source = CastFrom::Hand(index);
                let player = super::Target::Player(target.owner);
                if spell
                    .player_graveyard_exile()
                    .is_some_and(|rule| rule.filter.matches(card))
                    && self
                        .payment_for_cast(seat, source, player, Default::default())
                        .is_ok()
                {
                    return Some(PriorityPlay::Cast(source, player));
                }
            }
        }
        None
    }

    pub(crate) fn preferred_graveyard_exile(&self, seat: Seat) -> Option<Play> {
        let mut best = None;
        let mut rank = (0, false, 0);
        let main =
            self.active == seat && matches!(self.phase, super::Phase::Main1 | super::Phase::Main2);
        let mut mana = [None, None];
        for (_, play) in self.graveyard_exile_plays(seat) {
            let b = self
                .player(seat)
                .battlefield
                .iter()
                .find(|b| b.id == play.source)?;
            let rule = b.card.graveyard_exilers[play.ability];
            let chosen = self
                .player(play.target.owner)
                .graveyard
                .iter()
                .find(|c| c.graveyard_id == Some(play.target.id))?;
            let priority = match rule.effect {
                Effect::LoseLife(n) if self.player(seat.opponent()).life <= i32::from(n) => 7,
                Effect::GainLife(_) if self.player(seat).life <= 3 => 6,
                Effect::Mana
                    if main && {
                        let snow = b.card.has_type("Snow");
                        *mana[usize::from(snow)]
                            .get_or_insert_with(|| self.graveyard_mana_color(seat, snow).1)
                    } =>
                {
                    5
                }
                Effect::Mana => continue,
                Effect::Tokens(_) => 4,
                Effect::GrowOnCreature { .. } if chosen.has_type("Creature") => 4,
                Effect::GrowOnCreature { .. } => continue,
                Effect::GrantCast
                    if main
                        && !self.player(seat).may_recast(chosen)
                        && crate::state_evaluator::deploy_value(chosen)
                            > crate::state_evaluator::deploy_value(&b.card)
                        && self
                            .player(seat)
                            .plan_spell_payment(chosen, chosen.cost, 0)
                            .is_some() =>
                {
                    3
                }
                Effect::GrantCast => continue,
                Effect::LoseLife(_) => 3,
                Effect::GainLife(_) => 2,
                Effect::None if !self.allied(seat, play.target.owner) => 1,
                Effect::None => continue,
            };
            let value = chosen.printed_mana_value();
            let pick = (
                priority,
                play.target.owner != seat,
                if play.target.owner == seat && rule.effect != Effect::GrantCast {
                    -i64::from(value)
                } else {
                    i64::from(value)
                },
            );
            if pick > rank {
                best = Some(play);
                rank = pick;
            }
        }
        best
    }
}
