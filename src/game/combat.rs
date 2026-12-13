mod declaration;
mod table;
mod table_ai;
pub use declaration::BlockDeclaration;
pub(super) use table::TableEngagement;
pub use table::{CombatDefender, TableAttack, TableBlock};
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Withdrawal {
    SelfOnly,
    ControlledAttackers,
}
use super::{Game, InPlay, Keywords, Outcome, Phase, Seat, Target, depths::PermanentRef};
use std::collections::HashSet;

/// Battlefield indices at declaration time. The listed blocker order is the default damage assignment.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Attack {
    pub attacker: usize,
    pub blockers: Vec<usize>,
}
/// Object identities retained after blockers are declared, including attackers whose blockers leave.
#[derive(PartialEq, Clone, Debug)]
pub struct Engagement {
    pub attacker: u64,
    pub blockers: Vec<u64>,
}
#[derive(Clone, Copy)]
pub(super) struct Stats {
    pub(super) power: u16,
    toughness: u16,
    damage: u32,
    pub(super) keywords: Keywords,
    deathtouch: bool,
    had_first_strike_step: bool,
}
impl Stats {
    pub(super) fn read(p: &InPlay) -> Option<Self> {
        let (power, toughness) = p.power_toughness()?;
        Some(Self {
            power,
            toughness,
            deathtouch: p.has_deathtouch(),
            had_first_strike_step: p.had_first_strike_step,
            damage: p.damage,
            keywords: p.keywords(),
        })
    }
    pub(super) fn strikes(self, early: bool) -> bool {
        if early {
            self.keywords.double_strike || self.keywords.first_strike
        } else {
            self.keywords.double_strike || !self.had_first_strike_step
        }
    }
    pub(super) fn lethal_from(self, deathtouch: bool) -> u16 {
        let lethal = u32::from(self.toughness).saturating_sub(self.damage) as u16;
        if deathtouch { lethal.min(1) } else { lethal }
    }
}
impl Keywords {
    pub(crate) fn permits_blocker(
        self,
        blocker: Self,
        attacking_colors: u8,
        blocking_colors: u8,
        artifact_blocker: bool,
        stronger_blocker: bool,
    ) -> bool {
        !self.unblockable
            && !blocker.cant_block
            && (!blocker.blocks_only_flying || self.flying)
            && self.shadow == blocker.shadow
            && (!self.horsemanship || blocker.horsemanship)
            && (!self.flying || blocker.flying || blocker.reach)
            && (!self.skulk || !stronger_blocker)
            && (!self.fear
                || artifact_blocker
                || blocking_colors & (1 << crate::mana::Color::Black as u8) != 0)
            && (!self.intimidate || artifact_blocker || attacking_colors & blocking_colors != 0)
            && !self.protected_from(blocking_colors)
    }
}
impl InPlay<'_> {
    pub(crate) fn forbidden_to_block(&self, attacker: &InPlay) -> bool {
        self.forbidden_block_attackers
            .as_deref()
            .is_some_and(|forbidden| {
                super::control::Visit::of(attacker).is_some_and(|visit| forbidden.contains(&visit))
            })
    }

    pub(crate) fn legal_blocker_for(&self, attacker: &InPlay, power_limit: Option<u16>) -> bool {
        !self.tapped && self.can_block_if_untapped(attacker, power_limit)
    }

    pub(super) fn can_block_if_untapped(
        &self,
        attacker: &InPlay,
        power_limit: Option<u16>,
    ) -> bool {
        let Some((power, _)) = self.signed_power_toughness() else {
            return false;
        };
        let incoming = attacker.keywords();
        !self.forbidden_to_block(attacker)
            && (incoming.protection_qualities == 0
                || !incoming.protects_against(super::protection::Source::permanent(&self.card)))
            && power_limit.is_none_or(|limit| power > i64::from(limit))
            && attacker
                .card
                .excludes_blockers_through_power
                .is_none_or(|limit| power > i64::from(limit))
            && !(attacker.card.no_wall_blockers && self.card.wall)
            && !(attacker.card.no_smaller_power_blockers
                && attacker
                    .signed_power_toughness()
                    .is_some_and(|(p, _)| power < p))
            && incoming.permits_blocker(
                self.keywords(),
                attacker.card.colors,
                self.card.colors,
                self.card.has_type("Artifact"),
                incoming.skulk
                    && attacker
                        .signed_power_toughness()
                        .is_some_and(|(p, _)| power > p),
            )
    }
    pub(crate) fn removed_from_combat(&self) -> bool {
        self.removed_from_combat
    }
    pub(crate) fn can_declare_attack(&self) -> bool {
        !self.tapped
            && !self.attack_forbidden()
            && (!self.summoning_sick || self.has_haste())
            && self.power_toughness().is_some()
    }
    pub fn is_attacking(&self) -> bool {
        self.declared_attacker && !self.removed_from_combat
    }
    pub fn is_blocking(&self) -> bool {
        self.declared_blocker && !self.removed_from_combat
    }
    pub fn assigned_defender(&self) -> Option<CombatDefender> {
        self.combat_defender
    }
    pub(super) fn remove_from_combat(&mut self) {
        self.removed_from_combat = true;
        self.declared_attacker = false;
        self.declared_blocker = false;
        self.combat_defender = None;
    }
    pub(crate) fn in_combat(&self, id: u64) -> bool {
        self.id == id && !self.removed_from_combat
    }
}
impl<'a> Game<'a> {
    fn free_attack_available(&self, seat: Seat) -> bool {
        !self.attacks_prohibited()
            && (self.attack_tax(seat) == 0
                || self
                    .player(seat.opponent())
                    .battlefield
                    .iter()
                    .any(InPlay::is_planeswalker)
                || self.battle_defenders(seat.opponent()).next().is_some())
    }
    pub(crate) fn player_required_to_attack(&self, seat: Seat) -> bool {
        self.player(seat.opponent())
            .battlefield
            .iter()
            .any(|b| b.card.opponent_must_attack)
            && self.free_attack_available(seat)
    }
    pub(crate) fn meets_attack_requirements(&self, seat: Seat, declared: &[usize]) -> bool {
        if !self.free_attack_available(seat) {
            return true;
        }
        let needs_one = declared.is_empty()
            && self
                .player(seat.opponent())
                .battlefield
                .iter()
                .any(|b| b.card.opponent_must_attack);
        let battle = self.players.iter().any(|p| p.seen_battle)
            && self.battle_defenders(seat.opponent()).next().is_some();
        !self
            .player(seat)
            .battlefield
            .iter()
            .enumerate()
            .any(|(i, b)| {
                (needs_one || b.must_attack())
                    && b.can_declare_attack()
                    && self.defender_has_attack_land(seat.opponent(), b)
                    && (battle || self.defender_permits_attacker(seat.opponent(), b))
                    && !declared.contains(&i)
            })
    }
    pub(crate) fn attack_tax(&self, attacker: Seat) -> usize {
        self.attack_tax_from(attacker.opponent())
    }
    fn attack_tax_from(&self, defender: Seat) -> usize {
        self.player(defender)
            .battlefield
            .iter()
            .map(|b| usize::from(b.card.attack_tax))
            .sum()
    }
    pub(crate) fn attack_payment(
        &self,
        seat: Seat,
        declared: &[usize],
    ) -> Option<super::PaymentPlan> {
        self.attack_payment_for(seat, declared, declared.len())
    }
    pub(crate) fn attack_payment_for(
        &self,
        seat: Seat,
        declared: &[usize],
        attacking_player: usize,
    ) -> Option<super::PaymentPlan> {
        self.attack_payment_with_tax(
            seat,
            declared,
            self.attack_tax(seat).checked_mul(attacking_player)?,
        )
    }
    fn attack_payment_with_tax(
        &self,
        seat: Seat,
        declared: &[usize],
        tax: usize,
    ) -> Option<super::PaymentPlan> {
        let cost = u32::try_from(tax).ok()?;
        if cost == 0 {
            return Some(super::PaymentPlan::default());
        }
        let p = self.player(seat);
        let no_tap = declared
            .iter()
            .copied()
            .filter(|&i| !p.battlefield[i].has_vigilance())
            .collect::<Vec<_>>();
        p.pay_ability(
            crate::mana::ManaCost::ZERO,
            cost,
            super::Restrictions {
                no_tap: &no_tap,
                no_sacrifice: declared,
                ..Default::default()
            },
        )
    }
    pub fn combat(&mut self, pairs: &[(usize, Option<usize>)]) -> Result<(), &'static str> {
        let attacks: Vec<_> = pairs
            .iter()
            .map(|(a, b)| Attack {
                attacker: *a,
                blockers: b.iter().copied().collect(),
            })
            .collect();
        self.combat_groups(&attacks)
    }
    pub fn combat_groups(&mut self, attacks: &[Attack]) -> Result<(), &'static str> {
        self.combat_groups_paying_energy(attacks, |_| true)
    }

    /// Forge's danger predictor puts attackers directly into a hypothetical combat.
    /// Declaration triggers such as exalted do not resolve in that position.
    pub(crate) fn forecast_blocked_combat(
        &mut self,
        attacks: &[Attack],
    ) -> Result<(), &'static str> {
        let fights = self.block_engagements(attacks, true)?;
        let indices: Vec<_> = attacks.iter().map(|a| a.attacker).collect();
        self.assign_attackers(&indices, &[])?;
        if self.outcome == Outcome::InProgress {
            self.finish_engagements(fights, false)?;
        }
        Ok(())
    }

    /// Decide separately whether to pay each attacker's optional energy cost.
    /// Simultaneous attack triggers resolve in the supplied declaration order.
    pub fn combat_groups_paying_energy(
        &mut self,
        attacks: &[Attack],
        pay: impl Fn(u64) -> bool,
    ) -> Result<(), &'static str> {
        let mut planned = self.block_engagements(attacks, true)?;
        let indices: Vec<_> = attacks.iter().map(|a| a.attacker).collect();
        let next = self.player(self.active).next_permanent;
        self.begin_attacks(&indices, pay)?;
        if self.outcome == Outcome::InProgress {
            if self.player(self.active).next_permanent != next {
                planned.extend(
                    self.player(self.active)
                        .battlefield
                        .iter()
                        .filter(|b| b.id >= next && b.is_attacking())
                        .map(|b| Engagement {
                            attacker: b.id,
                            blockers: Vec::new(),
                        }),
                );
            }
            self.finish_engagements(planned, false)?;
        }
        Ok(())
    }

    fn block_engagements(
        &self,
        attacks: &[Attack],
        complete: bool,
    ) -> Result<Vec<Engagement>, &'static str> {
        let active = self.active;
        let defender = active.opponent();
        let mut seen_blockers = HashSet::new();
        let mut fights = Vec::with_capacity(attacks.len());
        for attack in attacks {
            let source = self
                .player(active)
                .battlefield
                .get(attack.attacker)
                .ok_or("missing attacker")?;
            let a = Stats::read(source).ok_or("expected attacking creature")?;
            if !attack.blockers.is_empty()
                && source.keywords().landwalk != 0
                && self.player(defender).landwalk_qualities() & source.keywords().landwalk != 0
            {
                return Err("landwalk prevents blocks");
            }
            if complete && a.keywords.menace && attack.blockers.len() == 1 {
                return Err("menace requires two blockers");
            }
            let mut blockers = Vec::new();
            for &index in &attack.blockers {
                if !seen_blockers.insert(index) {
                    return Err("duplicate blocker");
                }
                let target = self
                    .player(defender)
                    .battlefield
                    .get(index)
                    .ok_or("missing blocker")?;
                if !target.legal_blocker_for(source, self.blocking_power_limit()) {
                    return Err("illegal blocker");
                }
                blockers.push(target.id);
            }
            fights.push(Engagement {
                attacker: source.id,
                blockers,
            });
        }
        if self
            .combat_limit(|card| card.max_blockers)
            .is_some_and(|max| seen_blockers.len() > max)
        {
            return Err("too many blockers");
        }
        if complete {
            let required = self.duel_block_plan(active, attacks).score;
            if required > 0 && self.declared_duel_block_score(active, attacks) < required {
                return Err("required block omitted");
            }
        }
        Ok(fights)
    }

    pub(super) fn begin_combat_phase(&mut self) {
        self.clear_table_combat();
        self.combat_step = super::CombatStep::Begin;
        self.proposed_blocks = None;
        self.declared_blocks = None;
        self.phase = Phase::Combat;
        self.queue_phase_melds();
        for controller in self.turn_order() {
            self.stack.triggers(
                controller,
                self.players[controller as usize]
                    .battlefield
                    .iter()
                    .filter(|b| b.card.sets_stats_from_stickers_at_combat)
                    .filter_map(super::control::Visit::of)
                    .map(|visit| super::StackItem::SetStickerStats(controller, visit)),
            );
        }
        if self.queue_phase_triggers() {
            self.stack_pending_triggers();
        }
    }

    /// Declare attackers and resolve their attack triggers before choosing blockers.
    pub fn begin_attacks(
        &mut self,
        declared: &[usize],
        pay: impl Fn(u64) -> bool,
    ) -> Result<Vec<u64>, &'static str> {
        let ids = self.declare_attackers(declared, pay)?;
        self.resolve_with_responses()?;
        Ok(ids)
    }

    /// Declare attackers and give players priority with their attack triggers on the stack.
    pub fn declare_attackers(
        &mut self,
        declared: &[usize],
        pay: impl Fn(u64) -> bool,
    ) -> Result<Vec<u64>, &'static str> {
        self.declare_attacks_at(declared, &[], pay)
    }

    /// The defending player makes the choice when the attack trigger resolves.
    pub fn resolve_annihilator(&mut self, permanents: &[u64]) -> Result<(), &'static str> {
        let Some(&super::StackItem::Annihilator(defender, count)) = self.stack.last() else {
            return Err("expected annihilator trigger");
        };
        if self.outcome != Outcome::InProgress {
            return Err("game over");
        }
        let board = &self.player(defender).battlefield;
        let eligible = || board.iter().filter(|body| body.can_be_sacrificed());
        if permanents.len() != usize::from(count).min(eligible().count())
            || permanents.iter().enumerate().any(|(i, id)| {
                permanents[..i].contains(id) || !eligible().any(|body| body.id == *id)
            })
        {
            return Err("choose distinct permanents controlled by the defending player");
        }
        self.stack.pop();
        self.annihilator_sacrifice(defender, count, Some(permanents));
        self.check_losses();
        Ok(())
    }

    pub(super) fn annihilator_sacrifice(
        &mut self,
        defender: Seat,
        count: u16,
        selected: Option<&[u64]>,
    ) {
        let chosen;
        let ids = if let Some(selected) = selected {
            selected
        } else {
            let mut candidates: Vec<_> = self
                .player(defender)
                .battlefield
                .iter()
                .filter(|b| b.can_be_sacrificed())
                .collect();
            candidates.sort_by_cached_key(|b| crate::state_evaluator::sacrifice_value(b));
            chosen = candidates
                .into_iter()
                .take(usize::from(count))
                .map(|b| b.id)
                .collect::<Vec<_>>();
            &chosen
        };
        let departed: Vec<_> = self
            .player_mut(defender)
            .battlefield
            .extract_if(.., |b| ids.contains(&b.id) && b.can_be_sacrificed())
            .map(|body| (defender, body))
            .collect();
        self.leave_together(departed, super::Destination::Graveyard);
    }

    /// Assign any subset of the attackers to opposing planeswalkers. The remaining creatures attack the player.
    pub fn declare_attacks_at(
        &mut self,
        declared: &[usize],
        walkers: &[(usize, u64)],
        pay: impl Fn(u64) -> bool,
    ) -> Result<Vec<u64>, &'static str> {
        let defending = self.active.opponent();
        let defenders = walkers
            .iter()
            .map(|&(i, id)| {
                (
                    i,
                    CombatDefender::Planeswalker(PermanentRef {
                        controller: defending,
                        id,
                    }),
                )
            })
            .collect::<Vec<_>>();
        self.declare_attacks_at_defenders(declared, &defenders, pay)
    }

    /// Assign defenders in a duel. An omitted assignment attacks the opposing player.
    pub fn declare_attacks_at_defenders(
        &mut self,
        declared: &[usize],
        defenders: &[(usize, CombatDefender)],
        pay: impl Fn(u64) -> bool,
    ) -> Result<Vec<u64>, &'static str> {
        if self.seats().len() != 2 {
            return Err(
                "attack declarations on a multiplayer table require a defender per attacker",
            );
        }
        let ids = self.assign_attackers(declared, defenders)?;
        let active = self.active;
        self.opponent_priority_action(active, "Opponent declared attackers");
        let attacks: Vec<_> = declared
            .iter()
            .zip(&ids)
            .map(|(&index, &id)| TableAttack {
                attacker: PermanentRef {
                    controller: active,
                    id,
                },
                defender: defenders.iter().find(|&&(i, _)| i == index).map_or(
                    CombatDefender::Player(active.opponent()),
                    |&(_, defender)| defender,
                ),
            })
            .collect();
        self.queue_combat_attack_triggers(&attacks, |r| pay(r.id));
        self.stack_pending_triggers();
        Ok(ids)
    }

    fn queue_combat_attack_triggers(
        &mut self,
        attacks: &[TableAttack],
        pay: impl Fn(PermanentRef) -> bool,
    ) {
        self.queue_owned_opposing_attacks(attacks);
        for attack in attacks {
            let attacker = attack.attacker;
            let body = self.players[attacker.controller as usize]
                .battlefield
                .iter_mut()
                .find(|body| body.id == attacker.id);
            if let Some(body) = body
                && body.card.exert_for_extra_combat
                && !body.exerted_this_turn
                && let Some(source) = super::control::Visit::of(body)
                && pay(attacker)
            {
                body.exert(attacker.controller);
                self.stack.trigger(
                    attacker.controller,
                    super::StackItem::ExertExtraCombat(attacker.controller, source),
                );
            }
        }
        let table = self.table.is_some();
        let modifiers = self.source_trigger_modifiers(&[]);
        self.queue_attack_explorers(attacks, &modifiers);
        let token_destination = |attack: TableAttack| {
            if table || matches!(attack.defender, CombatDefender::Battle { .. }) {
                super::tokens::AttackingDestination::InheritTable(attack.defender)
            } else {
                super::tokens::AttackingDestination::Inherit
            }
        };
        for controller in self.turn_order() {
            if !self.players[controller as usize].has_combat_token_trigger {
                continue;
            }
            for host in &self.players[controller as usize].battlefield {
                let Some(rule) = host.card.typed_attack_tokens else {
                    continue;
                };
                for &attack in attacks {
                    let attacker = attack.attacker;
                    if self.players[attacker.controller as usize]
                        .battlefield
                        .iter()
                        .any(|body| body.id == attacker.id && body.card.has_type(rule.subtype))
                    {
                        self.pending_triggers[controller as usize].extend(std::iter::repeat_n(
                            super::StackItem::AttackingTokens(super::tokens::AttackingTokens {
                                optional: true,
                                source: PermanentRef {
                                    controller,
                                    id: host.id,
                                },
                                edition: host.card.edition,
                                attacker: attacker.controller,
                                effect: rule.effect,
                                destination: token_destination(attack),
                            }),
                            modifiers.count(controller, host),
                        ));
                    }
                }
            }
        }
        for active in self.turn_players() {
            let own: Vec<_> = attacks
                .iter()
                .copied()
                .filter(|attack| attack.attacker.controller == active)
                .collect();
            if own.is_empty() {
                continue;
            }
            let battlefield = &self.players[active as usize].battlefield;
            let indices: Vec<_> = own
                .iter()
                .filter_map(|attack| battlefield.iter().position(|b| b.id == attack.attacker.id))
                .collect();
            let ids: Vec<_> = own.iter().map(|attack| attack.attacker.id).collect();
            for (id, instances) in self.training_attackers(active, &indices) {
                if let Some(host) = battlefield.iter().find(|b| b.id == id) {
                    self.stack.trigger_n(
                        active,
                        super::StackItem::PutPlusCounters(active, id, 1),
                        usize::from(instances) * modifiers.count(active, host),
                    );
                }
            }
            for attack in &own {
                let Some(attacker) = self.players[active as usize]
                    .battlefield
                    .iter()
                    .find(|body| body.id == attack.attacker.id)
                else {
                    continue;
                };
                for &count in &attacker.card.annihilator {
                    self.stack.trigger_n(
                        active,
                        super::StackItem::Annihilator(attack.defender.player(), count),
                        modifiers.count(active, attacker),
                    );
                }
            }
            for host in &self.players[active as usize].battlefield {
                if let Some(draw) = host.card.draw_for_chosen_type_attack
                    && let Some(ty) = host.chosen_creature_type()
                {
                    let matching = indices
                        .iter()
                        .filter(|&&index| battlefield[index].card.has_type(ty))
                        .count();
                    self.stack.trigger_n(
                        active,
                        super::StackItem::Draw(active, draw),
                        matching * modifiers.count(active, host),
                    );
                }
                if let [attack] = attacks {
                    if host.card.room.is_some()
                        && let Some(attacker) = self.players[active as usize]
                            .battlefield
                            .iter()
                            .find(|b| b.id == attack.attacker.id)
                    {
                        for ability in host.card.open_room_abilities() {
                            if let super::rooms::Ability::AttackAlone { power } = ability
                                && let Some(visit) = super::control::Visit::of(attacker)
                            {
                                self.stack.trigger_n(
                                    active,
                                    super::StackItem::AloneDeathtouch(visit, power),
                                    modifiers.count(active, host),
                                );
                            }
                        }
                    }
                    for _ in 0..host.exalted_instances() {
                        self.stack.trigger_n(
                            active,
                            super::StackItem::ModifyStats(active, attack.attacker.id, 1, 1),
                            modifiers.count(active, host),
                        );
                    }
                }
                if let Some(amount) = host.card.damage_per_attacking_creature {
                    let source = super::damage::DamageSource::permanent(active, host);
                    for attack in &own {
                        let trigger = match attack.defender {
                            CombatDefender::Player(defender) => {
                                super::StackItem::DamagePlayer(defender, amount, source)
                            }
                            CombatDefender::Planeswalker(defender) => {
                                super::StackItem::DamageAttackedWalker(
                                    defender.controller,
                                    defender.id,
                                    amount,
                                    source,
                                )
                            }
                            CombatDefender::Battle { .. } => continue,
                        };
                        self.stack
                            .trigger_n(active, trigger, modifiers.count(active, host));
                    }
                }
            }
            for &attack in own.iter().rev() {
                let id = attack.attacker.id;
                let Some(b) = self.players[active as usize]
                    .battlefield
                    .iter()
                    .find(|body| body.id == id)
                else {
                    continue;
                };
                let count = modifiers.count(active, b);
                if b.card.optional_attack_tap {
                    use super::targeted_permanents::{CombatEffect, Pending};
                    let mut pending = Pending::combat(active, b, CombatEffect::OptionalTap);
                    if pending.announce_target(self) {
                        self.stack.trigger_n(
                            active,
                            super::StackItem::TargetedPermanents(pending),
                            count,
                        );
                    }
                }
                if let Some(visit) = super::control::Visit::of(b) {
                    self.stack.trigger_n(
                        active,
                        super::StackItem::StickerAttack(
                            active,
                            visit,
                            crate::sticker::AttackEffect::BattleCry,
                        ),
                        count.saturating_mul(usize::from(b.keywords().battle_cry)),
                    );
                    use super::targeted_permanents::{CombatEffect, Pending};
                    let keywords = b.keywords();
                    for (effect, instances) in [
                        (CombatEffect::Mentor, keywords.mentor),
                        (
                            CombatEffect::Provoke(attack.defender.player()),
                            keywords.provoke,
                        ),
                    ] {
                        if instances != 0 {
                            let mut pending = Pending::combat(active, b, effect);
                            if pending.announce_target(self) {
                                self.stack.trigger_n(
                                    active,
                                    super::StackItem::TargetedPermanents(pending),
                                    count.saturating_mul(usize::from(instances)),
                                );
                            }
                        }
                    }
                    if b.card.attack_draw_to_withdraw {
                        self.stack.trigger_n(
                            active,
                            super::StackItem::DrawToWithdraw(active, visit),
                            count,
                        );
                    }
                    if b.card.name_sticker_attack {
                        self.stack.trigger_n(
                            active,
                            super::StackItem::StickerAttackLetter(visit),
                            count,
                        );
                    }
                    for mut item in b.sticker_attack_triggers(active, visit) {
                        if let super::StackItem::TargetedPermanents(ref mut pending) = item
                            && !pending.announce_target(self)
                        {
                            continue;
                        }
                        self.stack.trigger_n(active, item, count);
                    }
                }
                let abilities = b.card.tap_creatures.as_deref();
                if abilities.is_some_and(|a| a.attack_loot) {
                    self.stack
                        .trigger_n(active, super::StackItem::CombatLoot(active), count);
                }
                let saddled_token = abilities
                    .filter(|_| b.saddled)
                    .and_then(|a| a.saddled_token);
                let mut ordinary_tokens = b.card.attack_tokens;
                if b.card.tokens_enter_attacking
                    && let Some(effect) = ordinary_tokens.take()
                {
                    self.stack.trigger_n(
                        active,
                        super::StackItem::AttackingTokens(super::tokens::AttackingTokens {
                            source: attack.attacker,
                            edition: b.card.edition,
                            attacker: active,
                            effect,
                            optional: false,
                            destination: token_destination(attack),
                        }),
                        count,
                    );
                }
                for effect in [ordinary_tokens, saddled_token].into_iter().flatten() {
                    self.stack.trigger_n(
                        active,
                        super::StackItem::Tokens(active, b.card.edition, effect, 0),
                        count,
                    );
                }
                if let Some(rule) = b.card.attack_graveyard {
                    let pending = super::entry_card_choice::GraveyardTrigger::new(
                        active,
                        active,
                        super::control::Visit::of(b),
                        rule,
                    );
                    self.pending_triggers[active as usize].extend(std::iter::repeat_n(
                        super::StackItem::EntryGraveyard(pending),
                        count,
                    ));
                }
                let defending = attack.defender.player();
                if let Some(cards) = b.card.attack_mill
                    && let Some(target) = [defending, active]
                        .into_iter()
                        .find(|&s| !self.players[s as usize].protected_until_next_turn)
                {
                    self.stack.trigger_n(
                        active,
                        super::StackItem::AttackMill {
                            source: id,
                            target,
                            count: cards,
                        },
                        count,
                    );
                }
                if let Some(rule) = b.card.prepare_on_attack
                    && rule.condition(&self.players[active as usize])
                    && let Some(source) = super::control::Visit::of(b)
                {
                    self.stack.trigger_n(
                        active,
                        super::StackItem::Prepare(active, source, rule),
                        count,
                    );
                }
                if let Some(&rule) = b.card.attach_on_attack.as_deref()
                    && let Some(pending) =
                        super::targeted_permanents::Pending::attach(active, b, b, rule)
                {
                    self.pending_triggers[active as usize].extend(std::iter::repeat_n(
                        super::StackItem::TargetedPermanents(pending),
                        count,
                    ));
                }
                if let Some(trigger) = b.card.attack_trigger {
                    if trigger == super::AttackTrigger::ProtectOtherAttackers {
                        if let Some(source) = super::control::Visit::of(b) {
                            self.stack.trigger_n(
                                active,
                                super::StackItem::ProtectOtherAttackers(source),
                                count,
                            );
                        }
                        continue;
                    }
                    if let super::AttackTrigger::TargetCounters {
                        count: counters,
                        attacking_only,
                    } = trigger
                    {
                        use super::targeted_permanents::Pending;
                        self.pending_triggers[active as usize].extend(std::iter::repeat_n(
                            super::StackItem::TargetedPermanents(
                                Pending::counters(active, b, counters)
                                    .with_attacking_only(attacking_only),
                            ),
                            count,
                        ));
                        continue;
                    }
                    if trigger == super::AttackTrigger::GiveAnotherAttackerFlying {
                        if let Some(target) = self.flying_target(active, id, b.card.colors, &ids) {
                            self.stack.trigger_n(
                                active,
                                super::StackItem::GrantAttackerFlying(
                                    active,
                                    target,
                                    b.card.colors,
                                ),
                                count,
                            );
                        }
                        continue;
                    }
                    self.stack.trigger_n(
                        active,
                        super::StackItem::Attack(
                            active,
                            id,
                            defending,
                            trigger,
                            pay(attack.attacker),
                        ),
                        count,
                    );
                }
            }
        }
        for (controller, attacker, count) in self
            .attacking_counter_triggers(attacks.iter().map(|attack| attack.attacker), &modifiers)
        {
            self.stack.trigger_n(
                controller,
                super::StackItem::DoubleAttackerCounters(controller, attacker),
                count,
            );
        }
        if self.observes_attack_declarations() {
            self.queue_declared_attack_tokens(attacks);
        }
    }

    pub(super) fn resolve_exert_extra_combat(&mut self, seat: Seat, source: super::control::Visit) {
        for body in &mut self.players[seat as usize].battlefield {
            if body.card.has_type("Creature") && super::control::Visit::of(body) != Some(source) {
                body.set_tapped_by_effect(false, &mut self.events);
            }
        }
        self.extra_combats = self.extra_combats.saturating_add(1);
    }

    pub(super) fn protect_other_attackers(&mut self, source: super::control::Visit) {
        self.last_effect_timestamp += 1;
        let stamp = self.last_effect_timestamp;
        for player in &mut self.players {
            for body in &mut player.battlefield {
                if body.is_attacking()
                    && body.power_toughness().is_some()
                    && super::control::Visit::of(body) != Some(source)
                {
                    body.grant_until_cleanup(
                        super::ability_loss::TemporaryKeyword::Indestructible,
                        stamp,
                    );
                }
            }
        }
    }

    fn assign_attackers(
        &mut self,
        declared: &[usize],
        defenders: &[(usize, CombatDefender)],
    ) -> Result<Vec<u64>, &'static str> {
        if self.phase != Phase::Combat
            || self.outcome != Outcome::InProgress
            || !self.stack.is_empty()
            || matches!(
                self.combat_step,
                super::CombatStep::DeclareAttackers | super::CombatStep::DeclareBlockers
            )
        {
            return Err("outside combat damage step");
        }
        let active = self.active;
        let prohibited = self.attacks_prohibited();
        if prohibited && !declared.is_empty() {
            return Err("creatures cannot attack this turn");
        }
        if self
            .combat_limit(|card| card.max_attackers)
            .is_some_and(|max| declared.len() > max)
        {
            return Err("too many attackers");
        }
        let mut ids = Vec::with_capacity(declared.len());
        let mut seen_attackers = HashSet::new();
        for &index in declared {
            if !seen_attackers.insert(index) {
                return Err("duplicate attacker");
            }
            let source = self
                .player(active)
                .battlefield
                .get(index)
                .ok_or("missing attacker")?;
            if source.power_toughness().is_none() {
                return Err("expected attacking creature");
            }
            let attacks_battle = defenders.iter().any(|&(i, defender)| {
                i == index && matches!(defender, CombatDefender::Battle { .. })
            });
            if !source.can_declare_attack()
                || !self.defender_has_attack_land(active.opponent(), source)
                || (!attacks_battle && !self.defender_permits_attacker(active.opponent(), source))
            {
                return Err("illegal attacker");
            }
            ids.push(source.id);
        }
        let mut attacking_player = declared.len();
        for (i, &(attacker, defender)) in defenders.iter().enumerate() {
            if !seen_attackers.contains(&attacker)
                || defenders[..i].iter().any(|&(other, _)| other == attacker)
                || !self.legal_combat_defender(active, defender)
            {
                return Err("invalid combat defender");
            }
            if matches!(defender, CombatDefender::Player(_)) {
                continue;
            }
            attacking_player -= 1;
            if self.attack_tax(active) == 0 {
                let body = &self.player(active).battlefield[attacker];
                if self.defender_permits_attacker(active.opponent(), body)
                    && body.attack_requirement_score(Some(active.opponent()))
                        > body.attack_requirement_score(None)
                {
                    return Err("goaded creature must attack an eligible player");
                }
            }
        }
        let payment = self
            .attack_payment_for(active, declared, attacking_player)
            .ok_or("cannot pay attack tax")?;
        if !self.meets_attack_requirements(active, declared) {
            return Err("mandatory attacker omitted");
        }
        self.combat_step = super::CombatStep::DeclareAttackers;
        for p in &mut self.players {
            for b in &mut p.battlefield {
                b.removed_from_combat = false;
                b.declared_attacker = false;
                b.declared_blocker = false;
                b.combat_defender = None;
                b.had_first_strike_step = false;
            }
        }
        for &index in declared {
            let p = &mut self.players[active as usize].battlefield[index];
            p.declared_attacker = true;
            p.attacked_this_turn = true;
            p.combat_defender = defenders
                .iter()
                .find(|&&(i, _)| i == index)
                .map(|&(_, defender)| defender);
            if !p.has_vigilance() {
                p.set_tapped(true, &mut self.events);
            }
        }
        self.spend_mana_sources(active, payment);
        Ok(ids)
    }
    /// Declare blockers and leave priority open before combat damage.
    pub fn declare_blocks(&mut self, blocks: &[Attack]) -> Result<(), &'static str> {
        self.declare_blocks_with_priority(blocks)?;
        self.finish_combat_step()
    }

    /// Declare blockers, leaving triggered abilities available for responses.
    pub fn declare_blocks_with_priority(&mut self, blocks: &[Attack]) -> Result<(), &'static str> {
        if self.seats().len() != 2 {
            return Err("block declarations on a multiplayer table require a defending player");
        }
        if self.phase != Phase::Combat
            || self.combat_step != super::CombatStep::DeclareAttackers
            || !self.stack.is_empty()
            || self.outcome != Outcome::InProgress
        {
            return Err("expected blockers after attackers and an empty stack");
        }
        let declared: HashSet<_> = self
            .player(self.active)
            .battlefield
            .iter()
            .enumerate()
            .filter(|(_, b)| b.is_attacking())
            .map(|(i, _)| i)
            .collect();
        if declared.len() != blocks.len() || declared != blocks.iter().map(|a| a.attacker).collect()
        {
            return Err("expected one block assignment for each attacker");
        }
        let mut fights = self.block_engagements(blocks, true)?;
        self.opponent_priority_action(self.active.opponent(), "Opponent declared blockers");
        self.prepare_blocks_with_priority(&mut fights)?;
        if self.outcome == Outcome::InProgress {
            self.declared_blocks = Some(fights.into());
        }
        Ok(())
    }

    pub(crate) fn pending_combat_damage(&self) -> bool {
        self.phase == Phase::Combat
            && self.combat_step == super::CombatStep::DeclareBlockers
            && self.declared_blocks.is_some()
    }

    /// Advance one step after both players pass. Damage triggers remain on the stack
    /// for players to answer before moving on to the next combat step.
    pub fn advance_combat_damage(&mut self) -> Result<(), &'static str> {
        self.advance_combat_damage_using(None)
            .map_err(super::human_combat::DamageInterrupted::message)
    }

    /// A human attacking player assigns the upcoming step's damage before either side deals it.
    /// Invalid or postponed assignments leave the game at the same priority window.
    pub fn advance_combat_damage_with(
        &mut self,
        mut ask: impl FnMut(&super::human_combat::Prompt) -> Option<super::human_combat::Answer>,
    ) -> Result<(), &'static str> {
        self.advance_combat_damage_using(Some(&mut |prompt| Ok(ask(prompt))))
            .map_err(super::human_combat::DamageInterrupted::message)
    }

    /// Replay accepted replies against the unchanged combat step until it can deal damage
    /// or needs the next answer. A null reply represents an explicit skip.
    pub(crate) fn advance_combat_damage_with_replies(
        &mut self,
        replies: &[Option<super::human_combat::Answer>],
    ) -> Result<Option<super::human_combat::Prompt>, &'static str> {
        use super::human_combat::DamageInterrupted;
        let mut replies = replies.iter();
        match self.advance_combat_damage_using(Some(&mut |prompt| {
            replies
                .next()
                .cloned()
                .ok_or_else(|| DamageInterrupted::Awaiting(prompt.clone()))
        })) {
            Ok(()) => Ok(None),
            Err(DamageInterrupted::Awaiting(prompt)) => Ok(Some(prompt)),
            Err(DamageInterrupted::Invalid(message)) => Err(message),
        }
    }

    fn advance_combat_damage_using(
        &mut self,
        ask: Option<&mut super::human_combat::Ask<'_>>,
    ) -> Result<(), super::human_combat::DamageInterrupted> {
        use super::CombatStep;
        if self.phase != Phase::Combat
            || !self.stack.is_empty()
            || self.outcome != Outcome::InProgress
        {
            return Err("expected combat priority with an empty stack".into());
        }
        let fights = self
            .declared_blocks
            .as_ref()
            .ok_or("no declared blockers")?
            .clone();
        let early = match self.combat_step {
            CombatStep::DeclareBlockers => self.has_first_strike(&fights),
            CombatStep::FirstStrikeDamage => false,
            CombatStep::Damage => {
                self.empty_mana_pools();
                self.phase = Phase::CombatEnd;
                return Ok(());
            }
            _ => return Err("expected priority after blockers or combat damage".into()),
        };
        let choices = ask
            .map(|ask| self.choose_combat_damage(&fights, early, ask))
            .transpose()?;
        self.empty_mana_pools();
        self.combat_step = if early {
            CombatStep::FirstStrikeDamage
        } else {
            CombatStep::Damage
        };
        self.damage_step(&fights, early, choices.as_ref());
        self.stack_pending_triggers();
        Ok(())
    }

    /// Both players pass after blocks. Resolve damage using the surviving combatants.
    pub fn pass_blocker_priority(&mut self) -> Result<(), &'static str> {
        if self.phase != Phase::Combat
            || self.combat_step != super::CombatStep::DeclareBlockers
            || !self.stack.is_empty()
        {
            return Err("expected priority after blockers with an empty stack");
        }
        while self.phase == Phase::Combat && self.outcome == Outcome::InProgress {
            self.advance_combat_damage()?;
            for seat in [self.active, self.active.opponent()] {
                while self.outcome == Outcome::InProgress && self.phase == Phase::Combat {
                    let Some(play) = self.preferred_retaliation(seat) else {
                        break;
                    };
                    crate::duel::apply_priority_play(self, seat, play)?;
                    self.resolve_with_responses()?;
                }
            }
            if !self.stack.is_empty() && self.outcome == Outcome::InProgress {
                self.resolve_with_responses()?;
            }
        }
        if self.outcome != Outcome::InProgress {
            self.declared_blocks = None;
            self.phase = Phase::CombatEnd;
        }
        Ok(())
    }

    pub fn finish_declared_blocks(&mut self, blocks: &[Attack]) -> Result<(), &'static str> {
        self.declare_blocks(blocks)?;
        if self.outcome == Outcome::InProgress {
            self.pass_blocker_priority()?;
        }
        Ok(())
    }
    pub(crate) fn finish_ai_blocks(&mut self, blocks: &[Attack]) -> Result<(), &'static str> {
        let fights = self.block_engagements(blocks, true)?;
        self.finish_engagements(fights, true)
    }
    pub(crate) fn flying_target(
        &self,
        seat: Seat,
        source: u64,
        colors: u8,
        ids: &[u64],
    ) -> Option<u64> {
        self.player(seat)
            .battlefield
            .iter()
            .filter(|b| {
                b.id != source && ids.contains(&b.id) && b.targetable_from(seat, seat, colors)
            })
            .max_by_key(|b| (!b.keywords().flying, b.power_toughness().map_or(0, |v| v.0)))
            .map(|b| b.id)
    }
    pub(crate) fn grant_flying_until_cleanup(&mut self, seat: Seat, id: u64) {
        self.last_effect_timestamp += 1;
        let stamp = self.last_effect_timestamp;
        if let Some(b) = self
            .player_mut(seat)
            .battlefield
            .iter_mut()
            .find(|b| b.id == id)
        {
            b.flying_granted_at = stamp;
        }
    }
    fn finish_engagements(
        &mut self,
        mut fights: Vec<Engagement>,
        use_defending_ai: bool,
    ) -> Result<(), &'static str> {
        self.prepare_blocks_with_priority(&mut fights)?;
        self.declared_blocks = Some(fights.into());
        self.finish_combat_step()?;
        if self.outcome != Outcome::InProgress {
            return Ok(());
        }
        if use_defending_ai {
            let fights = self.declared_blocks.clone().expect("block assignments");
            self.prevent_incoming_combat_damage(&fights)?;
            self.play_combat_tricks()?;
        }
        if self.outcome == Outcome::InProgress {
            self.pass_blocker_priority()?;
        }
        Ok(())
    }

    fn has_first_strike(&self, fights: &[Engagement]) -> bool {
        let active = self.active;
        let defender = active.opponent();
        let strikes_early =
            |body: &InPlay| body.keywords().first_strike || body.keywords().double_strike;
        fights.iter().any(|f| {
            self.player(active).battlefield.iter().any(|b| {
                b.in_combat(f.attacker) && b.power_toughness().is_some() && strikes_early(b)
            }) || self.player(defender).battlefield.iter().any(|b| {
                !b.removed_from_combat
                    && f.blockers.contains(&b.id)
                    && b.power_toughness().is_some()
                    && strikes_early(b)
            })
        })
    }

    fn collect_block_ability_triggers<'b>(
        &self,
        attacking: Seat,
        attacker: &InPlay<'a>,
        blockers: impl Iterator<Item = (Seat, &'b InPlay<'a>)>,
        modifiers: &super::trigger_sources::Sources<'a>,
        seen_bushido: &mut HashSet<super::card_identity::CardId>,
        triggers: &mut [Vec<super::StackItem<'a>>; Seat::MAX],
    ) where
        'a: 'b,
    {
        use super::{StackItem, control::Visit};
        let mut blockers = blockers.peekable();
        if blockers.peek().is_none() {
            return;
        }
        let mut bushido = |seat: Seat, body: &InPlay<'a>, output: &mut Vec<StackItem<'a>>| {
            let amounts = body.card.bushido.iter().copied().chain(
                body.active_ability_stickers()
                    .filter_map(|sticker| sticker.bushido),
            );
            let mut amounts = amounts.peekable();
            if amounts.peek().is_some()
                && let Some(visit) = Visit::of(body)
                && seen_bushido.insert(visit.card_id())
            {
                let copies = modifiers.count(seat, body);
                for amount in amounts {
                    let amount = i32::from(amount);
                    output.extend(std::iter::repeat_n(
                        StackItem::ModifyStatsOnVisit(visit, amount, amount),
                        copies,
                    ));
                }
            }
        };
        bushido(attacking, attacker, &mut triggers[attacking as usize]);
        if let Some(visit) = Visit::of(attacker) {
            let count = attacker
                .active_ability_stickers()
                .filter(|sticker| sticker.pump_for_blockers)
                .count();
            if count != 0 {
                triggers[attacking as usize].extend(std::iter::repeat_n(
                    StackItem::PumpForBlockers(visit),
                    count.saturating_mul(modifiers.count(attacking, attacker)),
                ));
            }
        }
        let mut shrink = attacker
            .active_ability_stickers()
            .filter_map(|sticker| sticker.blocker_pump)
            .peekable();
        let copies = if shrink.peek().is_some() {
            modifiers.count(attacking, attacker)
        } else {
            0
        };
        let shrink: Vec<_> = shrink.collect();
        for (defending, blocker) in blockers {
            bushido(defending, blocker, &mut triggers[defending as usize]);
            if !shrink.is_empty()
                && let Some(blocker) = Visit::of(blocker)
            {
                for &(power, toughness) in &shrink {
                    triggers[attacking as usize].extend(std::iter::repeat_n(
                        StackItem::ModifyStatsOnVisit(blocker, power.into(), toughness.into()),
                        copies,
                    ));
                }
            }
        }
    }

    pub(super) fn blocking_creature_count(&self, attacker: PermanentRef) -> usize {
        if self.table.is_some() {
            return self
                .table_fights()
                .iter()
                .find(|fight| fight.attack.attacker == attacker)
                .into_iter()
                .flat_map(|fight| &fight.blockers)
                .filter(|&&blocker| {
                    self.permanent_by_ref(blocker)
                        .is_some_and(InPlay::is_blocking)
                })
                .count();
        }
        self.declared_blocks
            .as_deref()
            .unwrap_or_default()
            .iter()
            .find(|fight| fight.attacker == attacker.id)
            .into_iter()
            .flat_map(|fight| &fight.blockers)
            .filter(|&&id| {
                self.permanent_by_ref(PermanentRef {
                    controller: attacker.controller.opponent(),
                    id,
                })
                .is_some_and(InPlay::is_blocking)
            })
            .count()
    }

    fn prepare_blocks_with_priority(
        &mut self,
        fights: &mut [Engagement],
    ) -> Result<(), &'static str> {
        let active = self.active;
        let defender = active.opponent();
        let mut triggers = Vec::new();
        let mut looters = Vec::new();
        let mut attacker_triggers = Vec::new();
        let mut block_ability_triggers: [Vec<_>; Seat::MAX] = Default::default();
        let mut seen_bushido = HashSet::new();
        let modifiers = self.source_trigger_modifiers(&[]);
        let team_withdrawals = self
            .player(active)
            .battlefield
            .iter()
            .filter(|b| b.card.withdraw_when_blocked == Some(Withdrawal::ControlledAttackers))
            .count();
        // Responses to attack triggers can remove would-be blockers. Such a creature
        // never blocked, unlike a blocker destroyed after blockers were declared.
        for fight in &mut *fights {
            let Some(attacker) = self
                .player(active)
                .battlefield
                .iter()
                .find(|b| b.id == fight.attacker && b.is_attacking())
            else {
                fight.blockers.clear();
                continue;
            };
            fight.blockers.retain(|id| {
                let defending = self.player(defender);
                attacker.keywords().landwalk & defending.landwalk_qualities() == 0
                    && defending.battlefield.iter().any(|b| {
                        b.id == *id && b.legal_blocker_for(attacker, self.blocking_power_limit())
                    })
            });
            if attacker.keywords().menace && fight.blockers.len() == 1 {
                fight.blockers.clear();
            }
            self.collect_block_ability_triggers(
                active,
                attacker,
                fight.blockers.iter().filter_map(|&id| {
                    self.permanent_by_ref(PermanentRef {
                        controller: defender,
                        id,
                    })
                    .map(|body| (defender, body))
                }),
                &modifiers,
                &mut seen_bushido,
                &mut block_ability_triggers,
            );
            if !fight.blockers.is_empty() {
                let withdrawals = team_withdrawals
                    + usize::from(
                        attacker.card.withdraw_when_blocked == Some(Withdrawal::SelfOnly),
                    );
                if withdrawals > 0
                    && let Some(visit) = super::control::Visit::of(attacker)
                {
                    attacker_triggers.extend(std::iter::repeat_n(
                        super::StackItem::WithdrawAttacker(visit),
                        withdrawals,
                    ));
                }
                attacker_triggers.extend(
                    attacker
                        .card
                        .afflict_abilities()
                        .map(|n| super::StackItem::ChangeLife(defender, -i32::from(n))),
                );
            }
            for id in &fight.blockers {
                let blocker = self
                    .player(defender)
                    .battlefield
                    .iter()
                    .find(|b| b.id == *id)
                    .unwrap();
                if blocker.flanking_instances() == 0 {
                    for _ in 0..attacker.flanking_instances() {
                        attacker_triggers
                            .push(super::StackItem::ModifyStats(defender, *id, -1, -1));
                    }
                }
                if blocker
                    .card
                    .tap_creatures
                    .as_ref()
                    .is_some_and(|a| a.block_loot)
                    && !looters.contains(id)
                {
                    looters.push(*id);
                }
                if attacker.card.destroy_blocker_gain_life {
                    triggers.push((active, *id, Stats::read(blocker).unwrap().toughness));
                }
                if blocker.card.destroy_attacker_gain_life {
                    triggers.push((
                        defender,
                        attacker.id,
                        Stats::read(attacker).unwrap().toughness,
                    ));
                }
            }
        }
        self.proposed_blocks = None;
        self.show_blockers(fights);
        attacker_triggers.append(&mut block_ability_triggers[active as usize]);
        self.stack.triggers(active, attacker_triggers);
        self.stack.triggers(
            defender,
            std::mem::take(&mut block_ability_triggers[defender as usize]),
        );
        for _ in looters {
            self.stack
                .trigger(defender, super::StackItem::CombatLoot(defender));
        }
        self.combat_step = super::CombatStep::DeclareBlockers;
        self.release_blocker_mana();
        // Active player's triggers enter the stack first and thus resolve last.
        triggers.sort_by_key(|(owner, _, _)| *owner == active);
        for (owner, id, toughness) in triggers {
            self.destroy_target(
                super::Target::Creature {
                    controller: owner.opponent(),
                    id,
                },
                true,
            );
            self.change_life_from_ability(owner, i32::from(toughness), owner);
            self.check_losses();
            if self.outcome != Outcome::InProgress {
                return Ok(());
            }
        }
        self.stack_pending_triggers();
        Ok(())
    }

    /// Select the player's combatants for one independently targeted pump clause.
    /// A single combatant must change the outcome of its fight to justify using the trick.
    pub fn combat_pump_targets(
        &self,
        seat: Seat,
        card: &super::Card,
        fights: &[Engagement],
    ) -> Option<Vec<super::Target>> {
        self.ranked_pump_targets(seat, card, fights, usize::MAX)
    }

    pub fn single_combat_pump_target(
        &self,
        seat: Seat,
        card: &super::Card,
        fights: &[Engagement],
    ) -> Option<super::Target> {
        self.ranked_pump_targets(seat, card, fights, 1)?
            .first()
            .copied()
    }

    fn ranked_pump_targets(
        &self,
        seat: Seat,
        card: &super::Card,
        fights: &[Engagement],
        limit: usize,
    ) -> Option<Vec<super::Target>> {
        if self.table.is_some() {
            return self.table_combat_pump_targets(seat, card, limit);
        }
        let lead = self.active;
        let opponent = lead.opponent();
        self.rank_combat_pumps(seat, card, limit, |creature| {
            if creature.controller == lead {
                let fight = fights.iter().find(|f| f.attacker == creature.id)?;
                Some(
                    fight
                        .blockers
                        .iter()
                        .map(|&id| PermanentRef {
                            controller: opponent,
                            id,
                        })
                        .collect(),
                )
            } else {
                let attackers: Vec<_> = fights
                    .iter()
                    .filter(|f| f.blockers.contains(&creature.id))
                    .map(|f| PermanentRef {
                        controller: lead,
                        id: f.attacker,
                    })
                    .collect();
                (!attackers.is_empty()).then_some(attackers)
            }
        })
    }

    /// Aim a single-target trick at one combatant in the declared attacks and blocks.
    pub fn current_combat_pump_target(&self, seat: Seat, card: &super::Card) -> Option<Target> {
        if self.phase != Phase::Combat {
            return None;
        }
        if self.table.is_none() {
            return self.single_combat_pump_target(seat, card, self.declared_blocks.as_deref()?);
        }
        self.table_combat_pump_targets(seat, card, 1)?
            .into_iter()
            .next()
    }

    fn table_combat_pump_targets(
        &self,
        seat: Seat,
        card: &super::Card,
        limit: usize,
    ) -> Option<Vec<Target>> {
        if self.combat_step != super::CombatStep::DeclareBlockers {
            return None;
        }
        self.rank_combat_pumps(seat, card, limit, |creature| {
            let fights = self.table_fights();
            if self.is_player_turn(creature.controller) {
                fights
                    .iter()
                    .find(|f| f.attack.attacker == creature)
                    .map(|f| f.blockers.clone())
            } else {
                let attackers: Vec<_> = fights
                    .iter()
                    .filter(|f| f.blockers.contains(&creature))
                    .map(|f| f.attack.attacker)
                    .collect();
                (!attackers.is_empty()).then_some(attackers)
            }
        })
    }

    fn rank_combat_pumps(
        &self,
        seat: Seat,
        card: &super::Card,
        limit: usize,
        opposition: impl Fn(PermanentRef) -> Option<Vec<PermanentRef>>,
    ) -> Option<Vec<Target>> {
        if self.needless_combat_pump(seat, card) {
            return None;
        }
        let super::modal::CombatPump {
            minimum,
            maximum,
            power,
            toughness,
        } = card.combat_pump()?;
        let maximum = maximum.min(limit);
        if maximum < minimum {
            return None;
        }
        let shrink = power <= 0 && toughness <= 0 && (power < 0 || toughness < 0);
        let mut ranked = Vec::new();
        for controller in self.seats().iter().copied().filter(|&controller| {
            if shrink {
                !self.allied(seat, controller)
            } else {
                controller == seat
            }
        }) {
            for body in &self.player(controller).battlefield {
                let creature = PermanentRef {
                    controller,
                    id: body.id,
                };
                if body.removed_from_combat || !body.targetable_from(seat, controller, card.colors)
                {
                    continue;
                }
                let Some(opposing) = opposition(creature) else {
                    continue;
                };
                let Some(value) = crate::state_evaluator::creature(body) else {
                    continue;
                };
                ranked.push((
                    !opposing.is_empty(),
                    value,
                    creature.target(),
                    body,
                    opposing,
                ));
            }
        }
        ranked.sort_by_key(|(fighting, value, ..)| std::cmp::Reverse((*fighting, *value)));
        if ranked.is_empty() || ranked.len() < minimum {
            return None;
        }
        if ranked.len().min(maximum) == 1 {
            let (_, _, _, mine, opposing) = &ranked[0];
            if let [opponent] = opposing.as_slice()
                && let Some(other) = self.permanent_by_ref(*opponent)
                && let (Some(m), Some(o)) = (Stats::read(mine), Stats::read(other))
                && !(m.keywords.first_strike
                    || m.keywords.double_strike
                    || o.keywords.first_strike
                    || o.keywords.double_strike
                    || m.deathtouch
                    || o.deathtouch
                    || m.keywords.trample)
            {
                let dies = |boost| i32::from(o.power) >= i32::from(m.toughness) + boost;
                let kills = |boost| i32::from(m.power) + boost >= i32::from(o.toughness);
                if dies(0) == dies(toughness) && kills(0) == kills(power) {
                    return None;
                }
            }
        }
        Some(
            ranked
                .into_iter()
                .take(maximum)
                .map(|(_, _, target, _, _)| target)
                .collect(),
        )
    }

    /// Once blocks are declared Forge holds a pump if every friendly combatant survives
    /// and every opponent fighting one of them is already going to die.
    pub fn needless_combat_pump(&self, seat: Seat, card: &super::Card) -> bool {
        let Some(pump) = card.combat_pump() else {
            return false;
        };
        if pump.power < 0 || pump.toughness < 0 || !self.pending_combat_damage() {
            return false;
        }
        let mut own = Vec::new();
        let mut opposing = Vec::new();
        let active = self.active;
        let opponent = active.opponent();
        let present = |side, id| {
            self.player(side)
                .battlefield
                .iter()
                .any(|b| b.in_combat(id))
        };
        for fight in self.declared_blocks.as_deref().unwrap_or_default() {
            if !present(active, fight.attacker) {
                continue;
            }
            if seat == active {
                if fight.blockers.is_empty() {
                    return false;
                }
                own.push(fight.attacker);
                opposing.extend(
                    fight
                        .blockers
                        .iter()
                        .copied()
                        .filter(|&id| present(opponent, id)),
                );
            } else {
                let before = own.len();
                own.extend(
                    fight
                        .blockers
                        .iter()
                        .copied()
                        .filter(|&id| present(opponent, id)),
                );
                if own.len() != before {
                    opposing.push(fight.attacker);
                }
            }
        }
        if own.is_empty() {
            return false;
        }
        let mut copy = self.simulation_copy(super::SimulationKind::Standard, false);
        while copy.phase == Phase::Combat && copy.outcome == Outcome::InProgress {
            if copy.advance_combat_damage().is_err() || copy.resolve_simulation_stack().is_err() {
                return false;
            }
        }
        let survives = |s, id| copy.player(s).battlefield.iter().any(|b| b.id == id);
        own.into_iter().all(|id| survives(seat, id))
            && opposing
                .into_iter()
                .all(|id| !survives(seat.opponent(), id))
    }

    pub(crate) fn declared_combat_trick(&self, seat: Seat) -> Option<crate::duel::PriorityPlay> {
        if let Some(play) = self.fog_response(seat) {
            return Some(play);
        }
        if self.table.is_some() {
            return self.table_combat_trick(seat);
        }
        let fights = self.declared_blocks.as_deref()?;
        self.preferred_combat_trick(seat, fights, &mut self.rng.clone())
    }

    pub(crate) fn choose_declared_combat_trick(
        &mut self,
        seat: Seat,
    ) -> Option<crate::duel::PriorityPlay> {
        if let Some(play) = self.fog_response(seat) {
            return Some(play);
        }
        if self.table.is_some() {
            return self.table_combat_trick(seat);
        }
        let fights = self.declared_blocks.as_deref()?;
        let mut rng = self.rng.clone();
        let play = self.preferred_combat_trick(seat, fights, &mut rng);
        self.rng = rng;
        play
    }

    fn fog_response(&self, defender: Seat) -> Option<crate::duel::PriorityPlay> {
        use super::{Effect, SimulationKind, Target, player_effect::PlayerEffect};
        use crate::duel::{PriorityPlay, apply_priority_play};
        let attacker = self.active;
        if self.table.is_some()
            || defender != attacker.opponent()
            || !self.pending_combat_damage()
            || !self.stack.is_empty()
            || self
                .players
                .iter()
                .any(|p| p.has_effect(PlayerEffect::PreventCombatDamage))
        {
            return None;
        }
        let sources: Vec<_> = self
            .instant_responses(defender)
            .filter_map(|(source, card)| {
                card.spell
                    .contains(&Effect::PreventCombatDamage)
                    .then_some(source)
            })
            .collect();
        let payable =
            |&source: &super::CastFrom| self.can_pay_ai_spell(defender, source, Target::None, 0);
        if !sources.iter().any(payable) {
            return None;
        }
        let mut baseline = self.simulation_copy(SimulationKind::Standard, true);
        baseline.pass_blocker_priority().ok()?;
        let before = self.player(defender);
        let after = baseline.player(defender);
        let threatened = baseline.outcome == Outcome::Win(attacker)
            || after.life < before.life.min(self.combat_danger_threshold(defender))
            || after.poison > before.poison.max(7)
            || sources.len() > 2 && before.life.saturating_sub(after.life) > 2;
        if !threatened {
            return None;
        }
        sources.into_iter().filter(payable).find_map(|source| {
            let play = PriorityPlay::Cast(source, Target::None);
            let mut covered = self.simulation_copy(SimulationKind::Standard, true);
            apply_priority_play(&mut covered, defender, play.clone()).ok()?;
            covered.resolve_simulation_stack().ok()?;
            covered.pass_blocker_priority().ok()?;
            let saved = covered.player(defender);
            (covered.outcome != Outcome::Win(attacker)
                && (baseline.outcome == Outcome::Win(attacker)
                    || saved.life > after.life
                    || saved.poison < after.poison))
                .then_some(play)
        })
    }

    pub(crate) fn combat_danger_threshold(&self, defender: Seat) -> i32 {
        let (low, high) = self.player(defender).danger_thresholds;
        let mut rng = crate::duel::Rng::new(self.search_seed() ^ defender as u64);
        let chance = rng.next() % 80 + 5;
        (low..high).fold(i32::from(low), |n, _| {
            n + i32::from(rng.next() % 100 < chance)
        })
    }

    fn table_combat_trick(&self, seat: Seat) -> Option<crate::duel::PriorityPlay> {
        use crate::duel::PriorityPlay;
        if self.phase != Phase::Combat || self.combat_step != super::CombatStep::DeclareBlockers {
            return None;
        }
        if let Some(play) = self
            .preferred_damage_to_attacker(seat)
            .or_else(|| self.attacking_group_pump(seat))
        {
            return Some(PriorityPlay::BoardAbility(play));
        }
        self.instant_responses(seat).find_map(|(source, card)| {
            let target = self.current_combat_pump_target(seat, card)?;
            let x = self.ai_x_for(seat, source, target);
            self.payment_from_x(seat, source, target, x, false).ok()?;
            Some(PriorityPlay::Cast(source, target))
        })
    }

    fn play_combat_tricks(&mut self) -> Result<(), &'static str> {
        for seat in [self.active, self.active.opponent()] {
            while self.outcome == Outcome::InProgress {
                let Some(action) = self.choose_declared_combat_trick(seat) else {
                    break;
                };
                crate::duel::apply_priority_play(self, seat, action)?;
                self.resolve_with_responses()?;
            }
        }
        Ok(())
    }

    fn preferred_combat_trick(
        &self,
        seat: Seat,
        fights: &[Engagement],
        rng: &mut crate::duel::Rng,
    ) -> Option<crate::duel::PriorityPlay> {
        use crate::duel::PriorityPlay;
        if let Some(play) = self
            .preferred_damage_to_attacker(seat)
            .or_else(|| self.attacking_group_pump(seat))
        {
            return Some(PriorityPlay::BoardAbility(play));
        }
        let candidate = |c: &super::Card| {
            c.channel.is_some()
                || (c.is_hand_combat_trick() && (seat == self.active || c.reinforce.is_some()))
                || c.has_type("Instant") && crate::monte_carlo::combat_trick_spell(c)
        };
        let redirection = self.preferred_redirection(seat);
        let mut morphs = self.turn_up_plays(seat).peekable();
        let power_ups = self.combat_power_ups(seat);
        let mut sacrifices = self.sacrifice_counter_plays(seat).peekable();
        let mut pumps = self.combat_self_pump_sources(seat, fights).peekable();
        let mut atogs = self
            .player(seat)
            .battlefield
            .iter()
            .filter(|b| {
                (b.card.graveyard_pump.is_some() || b.card.discard_pump.is_some())
                    && fights.iter().any(|f| {
                        if seat == self.active {
                            f.attacker == b.id
                        } else {
                            f.blockers.contains(&b.id)
                        }
                    })
                    && self.atog_activation(seat, b.id).is_some()
            })
            .map(|b| b.id)
            .peekable();
        if redirection.is_none()
            && morphs.peek().is_none()
            && pumps.peek().is_none()
            && atogs.peek().is_none()
            && sacrifices.peek().is_none()
            && power_ups.is_empty()
            && !self.player(seat).hand.iter().any(candidate)
            && !(seat == self.active
                && self
                    .player(seat)
                    .command_zone
                    .iter()
                    .any(|c| c.ninjutsu.as_ref().is_some_and(|n| n.command)))
        {
            return None;
        }
        let targets: Vec<_> = if seat == self.active {
            fights.iter().map(|f| f.attacker).collect()
        } else {
            fights
                .iter()
                .flat_map(|f| f.blockers.iter().copied())
                .collect()
        };
        let score = |mut g: Self, pumped: Option<u64>| {
            g.pass_blocker_priority().ok()?;
            // The combat benefit is damage dealt and creatures surviving. Expiring stats
            // left on a survivor do not justify activating on an already won fight.
            if let Some(id) = pumped
                && let Some(before) = self.player(seat).battlefield.iter().find(|b| b.id == id)
                && let Some(after) = g
                    .player_mut(seat)
                    .battlefield
                    .iter_mut()
                    .find(|b| b.id == id)
            {
                after.until_end_power = before.until_end_power;
                after.until_end_toughness = before.until_end_toughness;
            }
            Some((crate::duel::position_value(&g, seat), g))
        };
        let baseline = self.simulation_copy(super::SimulationKind::Standard, true);
        let (mut best, unpumped) = score(baseline.clone(), None)?;
        let mut choice = None;
        for source in &mut pumps {
            let mut sim = baseline.clone();
            // A blocked attacker may need two or more activations to kill its blocker.
            while crate::ai_timeout::check().is_ok()
                && sim.activate_self_pump(seat, source).is_ok()
                && sim.resolve_stack().is_ok()
            {
                if let Some((value, _)) = score(sim.clone(), Some(source))
                    && value > best
                {
                    best = value;
                    choice = Some(PriorityPlay::PumpSelf(source));
                }
            }
        }
        for source in &mut atogs {
            let mut sim = baseline.clone();
            let mut first = None;
            // A discard can also become part of the next graveyard payment.
            let p = sim.player(seat);
            let limit = p.hand.len() * 2 + p.graveyard.len();
            for _ in 0..limit {
                if crate::ai_timeout::check().is_err() {
                    break;
                }
                let Some(action) = sim.atog_activation(seat, source) else {
                    break;
                };
                first.get_or_insert_with(|| action.clone());
                if crate::duel::apply_priority_play(&mut sim, seat, action).is_err()
                    || sim.resolve_stack().is_err()
                {
                    break;
                }
                if let Some((value, _)) = score(sim.clone(), Some(source))
                    && value > best
                {
                    best = value;
                    choice = first.clone();
                }
            }
        }
        let mut consider = |action: PriorityPlay| {
            let pumped = match &action {
                PriorityPlay::Bloodrush { target, .. } => Some(target.id),
                _ => None,
            };
            let mut sim = baseline.clone();
            if crate::duel::apply_priority_play(&mut sim, seat, action.clone()).is_ok()
                && sim.resolve_stack().is_ok()
                && let Some((value, result)) = score(sim, pumped)
                && value > best
            {
                if let PriorityPlay::BoardAbility(play) = &action
                    && !self.should_power_up_in_combat(*play, &unpumped, &result, rng)
                {
                    return;
                }
                best = value;
                choice = Some(action);
            }
        };
        for play in power_ups
            .into_iter()
            .filter(|p| targets.contains(&p.source.id))
        {
            consider(PriorityPlay::BoardAbility(play));
        }
        if let Some(play) = redirection {
            consider(PriorityPlay::RedirectDamage(play));
        }
        for (source, victim) in sacrifices
            .filter(|(source, victim)| targets.contains(source) || targets.contains(victim))
        {
            consider(PriorityPlay::SacrificeCounters { source, victim });
        }
        for (source, payment) in morphs.filter(|(id, _)| targets.contains(id)) {
            consider(PriorityPlay::TurnFaceUp { source, payment });
        }
        if seat == self.active {
            for (i, c) in self.player(seat).command_zone.iter().enumerate() {
                if c.ninjutsu.as_ref().is_some_and(|n| n.command) {
                    for attacker in self.unblocked_attackers(seat) {
                        consider(PriorityPlay::Ninjutsu {
                            source: super::CastFrom::Command(i),
                            attacker,
                        });
                    }
                }
            }
        }
        for (index, card) in self
            .player(seat)
            .hand
            .iter()
            .enumerate()
            .filter(|(_, c)| candidate(c))
        {
            if card.channel.is_some() {
                for target in self.channel_targets(seat, index) {
                    consider(PriorityPlay::Channel { index, target });
                }
            } else if card.ninjutsu.is_some() {
                for attacker in self.unblocked_attackers(seat) {
                    consider(PriorityPlay::Ninjutsu {
                        source: super::CastFrom::Hand(index),
                        attacker,
                    });
                }
            } else if card.bloodrush.is_some() {
                for &id in &targets {
                    consider(PriorityPlay::Bloodrush {
                        index,
                        target: super::depths::PermanentRef {
                            controller: seat,
                            id,
                        },
                    });
                }
            } else if card.reinforce.is_some() {
                for &id in &targets {
                    let target = super::depths::PermanentRef {
                        controller: seat,
                        id,
                    };
                    if let Some((x, _)) = self.reinforce_size(seat, index, target) {
                        consider(PriorityPlay::Reinforce { index, target, x });
                    }
                }
            } else if card.target_clauses.is_some() {
                if let Some(recipients) = self.combat_pump_targets(seat, card, fights) {
                    let group = super::modal::ModeChoice {
                        index: 0,
                        targets: recipients.into_iter().map(|t| (t, 1)).collect(),
                    };
                    consider(PriorityPlay::TargetClauses(
                        super::CastFrom::Hand(index),
                        [group].into(),
                    ));
                }
            } else if card.combat_pump().is_some() {
                for fight in fights {
                    if let Some(target) =
                        self.single_combat_pump_target(seat, card, std::slice::from_ref(fight))
                    {
                        consider(PriorityPlay::Cast(super::CastFrom::Hand(index), target));
                    }
                }
            } else if let Some(target) = self.exile_target(seat, card) {
                let mut targets = self.alternative_spell_targets(seat, card, target, usize::MAX);
                targets.insert(0, target);
                for target in targets {
                    consider(PriorityPlay::Cast(super::CastFrom::Hand(index), target));
                }
            }
        }
        choice
    }

    fn prevent_incoming_combat_damage(
        &mut self,
        fights: &[Engagement],
    ) -> Result<(), &'static str> {
        use super::{depths::PermanentRef, vault::Action};
        let defender = self.active.opponent();
        let sources: Vec<_> = self
            .player(defender)
            .battlefield
            .iter()
            .filter(|b| b.card.vault.prevent_attacker_damage.is_some() && b.can_pay_tap_cost())
            .map(|b| PermanentRef {
                controller: defender,
                id: b.id,
            })
            .collect();
        for source in sources {
            let defending = self.player(defender);
            let mut damage = (0, None);
            let mut poison = (0, None);
            for fight in fights {
                let Some(attacker) = self
                    .player(self.active)
                    .battlefield
                    .iter()
                    .find(|b| b.in_combat(fight.attacker))
                else {
                    continue;
                };
                let target = PermanentRef {
                    controller: self.active,
                    id: attacker.id,
                };
                let action = Action::PreventAttackerDamage(target);
                let k = attacker.keywords();
                if attacker.prevent_combat_damage
                    || defending.protected_until_next_turn
                    || !fight.blockers.is_empty() && !k.trample
                    || !self.can_activate_vault_action(source, action)
                {
                    continue;
                }
                let absorbed: i32 = fight
                    .blockers
                    .iter()
                    .filter_map(|id| {
                        defending
                            .battlefield
                            .iter()
                            .find(|b| b.in_combat(*id))?
                            .power_toughness()
                            .map(|(_, t)| i32::from(t))
                    })
                    .sum();
                let power = i32::from(attacker.power_toughness().map_or(0, |(p, _)| p));
                let per_strike = (i64::from(power) - i64::from(defending.shield)).max(0) as i32;
                let strikes = 1 + i32::from(k.double_strike);
                let hit = per_strike * strikes;
                let life_loss = if k.infect { 0 } else { hit } - absorbed;
                let counters = if k.infect { hit } else { 0 }
                    + i32::from(k.toxic) * strikes * i32::from(hit > 0)
                    - absorbed;
                if life_loss > damage.0 {
                    damage = (life_loss, Some(action));
                }
                if counters > poison.0 {
                    poison = (counters, Some(action));
                }
            }
            let choice = match (damage.1, poison.1) {
                (Some(_), Some(p))
                    if i64::from(defending.life) * i64::from(poison.0)
                        < i64::from(10 - defending.poison.min(10)) * i64::from(damage.0) =>
                {
                    Some(p)
                }
                (d, p) => d.or(p),
            };
            if let Some(action) = choice {
                self.activate_vault_action(source, action)?;
                self.resolve_with_responses()?;
                if self.outcome != Outcome::InProgress {
                    break;
                }
            }
        }
        Ok(())
    }
    fn finish_combat_step(&mut self) -> Result<(), &'static str> {
        self.stack_pending_triggers();
        if !self.stack.is_empty() && self.outcome == Outcome::InProgress {
            self.resolve_with_responses()?;
        }
        self.empty_mana_pools();
        Ok(())
    }
    fn damage_step(
        &mut self,
        fights: &[Engagement],
        early: bool,
        choices: Option<&super::human_combat::CombatChoices>,
    ) {
        let active = self.active;
        let defender = active.opponent();
        self.damage_engagements(
            fights.iter().map(|fight| {
                (
                    PermanentRef {
                        controller: active,
                        id: fight.attacker,
                    },
                    None,
                    fight.blockers.iter().copied().map(|id| PermanentRef {
                        controller: defender,
                        id,
                    }),
                    !fight.blockers.is_empty(),
                )
            }),
            early,
            choices,
        );
    }

    fn damage_engagements<B>(
        &mut self,
        fights: impl IntoIterator<Item = (PermanentRef, Option<CombatDefender>, B, bool)>,
        early: bool,
        choices: Option<&super::human_combat::CombatChoices>,
    ) where
        B: IntoIterator<Item = PermanentRef>,
    {
        let mut assignments = Vec::new();
        for (attacker, defender, blockers, was_blocked) in fights {
            let active = attacker.controller;
            let Some(i) = self
                .player(active)
                .battlefield
                .iter()
                .position(|b| b.in_combat(attacker.id))
            else {
                continue;
            };
            let body = &self.player(active).battlefield[i];
            let Some(a) = Stats::read(body) else {
                continue;
            };
            let defender = defender.unwrap_or_else(|| Self::duel_combat_defender(active, body));
            if early {
                self.player_mut(active).battlefield[i].had_first_strike_step = a.strikes(true);
            }
            let mut remaining = if a.strikes(early) { a.power } else { 0 };
            let live: Vec<_> = blockers
                .into_iter()
                .filter_map(|blocker| {
                    self.player(blocker.controller)
                        .battlefield
                        .iter()
                        .position(|b| b.in_combat(blocker.id) && b.power_toughness().is_some())
                        .map(|index| (blocker, index))
                })
                .collect();
            let split = choices.and_then(|map| map.get(&attacker));
            for (pos, &(blocker, j)) in live.iter().enumerate() {
                let blocking = blocker.controller;
                let b =
                    Stats::read(&self.player(blocking).battlefield[j]).expect("blocking creature");
                if early {
                    self.player_mut(blocking).battlefield[j].had_first_strike_step =
                        b.strikes(true);
                }
                let assigned = if let Some(split) = split {
                    split.get(&Some(blocker)).copied().unwrap_or(0)
                } else if !a.keywords.trample && pos + 1 == live.len() {
                    remaining
                } else {
                    remaining.min(b.lethal_from(a.deathtouch))
                };
                if assigned > 0 {
                    assignments.push((
                        active,
                        i,
                        Target::Creature {
                            controller: blocking,
                            id: blocker.id,
                        },
                        assigned,
                    ));
                }
                remaining -= assigned;
                if b.strikes(early) && b.power > 0 {
                    assignments.push((
                        blocking,
                        j,
                        Target::Creature {
                            controller: active,
                            id: attacker.id,
                        },
                        b.power,
                    ));
                }
            }
            if remaining > 0
                && (!was_blocked || a.keywords.trample)
                && let Some(target) = defender.damage_target(self)
            {
                assignments.push((active, i, target, remaining));
            }
        }
        // All creatures assign from the same board before lifelink or damage changes its power.
        let mut counters = super::damage::DamageCounters::default();
        for (seat, source, target, amount) in assignments {
            let source_card = super::damage::DamageSource::permanent(
                seat,
                &self.player(seat).battlefield[source],
            );
            self.apply_damage(
                target,
                amount,
                true,
                source_card,
                Some(source),
                &mut counters,
            );
        }
        counters.place(self, false);
        self.check_losses();
    }
    pub(super) fn duel_combat_defender(controller: Seat, body: &InPlay) -> CombatDefender {
        body.combat_defender
            .unwrap_or(CombatDefender::Player(controller.opponent()))
    }
}

#[cfg(test)]
mod reinforce_tests {
    use super::*;
    use crate::{catalog::Catalog, duel::parse_card, game::Player};
    #[test]
    fn reinforce_lets_a_blocked_attacker_survive_and_destroy_its_blocker() {
        let db = Catalog::installed().unwrap();
        let card = |n: &str| parse_card(db.get(n).unwrap()).unwrap();
        let mut a = Player::default();
        let mut b = Player::default();
        for name in ["Grizzly Bears", "Forest", "Forest"] {
            a.put_in_play(card(name));
        }
        a.battlefield[0].summoning_sick = false;
        a.hand.push(card("Bannerhide Krushok"));
        b.put_in_play(card("Hill Giant"));
        let mut g = Game::new([a, b]);
        g.phase = Phase::Combat;
        g.begin_attacks(&[0], |_| true).unwrap();
        g.resolve_stack().unwrap();
        assert_eq!(g.player(Seat::One).hand.len(), 1);
        g.finish_ai_blocks(&[Attack {
            attacker: 0,
            blockers: vec![0],
        }])
        .unwrap();
        assert_eq!(g.player(Seat::One).battlefield[0].plus_one_counters, 2);
        assert_eq!(g.player(Seat::Two).graveyard[0].name, "Hill Giant");
        assert!(g.player(Seat::One).hand.is_empty());
    }
}
