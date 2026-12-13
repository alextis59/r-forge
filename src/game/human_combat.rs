//! Human controller decisions for combat damage. Views identify physical cards, while
//! the engine uses battlefield object references that change when a permanent reenters.
use super::{Game, Seat, card_identity::CardId, depths::PermanentRef};
use std::collections::{HashMap, VecDeque};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Defender {
    Player(Seat),
    Card(CardId),
    Battle(CardId),
}
#[derive(Clone, Copy, Debug)]
pub struct Assignment<'a> {
    pub source: PermanentRef,
    pub blockers: &'a [PermanentRef],
    pub remaining_attackers: usize,
    pub damage: u16,
    pub defender: Option<Defender>,
    pub override_order: bool,
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Prompt {
    pub attacker: CardId,
    pub blockers: Vec<CardId>,
    pub damage: u16,
    pub defender: Option<Defender>,
    pub override_order: bool,
    pub may_skip: bool,
}
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum View {
    Card(CardId),
    /// Forge's special defender card view with ID -1.
    Defender,
}
/// Both an absent key and the dedicated defender view identify the defender.
pub type Answer = HashMap<Option<View>, u16>;
pub type Distribution = HashMap<Option<PermanentRef>, u16>;
pub(super) type Ask<'a> = dyn FnMut(&Prompt) -> Result<Option<Answer>, DamageInterrupted> + 'a;
pub(super) type TableAsk<'a> =
    dyn FnMut(Seat, &Prompt) -> Result<Option<Answer>, DamageInterrupted> + 'a;
pub(super) type CombatChoices = HashMap<PermanentRef, Distribution>;

pub(super) enum DamageInterrupted {
    Invalid(&'static str),
    Awaiting(Prompt),
}

impl From<&'static str> for DamageInterrupted {
    fn from(message: &'static str) -> Self {
        Self::Invalid(message)
    }
}

impl DamageInterrupted {
    pub(super) fn message(self) -> &'static str {
        match self {
            Self::Invalid(message) => message,
            Self::Awaiting(_) => "combat damage assignment postponed",
        }
    }
}

impl Game<'_> {
    pub fn assign_combat_damage(
        &self,
        request: Assignment<'_>,
        ask: impl FnOnce(&Prompt) -> Option<Answer>,
    ) -> Result<Option<Distribution>, &'static str> {
        self.request_combat_damage(request, |prompt| Ok(ask(prompt)))
            .map_err(DamageInterrupted::message)
    }

    fn request_combat_damage(
        &self,
        request: Assignment<'_>,
        ask: impl FnOnce(&Prompt) -> Result<Option<Answer>, DamageInterrupted>,
    ) -> Result<Option<Distribution>, DamageInterrupted> {
        let source = self
            .permanent_by_ref(request.source)
            .ok_or("missing damage source")?;
        let divides = source.card.script.lines().any(|line| line.trim() ==
            "K:You may assign CARDNAME's combat damage divided as you choose among defending player and/or any number of creatures they control.");
        let tramples_walker = matches!(request.defender, Some(Defender::Card(_)))
            && source
                .card
                .script
                .lines()
                .any(|line| line.trim() == "K:Trample:Planeswalker");
        let needs_prompt = source.keywords().trample && request.defender.is_some()
            || request.blockers.len() > 1
            || divides && request.override_order && !request.blockers.is_empty()
            || tramples_walker;
        if !needs_prompt {
            return Ok(Some(HashMap::from([(
                request.blockers.first().copied(),
                request.damage,
            )])));
        }
        let views: Vec<_> = request
            .blockers
            .iter()
            .map(|&b| {
                self.permanent_by_ref(b)
                    .and_then(|b| b.card.game_id)
                    .ok_or("missing combat damage recipient")
            })
            .collect::<Result<_, _>>()?;
        let prompt = Prompt {
            attacker: source.card.game_id.ok_or("missing damage source ID")?,
            blockers: views,
            damage: request.damage,
            defender: request.defender,
            override_order: request.override_order,
            may_skip: source.declared_attacker
                && !source.removed_from_combat
                && request.remaining_attackers > 1,
        };
        let Some(answer) = ask(&prompt)? else {
            return Ok(None);
        };
        let mut assignments = HashMap::new();
        for (view, amount) in answer {
            let recipient = match view {
                Some(View::Card(id)) => {
                    let Some(i) = prompt.blockers.iter().position(|b| *b == id) else {
                        continue;
                    };
                    Some(request.blockers[i])
                }
                Some(View::Defender) | None => None,
            };
            assignments.insert(recipient, amount);
        }
        Ok(Some(assignments))
    }

    pub(super) fn choose_combat_damage(
        &self,
        fights: &[super::Engagement],
        early: bool,
        ask: &mut Ask<'_>,
    ) -> Result<CombatChoices, DamageInterrupted> {
        let active = self.active;
        let defending = active.opponent();
        let fights: Vec<_> = fights
            .iter()
            .filter_map(|fight| {
                let attacker = PermanentRef {
                    controller: active,
                    id: fight.attacker,
                };
                let body = self.permanent_by_ref(attacker)?;
                Some(super::combat::TableEngagement {
                    attack: super::TableAttack {
                        attacker,
                        defender: Self::duel_combat_defender(active, body),
                    },
                    blockers: fight
                        .blockers
                        .iter()
                        .map(|&id| PermanentRef {
                            controller: defending,
                            id,
                        })
                        .collect(),
                })
            })
            .collect();
        self.choose_damage_by_controller(&fights, early, &mut |_, prompt| ask(prompt))
    }

    pub(super) fn choose_damage_by_controller(
        &self,
        fights: &[super::combat::TableEngagement],
        early: bool,
        ask: &mut TableAsk<'_>,
    ) -> Result<CombatChoices, DamageInterrupted> {
        let mut choices = HashMap::new();
        let mut attackers: VecDeque<_> = fights.iter().collect();
        let mut skipped = 0;
        while let Some(fight) = attackers.pop_front() {
            let source = fight.attack.attacker;
            let Some(body) = self
                .permanent_by_ref(source)
                .filter(|b| !b.removed_from_combat)
            else {
                continue;
            };
            let Some(stats) = super::combat::Stats::read(body) else {
                continue;
            };
            if !stats.strikes(early) || stats.power == 0 {
                continue;
            }
            let blockers: Vec<_> = fight
                .blockers
                .iter()
                .copied()
                .filter(|&r| {
                    self.permanent_by_ref(r)
                        .is_some_and(|b| !b.removed_from_combat && b.power_toughness().is_some())
                })
                .collect();
            if blockers.is_empty() {
                continue;
            }
            let remaining = 1 + attackers.len();
            let request = Assignment {
                source,
                blockers: &blockers,
                remaining_attackers: remaining,
                damage: stats.power,
                defender: match fight.attack.defender {
                    super::CombatDefender::Planeswalker(walker) => self
                        .permanent_by_ref(walker)
                        .filter(|b| b.is_planeswalker() && !b.removed_from_combat)
                        .and_then(|b| b.card.game_id)
                        .map(Defender::Card),
                    super::CombatDefender::Player(seat) => Some(Defender::Player(seat)),
                    super::CombatDefender::Battle { battle, .. } => self
                        .permanent_by_ref(battle)
                        .filter(|b| b.is_battle() && !b.removed_from_combat)
                        .and_then(|b| b.card.game_id)
                        .map(Defender::Battle),
                },
                override_order: true,
            };
            let Some(split) =
                self.request_combat_damage(request, |prompt| ask(source.controller, prompt))?
            else {
                skipped += 1;
                if skipped >= remaining {
                    return Err("combat damage assignment postponed".into());
                }
                attackers.push_back(fight);
                continue;
            };
            skipped = 0;
            if split.values().map(|n| u64::from(*n)).sum::<u64>() != u64::from(stats.power) {
                return Err("assign all combat damage".into());
            }
            if split.get(&None).copied().unwrap_or(0) > 0
                && (!stats.keywords.trample
                    || blockers.iter().any(|&r| {
                        let b = self.permanent_by_ref(r).expect("live blocker");
                        let stats = super::combat::Stats::read(b).expect("blocking creature");
                        split.get(&Some(r)).copied().unwrap_or(0)
                            < stats.lethal_from(body.has_deathtouch())
                    }))
            {
                return Err("assign lethal damage to each blocker before trampling".into());
            }
            choices.insert(source, split);
        }
        Ok(choices)
    }
}
