//! Each instance of ward triggers once for an opposing stack object that targets its permanent.
use super::{
    Game, InPlay, ManaCost, ResolutionChoice, Restrictions, Seat, StackItem, Target,
    control::Visit, depths::PermanentRef,
};
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Cost {
    pub mana: u16,
    pub life: u16,
    pub discard: u16,
}
impl Cost {
    pub(crate) fn parse(text: &str) -> Result<Self, String> {
        let mut cost = Self::default();
        for part in text.split_whitespace() {
            if let Some(n) = part
                .strip_prefix("PayLife<")
                .and_then(|v| v.strip_suffix('>'))
            {
                cost.life = cost
                    .life
                    .checked_add(n.parse().map_err(|_| "invalid ward life cost")?)
                    .ok_or("ward life cost overflow")?;
            } else if let Some(n) = part
                .strip_prefix("Discard<")
                .and_then(|v| v.strip_suffix("/Card>"))
            {
                cost.discard = cost
                    .discard
                    .checked_add(n.parse().map_err(|_| "invalid ward discard cost")?)
                    .ok_or("ward discard cost overflow")?;
            } else {
                cost.mana = cost
                    .mana
                    .checked_add(
                        part.parse()
                            .map_err(|_| format!("unsupported ward cost {part}"))?,
                    )
                    .ok_or("ward mana cost overflow")?;
            }
        }
        if text.trim().is_empty() {
            return Err("empty ward cost".into());
        }
        Ok(cost)
    }
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct Source {
    pub permanent: PermanentRef,
    pub visit: Visit,
    pub cost: Cost,
    pub opponents: u8,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct Pending {
    pub subject: Target,
    pub payer: Seat,
    pub cost: Cost,
}

impl InPlay<'_> {
    pub fn ward_costs(&self) -> impl Iterator<Item = Cost> + '_ {
        self.card
            .printed_ward
            .as_deref()
            .unwrap_or_default()
            .iter()
            .copied()
            .chain(
                self.active_ability_stickers()
                    .filter_map(|sticker| sticker.ward),
            )
            .chain(std::iter::repeat_n(
                Cost {
                    mana: 1,
                    ..Default::default()
                },
                usize::from(self.anthem_bonus.ward_one),
            ))
            .chain(std::iter::repeat_n(
                Cost {
                    life: 2,
                    ..Default::default()
                },
                usize::from(self.anthem_bonus.ward_life_two),
            ))
    }
}
impl Game<'_> {
    pub(super) fn refresh_target_sources(&mut self) {
        if !self
            .players
            .iter()
            .any(|p| p.seen_ward || p.seen_target_triggers)
        {
            return;
        }
        let modifiers = self.source_trigger_modifiers(&[]);
        let mut sources = Vec::new();
        let mut target_sources = Vec::new();
        for &controller in self.seats() {
            let opponents = self
                .opponents(controller)
                .fold(0, |mask, seat| mask | (1 << seat as u8));
            for b in &self.player(controller).battlefield {
                if let Some(visit) = Visit::of(b) {
                    let permanent = PermanentRef {
                        controller,
                        id: b.id,
                    };
                    let count = modifiers.count(controller, b);
                    let rules = b
                        .card
                        .target_triggers
                        .as_deref()
                        .unwrap_or_default()
                        .iter()
                        .copied()
                        .chain(
                            b.active_ability_stickers()
                                .filter_map(|sticker| sticker.heroic),
                        );
                    target_sources.extend(rules.map(|rule| super::target_trigger::Source {
                        permanent,
                        visit,
                        damage: super::damage::DamageSource::permanent(controller, b),
                        rule,
                        opponents,
                        copies: count,
                    }));
                    sources.extend(b.ward_costs().flat_map(|cost| {
                        std::iter::repeat_n(
                            Source {
                                permanent,
                                visit,
                                cost,
                                opponents,
                            },
                            count,
                        )
                    }));
                }
            }
        }
        if sources != self.stack.ward_sources {
            self.stack.ward_sources = sources;
        }
        if target_sources != self.stack.target_sources {
            self.stack.target_sources = target_sources;
        }
    }

    /// Decline with None. To pay, select any required discards by hand index.
    pub fn resolve_ward(&mut self, discards: Option<&[usize]>) -> Result<(), &'static str> {
        if !matches!(self.stack.last(), Some(StackItem::Ward(_))) {
            return Err("expected a ward trigger");
        }
        let mut copy = self.clone();
        copy.resolve_top_choices(ResolutionChoice::Ward(discards), None)?;
        self.commit_game_copy(copy);
        Ok(())
    }

    pub(super) fn finish_ward(
        &mut self,
        ward: Pending,
        choice: ResolutionChoice,
    ) -> Result<(), &'static str> {
        if !self.stack.targets().any(|(_, t)| t == ward.subject) {
            return Ok(());
        }
        let pay = match choice {
            ResolutionChoice::Ward(None) => false,
            ResolutionChoice::Ward(Some(_)) => true,
            _ => {
                self.target_can_be_countered(ward.subject)
                    && (ward.cost.life == 0
                        || self
                            .player(ward.payer)
                            .life
                            .saturating_sub(i32::from(ward.cost.life))
                            >= 4
                        || self.loss_prevented(ward.payer))
            }
        };
        if pay {
            let count = usize::from(ward.cost.discard);
            let default;
            let discard = if let ResolutionChoice::Ward(Some(ids)) = choice {
                ids
            } else {
                default = self.optional_discard_payment(ward.payer, count);
                &default
            };
            let p = self.player(ward.payer);
            let possible = discard.len() == count
                && p.can_pay_life(i32::from(ward.cost.life))
                && discard
                    .iter()
                    .enumerate()
                    .all(|(i, id)| *id < p.hand.len() && !discard[..i].contains(id));
            if let Some(plan) = possible
                .then(|| {
                    p.pay_ability(
                        ManaCost::ZERO,
                        u32::from(ward.cost.mana),
                        Restrictions {
                            reserved_life: i32::from(ward.cost.life),
                            protected_discards: discard,
                            ..Default::default()
                        },
                    )
                })
                .flatten()
            {
                let indices: Vec<_> = discard.iter().map(|&i| i - plan.exiles_before(i)).collect();
                self.spend_mana_sources(ward.payer, plan);
                self.change_life(ward.payer, -i32::from(ward.cost.life));
                self.discard_cards(ward.payer, count, &indices)?;
                return Ok(());
            }
            if matches!(choice, ResolutionChoice::Ward(_)) {
                return Err("cannot pay ward cost");
            }
        }
        self.counter_stack_target(ward.subject);
        Ok(())
    }
}

impl StackItem<'_> {
    pub(super) fn targets_permanent(&self, r: PermanentRef, visit: Visit, actor: Seat) -> bool {
        if let Self::DonateCreature(pending) = self {
            return pending.creature() == Some(visit);
        }
        let t = r.target();
        match self {
            Self::Spell(s) => s.recipients().any(|recipient| recipient == t),
            Self::Damage(aim, ..) | Self::Prevent(aim, ..) => *aim == t,
            Self::EntryDamage(e) => e.target == t,
            Self::UndercityRoom(room) => room.targets(visit),
            Self::DividedCreatureDamage(_, shares) => shares.iter().any(|(aim, _)| *aim == t),
            Self::TriggeredModes(e) => e
                .choices
                .iter()
                .flatten()
                .any(|mode| mode.targets.iter().any(|&(target, _)| target == t)),
            Self::EntryPump(e) => e.target == r,
            Self::BoardAbility(e) => e.targets.iter().any(|aim| aim == r),
            Self::UpkeepCopy(e) => e.target == visit,
            Self::TargetedPermanents(e) => e.targets.contains(&visit),
            Self::AttachmentTransfer(e) => e.targets(visit),
            Self::Airbend(e) => e.targets_visit(visit),
            Self::DoorTargets(e) => e.targets.contains(&visit),
            Self::StunTargets(e) => e.chosen.contains(&visit),
            Self::ArtifactControl(e) => e.target == visit,
            Self::ArtifactRecursion(e) => {
                e.action.method == super::artifact_recursion::Method::Welder
                    && e.action.artifact == r
            }
            Self::Loyalty(e) => e.targets_visit(visit),
            Self::Retaliation(e) => e.target == r,
            Self::Channel(e) => e.target == Some(r),
            Self::ZoneCounters(e) => e.target == r,
            Self::Bloodrush(e) => e.target == r,
            Self::FadeExile(e) => e.target == r,
            Self::PhaseUntilLeaves { target, .. } => *target == r,
            Self::ExileUntilLeaves { seat, target, .. } => {
                seat.opponent() == r.controller && *target == r.id
            }
            Self::CounterLandAction(e) => {
                matches!(e.action,super::depths::Action::Wipe(p)|super::depths::Action::CopyLand(p)|super::depths::Action::DestroyLand(p) if p==r)
            }
            Self::VaultAction(e) => {
                matches!(e.action,super::vault::Action::Untap(p)|super::vault::Action::MakeUnblockable(p)|super::vault::Action::PreventAttackerDamage(p) if p==r)
            }
            Self::SplitDamage(e) => e.targets_permanent(r),
            Self::CauldronCounter(e, id) => e.source.controller == r.controller && *id == r.id,
            Self::TargetedLifeCounter(e) => e.target == visit,
            Self::Modular(e) => e.target == Some(visit),
            Self::Blink(e) => e.targets(visit),
            Self::Equip { target, .. } => *target == r,
            Self::GrantAttackerFlying(_, id, _) => actor == r.controller && *id == r.id,
            _ => false,
        }
    }
}
