use crate::game::{
    Card, CombatStep, Game, InPlay, Outcome, Phase, PlayerResult, Seat, StackItem, Target,
    depths::PermanentRef,
    human_combat::{Answer, DamageInterrupted, Prompt, TableAsk},
};
use std::{
    collections::{BTreeMap, HashSet},
    sync::Arc,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CombatDefender {
    Player(Seat),
    Planeswalker(PermanentRef),
    Battle {
        battle: PermanentRef,
        protector: Seat,
    },
}

impl CombatDefender {
    pub(in crate::game) fn player(self) -> Seat {
        match self {
            Self::Player(seat) => seat,
            Self::Planeswalker(card) => card.controller,
            Self::Battle { protector, .. } => protector,
        }
    }

    pub(in crate::game) fn damage_target(self, game: &Game) -> Option<Target> {
        if !matches!(self, Self::Battle { .. })
            && game.player_result(self.player()) != Some(PlayerResult::Playing)
        {
            return None;
        }
        match self {
            Self::Player(seat) => Some(Target::Player(seat)),
            Self::Planeswalker(card) => game
                .permanent_by_ref(card)
                .filter(|card| card.is_planeswalker() && !card.removed_from_combat())
                .map(|_| Target::Creature {
                    controller: card.controller,
                    id: card.id,
                }),
            Self::Battle { battle, .. } => game
                .permanent_by_ref(battle)
                .filter(|card| card.is_battle() && !card.removed_from_combat())
                .map(|_| Target::Creature {
                    controller: battle.controller,
                    id: battle.id,
                }),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct TableAttack {
    pub attacker: PermanentRef,
    pub defender: CombatDefender,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct TableBlock {
    pub attacker: PermanentRef,
    pub blocker: PermanentRef,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct TableEngagement {
    pub(crate) attack: TableAttack,
    pub(crate) blockers: Vec<PermanentRef>,
}

struct AttackRequirements {
    defenders: [usize; Seat::MAX],
}

impl AttackRequirements {
    fn pair(&self, attacker: Seat, defender: Seat) -> u16 {
        if self.defenders[defender as usize] == 0 {
            return 0;
        }
        1 << (attacker as usize * Seat::MAX + defender as usize)
    }

    fn target_score(&self, mut pairs: u16) -> usize {
        let mut score = 0;
        while pairs != 0 {
            score += self.defenders[pairs.trailing_zeros() as usize % Seat::MAX];
            pairs &= pairs - 1;
        }
        score
    }

    fn score(&self, game: &Game, attacks: &[TableAttack]) -> usize {
        let pairs = attacks.iter().fold(0, |mask, attack| {
            mask | self.pair(attack.attacker.controller, attack.defender.player())
        });
        self.target_score(pairs)
            + attacks
                .iter()
                .map(|attack| {
                    let player = match attack.defender {
                        CombatDefender::Player(seat) => Some(seat),
                        CombatDefender::Planeswalker(_) | CombatDefender::Battle { .. } => None,
                    };
                    game.permanent_by_ref(attack.attacker)
                        .map_or(0, |body| body.attack_requirement_score(player))
                })
                .sum::<usize>()
    }
}

impl Game<'_> {
    pub(in crate::game) fn combat_limit(
        &self,
        limit: impl Fn(&Card) -> Option<u16>,
    ) -> Option<usize> {
        self.players
            .iter()
            .flat_map(|player| &player.battlefield)
            .filter_map(|body| limit(&body.card))
            .min()
            .map(usize::from)
    }

    pub(in crate::game) fn clear_table_combat(&mut self) {
        if let Some(table) = &mut self.table {
            table.combat = None;
        }
    }

    fn table_combat_step(&self, step: CombatStep) -> Result<(), &'static str> {
        if self.table.is_none()
            || self.phase != Phase::Combat
            || self.combat_step != step
            || self.outcome != Outcome::InProgress
            || !self.stack.is_empty()
            || self.stack.needs_priority_trigger_order()
        {
            return Err("not at the requested multiplayer combat step");
        }
        Ok(())
    }

    pub(super) fn shares_combat_with(&self, a: Seat, b: Seat) -> bool {
        a == b || self.shared_partner(a) == Some(b)
    }

    pub(crate) fn table_fights(&self) -> &[TableEngagement] {
        self.table
            .as_ref()
            .and_then(|table| table.combat.as_deref())
            .map_or(&[], Vec::as_slice)
    }

    pub(in crate::game) fn append_table_attackers(&mut self, attacks: Vec<TableAttack>) {
        if let Some(fights) = self.table.as_mut().and_then(|table| table.combat.as_mut()) {
            Arc::make_mut(fights).extend(attacks.into_iter().map(|attack| TableEngagement {
                attack,
                blockers: Vec::new(),
            }));
        }
    }

    pub(super) fn defender_permits_attacker(&self, defender: Seat, attacker: &InPlay) -> bool {
        !self.player(defender).battlefield.iter().any(|body| {
            body.card
                .cant_attack_controller_by_type
                .is_some_and(|ty| attacker.card.has_type(ty))
        })
    }

    pub(crate) fn defender_has_attack_land(&self, defender: Seat, attacker: &InPlay) -> bool {
        let required = attacker.card.attack_requires_defender_land;
        required == 0 || self.player(defender).landwalk_qualities() & required == required
    }

    pub(super) fn legal_combat_defender(&self, attacker: Seat, defender: CombatDefender) -> bool {
        self.opponents(attacker).any(|s| s == defender.player())
            && match defender {
                CombatDefender::Player(_) => true,
                CombatDefender::Planeswalker(card) => self
                    .permanent_by_ref(card)
                    .is_some_and(InPlay::is_planeswalker),
                CombatDefender::Battle { battle, protector } => self
                    .permanent_by_ref(battle)
                    .is_some_and(|body| body.battle_protector() == Some(protector)),
            }
    }

    pub(super) fn battle_defenders(
        &self,
        protector: Seat,
    ) -> impl Iterator<Item = CombatDefender> + '_ {
        self.playing_seats()
            .filter(move |&controller| self.player(controller).seen_battle)
            .flat_map(move |controller| {
                let player = self.player(controller);
                player.battlefield.iter().filter_map(move |body| {
                    (body.battle_protector() == Some(protector)).then_some(CombatDefender::Battle {
                        battle: PermanentRef {
                            controller,
                            id: body.id,
                        },
                        protector,
                    })
                })
            })
    }

    /// Validate one combined attack, with a specific defending player or planeswalker
    /// for each creature and a separate pool of resources for each attacking player.
    fn table_attack_payments(
        &self,
        attacks: &[TableAttack],
    ) -> Result<[Option<crate::game::PaymentPlan>; Seat::MAX], &'static str> {
        self.table_combat_step(CombatStep::Begin)?;
        let maximum = self
            .combat_limit(|card| card.max_attackers)
            .unwrap_or(usize::MAX);
        if attacks.len() > maximum || (!attacks.is_empty() && self.attacks_prohibited()) {
            return Err("too many attackers");
        }
        if self.attacks_prohibited() || maximum == 0 {
            return Ok(std::array::from_fn(|_| None));
        }
        let mut seen = HashSet::new();
        let mut declared: [_; Seat::MAX] = std::array::from_fn(|_| Vec::new());
        let mut taxes = [0usize; Seat::MAX];
        for &attack in attacks {
            let seat = attack.attacker.controller;
            if !self.is_player_turn(seat)
                || !seen.insert(attack.attacker)
                || !self.legal_combat_defender(seat, attack.defender)
            {
                return Err("illegal attacker or defender");
            }
            let index = self
                .player(seat)
                .battlefield
                .iter()
                .position(|body| {
                    body.id == attack.attacker.id
                        && body.can_declare_attack()
                        && self.defender_has_attack_land(attack.defender.player(), body)
                        && (matches!(attack.defender, CombatDefender::Battle { .. })
                            || self.defender_permits_attacker(attack.defender.player(), body))
                })
                .ok_or("illegal attacker")?;
            declared[seat as usize].push(index);
            if let CombatDefender::Player(defender) = attack.defender {
                taxes[seat as usize] += self.attack_tax_from(defender);
            }
        }
        self.check_table_attack_requirements(attacks, maximum)?;
        let mut payments = std::array::from_fn(|_| None);
        for seat in self.turn_players() {
            let used = &declared[seat as usize];
            payments[seat as usize] = Some(
                self.attack_payment_with_tax(seat, used, taxes[seat as usize])
                    .ok_or("cannot pay attack tax")?,
            );
        }
        Ok(payments)
    }

    fn check_table_attack_requirements(
        &self,
        attacks: &[TableAttack],
        maximum: usize,
    ) -> Result<(), &'static str> {
        let requirements = self.attack_requirements();
        let actual = requirements.score(self, attacks);
        let required = self.required_attack_plan(maximum, &requirements);
        if requirements.score(self, &required) > actual {
            return Err("the declaration omits an attack requirement");
        }
        Ok(())
    }

    fn attack_requirements(&self) -> AttackRequirements {
        let mut defenders = [0; Seat::MAX];
        for &seat in self.seats() {
            defenders[seat as usize] = self
                .player(seat)
                .battlefield
                .iter()
                .filter(|body| body.card.opponent_must_attack)
                .count();
        }
        AttackRequirements { defenders }
    }

    pub(super) fn required_table_attackers(&self, maximum: usize) -> Vec<TableAttack> {
        self.required_attack_plan(maximum, &self.attack_requirements())
    }

    fn required_attack_plan(
        &self,
        maximum: usize,
        requirements: &AttackRequirements,
    ) -> Vec<TableAttack> {
        let candidates: Vec<_> = self
            .turn_players()
            .flat_map(|seat| {
                self.player(seat)
                    .battlefield
                    .iter()
                    .filter(|body| body.can_declare_attack())
                    .filter_map(move |body| {
                        let mandatory = body.must_attack();
                        let targets: Vec<_> = self
                            .opponents(seat)
                            .filter_map(|defending| {
                                let pair = requirements.pair(seat, defending);
                                if !self.defender_has_attack_land(defending, body)
                                    || !mandatory && pair == 0
                                {
                                    return None;
                                }
                                let defender = if self.defender_permits_attacker(defending, body) {
                                    self.free_combat_defender(defending)?
                                } else {
                                    self.battle_defenders(defending).next()?
                                };
                                let player = matches!(defender, CombatDefender::Player(_))
                                    .then_some(defending);
                                Some((pair, defender, body.attack_requirement_score(player)))
                            })
                            .collect();
                        (!targets.is_empty()).then_some((
                            PermanentRef {
                                controller: seat,
                                id: body.id,
                            },
                            targets,
                        ))
                    })
            })
            .collect();
        if candidates.is_empty() || maximum == 0 {
            return Vec::new();
        }
        // For each legal set of attacker-controller/defending-player pairs, retain
        // the plan satisfying the most creature-specific requirements.
        let track_count = maximum < candidates.len();
        let mut best = BTreeMap::from([((0, 0), (0, Vec::new()))]);
        for (attacker, targets) in candidates {
            let previous = best.clone();
            for ((count, covered), (score, plan)) in previous {
                if count >= maximum {
                    continue;
                }
                for &(pair, defender, mandatory) in &targets {
                    if mandatory == 0 && pair & !covered == 0 {
                        continue;
                    }
                    let key = (count + usize::from(track_count), covered | pair);
                    let score = score + mandatory;
                    if best.get(&key).is_none_or(|(existing, _)| *existing < score) {
                        let mut plan = plan.clone();
                        plan.push(TableAttack { attacker, defender });
                        best.insert(key, (score, plan));
                    }
                }
            }
        }
        best.into_iter()
            .max_by_key(|((_, pairs), (score, plan))| {
                (
                    score + requirements.target_score(*pairs),
                    std::cmp::Reverse(plan.len()),
                )
            })
            .map_or_else(Vec::new, |(_, (_, plan))| plan)
    }

    pub(super) fn free_combat_defender(&self, seat: Seat) -> Option<CombatDefender> {
        if self.attack_tax_from(seat) == 0 {
            return Some(CombatDefender::Player(seat));
        }
        self.player(seat)
            .battlefield
            .iter()
            .find(|body| body.is_planeswalker())
            .map(|body| {
                CombatDefender::Planeswalker(PermanentRef {
                    controller: seat,
                    id: body.id,
                })
            })
            .or_else(|| self.battle_defenders(seat).next())
    }

    pub fn validate_table_attackers(&self, attacks: &[TableAttack]) -> Result<(), &'static str> {
        self.table_attack_payments(attacks).map(|_| ())
    }

    /// Declare the whole attack simultaneously, then give players priority.
    pub fn declare_table_attackers(&mut self, attacks: &[TableAttack]) -> Result<(), &'static str> {
        self.declare_table_attackers_with(attacks, |_| true)
    }

    /// Declare attackers with an explicit choice for each optional attack cost.
    pub fn declare_table_attackers_with(
        &mut self,
        attacks: &[TableAttack],
        pay: impl Fn(PermanentRef) -> bool,
    ) -> Result<(), &'static str> {
        let payments = self.table_attack_payments(attacks)?;
        self.reset_table_priority();
        if attacks.is_empty() {
            self.release_blocker_mana();
            self.phase = Phase::CombatEnd;
            return Ok(());
        }
        for player in &mut self.players {
            for body in &mut player.battlefield {
                body.removed_from_combat = false;
                body.declared_attacker = false;
                body.declared_blocker = false;
                body.combat_defender = None;
                body.had_first_strike_step = false;
            }
        }
        self.table.as_mut().expect("multiplayer combat").combat = Some(Arc::new(
            attacks
                .iter()
                .copied()
                .map(|attack| TableEngagement {
                    attack,
                    blockers: Vec::new(),
                })
                .collect(),
        ));
        self.combat_step = CombatStep::DeclareAttackers;
        for attack in attacks {
            let body = self.players[attack.attacker.controller as usize]
                .battlefield
                .iter_mut()
                .find(|body| body.id == attack.attacker.id)
                .expect("validated attacker");
            body.declared_attacker = true;
            body.attacked_this_turn = true;
            body.combat_defender = Some(attack.defender);
            if !body.has_vigilance() {
                body.set_tapped(true, &mut self.events);
            }
        }
        self.stack.collect_priority_triggers();
        for (seat, payment) in Seat::ALL.into_iter().zip(payments) {
            if let Some(payment) = payment {
                self.spend_mana_sources(seat, payment);
            }
        }
        self.queue_combat_attack_triggers(attacks, pay);
        self.check_losses();
        self.place_priority_triggers();
        Ok(())
    }

    fn table_attack_on(&self, attacker: PermanentRef) -> Option<TableAttack> {
        self.table_fights()
            .iter()
            .find(|fight| fight.attack.attacker == attacker)
            .map(|fight| fight.attack)
            .filter(|_| {
                self.permanent_by_ref(attacker)
                    .is_some_and(InPlay::is_attacking)
            })
    }

    pub fn table_player_is_attacked(&self, seat: Seat) -> bool {
        self.table_fights().iter().any(|fight| {
            self.shares_combat_with(seat, fight.attack.defender.player())
                && self.table_attack_on(fight.attack.attacker).is_some()
        })
    }

    pub fn can_block_at_table(&self, block: TableBlock) -> bool {
        let Some(attack) = self.table_attack_on(block.attacker) else {
            return false;
        };
        let Some(attacker) = self.permanent_by_ref(block.attacker) else {
            return false;
        };
        self.shares_combat_with(block.blocker.controller, attack.defender.player())
            && self.player_result(block.blocker.controller) == Some(PlayerResult::Playing)
            && self.permanent_by_ref(block.blocker).is_some_and(|blocker| {
                blocker.legal_blocker_for(attacker, self.blocking_power_limit())
            })
            && attacker.keywords().landwalk
                & self.player(block.blocker.controller).landwalk_qualities()
                == 0
    }

    fn table_block_plan(
        &self,
    ) -> Option<(
        super::super::block_requirements::Plan,
        Vec<PermanentRef>,
        Vec<PermanentRef>,
    )> {
        let attackers = self
            .table_fights()
            .iter()
            .map(|fight| fight.attack.attacker);
        if !self.has_block_requirements(attackers.clone()) {
            return None;
        }
        let attackers: Vec<_> = attackers.collect();
        let blockers: Vec<_> = self
            .playing_seats()
            .flat_map(|seat| {
                self.player(seat)
                    .battlefield
                    .iter()
                    .filter(|body| body.power_toughness().is_some())
                    .map(move |body| PermanentRef {
                        controller: seat,
                        id: body.id,
                    })
            })
            .collect();
        let plan = self.plan_required_blocks(&attackers, &blockers, |attacker, blocker| {
            self.can_block_at_table(TableBlock { attacker, blocker })
        });
        Some((plan, attackers, blockers))
    }

    fn table_block_score(&self, blocks: &[TableBlock]) -> usize {
        let mut covered = HashSet::new();
        blocks
            .iter()
            .map(|block| {
                self.block_requirement_score(block.attacker, block.blocker)
                    + if covered.insert(block.attacker) {
                        self.first_block_weight(block.attacker)
                    } else {
                        0
                    }
            })
            .sum()
    }

    pub(super) fn complete_table_block_plan(&self, chosen: Vec<TableBlock>) -> Vec<TableBlock> {
        let Some((plan, attackers, blockers)) = self.table_block_plan() else {
            return chosen;
        };
        if plan.score <= self.table_block_score(&chosen) {
            return chosen;
        }
        let mut groups = vec![Vec::new(); attackers.len()];
        for block in chosen {
            if let Some(attacker) = attackers.iter().position(|&a| a == block.attacker)
                && let Some(blocker) = blockers.iter().position(|&b| b == block.blocker)
            {
                groups[attacker].push(blocker);
            }
        }
        plan.complete(&mut groups);
        attackers
            .into_iter()
            .zip(groups)
            .flat_map(|(attacker, group)| {
                group
                    .into_iter()
                    .map(|index| TableBlock {
                        attacker,
                        blocker: blockers[index],
                    })
                    .collect::<Vec<_>>()
            })
            .collect()
    }

    fn table_block_engagements(
        &self,
        blocks: &[TableBlock],
        complete: bool,
    ) -> Result<Vec<TableEngagement>, &'static str> {
        self.table_combat_step(CombatStep::DeclareAttackers)?;
        let max = self
            .combat_limit(|card| card.max_blockers)
            .unwrap_or(usize::MAX);
        if blocks.len() > max {
            return Err("too many blockers");
        }
        let mut fights = self.table_fights().to_vec();
        let mut seen = HashSet::new();
        for &block in blocks {
            if !seen.insert(block.blocker) || !self.can_block_at_table(block) {
                return Err("illegal blocker");
            }
            fights
                .iter_mut()
                .find(|fight| fight.attack.attacker == block.attacker)
                .expect("validated block")
                .blockers
                .push(block.blocker);
        }
        if complete
            && fights.iter().any(|fight| {
                fight.blockers.len() == 1
                    && self
                        .permanent_by_ref(fight.attack.attacker)
                        .is_some_and(|body| body.keywords().menace)
            })
        {
            return Err("menace requires two blockers");
        }
        if complete
            && let Some((plan, _, _)) = self.table_block_plan()
            && plan.score > 0
            && self.table_block_score(blocks) < plan.score
        {
            return Err("required block omitted");
        }
        Ok(fights)
    }

    /// Check a partial declaration while teammates can still assign more blockers.
    pub fn validate_table_block_draft(&self, blocks: &[TableBlock]) -> Result<(), &'static str> {
        self.table_block_engagements(blocks, false).map(|_| ())
    }

    /// Collect each attacked player's assignments. An illegal combined block is
    /// declared again, with the rejection available to the controllers.
    pub fn collect_table_blockers(
        &mut self,
        mut choose: impl FnMut(
            Seat,
            &[TableBlock],
            Option<&'static str>,
        ) -> Result<Vec<TableBlock>, &'static str>,
    ) -> Result<(), &'static str> {
        self.table_combat_step(CombatStep::DeclareAttackers)?;
        let defenders = self
            .turn_order()
            .filter(|&seat| self.table_player_is_attacked(seat))
            .collect::<Vec<_>>();
        let mut rejection = None;
        loop {
            let mut blocks = Vec::new();
            for &seat in &defenders {
                let chosen = choose(seat, &blocks, rejection)?;
                if chosen.iter().any(|block| block.blocker.controller != seat) {
                    return Err("blocker is controlled by another player");
                }
                blocks.extend(chosen);
            }
            match self.declare_table_blockers(&blocks) {
                Ok(()) => return Ok(()),
                Err(reason) => rejection = Some(reason),
            }
        }
    }

    pub fn declare_table_blockers(&mut self, blocks: &[TableBlock]) -> Result<(), &'static str> {
        let fights = Arc::new(self.table_block_engagements(blocks, true)?);
        self.reset_table_priority();
        self.stack.collect_priority_triggers();
        self.combat_step = CombatStep::DeclareBlockers;
        for block in blocks {
            self.player_mut(block.blocker.controller)
                .battlefield
                .iter_mut()
                .find(|body| body.id == block.blocker.id)
                .expect("validated block")
                .declared_blocker = true;
        }
        let mut block_ability_triggers: [Vec<_>; Seat::MAX] = Default::default();
        let mut seen_bushido = HashSet::new();
        let modifiers = self.source_trigger_modifiers(&[]);
        for fight in fights.iter() {
            if fight.blockers.is_empty() {
                continue;
            }
            let Some(attacker) = self.permanent_by_ref(fight.attack.attacker) else {
                continue;
            };
            let controller = fight.attack.attacker.controller;
            self.collect_block_ability_triggers(
                controller,
                attacker,
                fight.blockers.iter().filter_map(|&reference| {
                    self.permanent_by_ref(reference)
                        .map(|body| (reference.controller, body))
                }),
                &modifiers,
                &mut seen_bushido,
                &mut block_ability_triggers,
            );
            let defender = fight.attack.defender.player();
            let afflict: Vec<_> = attacker
                .card
                .afflict_abilities()
                .map(|amount| StackItem::ChangeLife(defender, -i32::from(amount)))
                .collect();
            self.stack.triggers(controller, afflict);
        }
        for seat in self.turn_order() {
            self.stack.triggers(
                seat,
                std::mem::take(&mut block_ability_triggers[seat as usize]),
            );
        }
        self.table.as_mut().expect("multiplayer combat").combat = Some(fights);
        self.release_blocker_mana();
        self.check_losses();
        self.place_priority_triggers();
        Ok(())
    }

    pub(in crate::game) fn advance_table_combat(&mut self) -> Result<(), &'static str> {
        match self.combat_step {
            CombatStep::Begin => self.declare_table_attackers(&[]),
            CombatStep::DeclareAttackers => Err("declare the multiplayer blockers"),
            _ => self
                .advance_table_damage_using(None)
                .map_err(crate::game::human_combat::DamageInterrupted::message),
        }
    }

    /// Assign damage in one multiplayer combat step. Each choice is routed to the
    /// controller of the creature assigning it.
    pub fn advance_table_combat_damage_with(
        &mut self,
        mut choose: impl FnMut(Seat, &Prompt) -> Option<Answer>,
    ) -> Result<(), &'static str> {
        self.advance_table_damage_using(Some(&mut |seat, prompt| Ok(choose(seat, prompt))))
            .map_err(DamageInterrupted::message)
    }

    fn advance_table_damage_using(
        &mut self,
        ask: Option<&mut TableAsk<'_>>,
    ) -> Result<(), DamageInterrupted> {
        self.table_combat_step(self.combat_step)?;
        let fights = self
            .table
            .as_ref()
            .and_then(|table| table.combat.clone())
            .ok_or("no declared multiplayer blockers")?;
        let early = match self.combat_step {
            CombatStep::DeclareBlockers => fights.iter().any(|fight| {
                std::iter::once(fight.attack.attacker)
                    .chain(fight.blockers.iter().copied())
                    .filter_map(|creature| self.permanent_by_ref(creature))
                    .filter(|body| !body.removed_from_combat())
                    .filter_map(super::Stats::read)
                    .any(|stats| stats.strikes(true))
            }),
            CombatStep::FirstStrikeDamage => false,
            CombatStep::Damage => {
                self.empty_mana_pools();
                self.reset_table_priority();
                self.phase = Phase::CombatEnd;
                return Ok(());
            }
            _ => return Err("expected multiplayer priority after blockers or damage".into()),
        };
        let choices = ask
            .map(|ask| self.choose_damage_by_controller(&fights, early, ask))
            .transpose()?;
        self.empty_mana_pools();
        self.reset_table_priority();
        self.stack.collect_priority_triggers();
        self.combat_step = if early {
            CombatStep::FirstStrikeDamage
        } else {
            CombatStep::Damage
        };
        self.damage_engagements(
            fights.iter().map(|fight| {
                (
                    fight.attack.attacker,
                    Some(fight.attack.defender),
                    fight.blockers.iter().copied(),
                    !fight.blockers.is_empty(),
                )
            }),
            early,
            choices.as_ref(),
        );
        self.stack_pending_triggers();
        self.place_priority_triggers();
        Ok(())
    }
}
