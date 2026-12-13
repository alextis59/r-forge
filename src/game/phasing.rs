//! Phasing sets permanents aside without changing zones. An indirectly phased
//! attachment returns with the permanent it followed.
use super::player_effect::PlayerEffect;
use super::{Card, Game, InPlay, Outcome, Player, Seat, depths::PermanentRef};

#[derive(Clone, Debug)]
pub(super) struct Phased<'a> {
    pub body: InPlay<'a>,
    with: Option<PermanentRef>,
    returns_normally: bool,
}

impl<'a> Player<'a> {
    pub(crate) fn is_permanent_phased_out(&self, id: u64) -> bool {
        self.phased.iter().any(|entry| entry.body.id == id)
    }

    pub fn battlefield_including_phased(&self) -> impl Iterator<Item = &InPlay<'a>> + Clone {
        let mut visible = self.battlefield.iter().peekable();
        let mut hidden = self.phased.iter().map(|p| &p.body).peekable();
        std::iter::from_fn(move || match (visible.peek(), hidden.peek()) {
            (Some(a), Some(b)) if a.id > b.id => hidden.next(),
            (Some(_), _) => visible.next(),
            _ => hidden.next(),
        })
    }

    pub(crate) fn normally_returning_permanents(&self) -> impl Iterator<Item = &InPlay<'a>> {
        self.phased
            .iter()
            .filter(|p| p.returns_normally)
            .map(|p| &p.body)
    }
}

impl InPlay<'_> {
    fn phase_parent(&self, controller: Seat) -> Option<PermanentRef> {
        self.enchanted.or_else(|| self.equipment_target(controller))
    }
}
impl Game<'_> {
    fn phase_out_tree(&mut self, source: PermanentRef, with: Option<PermanentRef>) {
        let p = &mut self.players[source.controller as usize];
        let Some(index) = p.battlefield.iter().position(|b| b.id == source.id) else {
            return;
        };
        let mut body = p.battlefield.remove(index);
        for item in self
            .stack
            .iter_mut()
            .chain(self.pending_triggers.iter_mut().flatten())
        {
            item.remember_damage_source(source.controller, &body);
        }
        body.remove_from_combat();
        let position = p.phased.partition_point(|p| p.body.id < source.id);
        p.phased.insert(
            position,
            Phased {
                body,
                with,
                returns_normally: true,
            },
        );
        let root = with.unwrap_or(source);
        for controller in self.seat_order_from(source.controller) {
            while let Some(b) = self
                .player(controller)
                .battlefield
                .iter()
                .find(|b| b.phase_parent(controller) == Some(source))
            {
                self.phase_out_tree(
                    PermanentRef {
                        controller,
                        id: b.id,
                    },
                    Some(root),
                );
            }
        }
    }

    // An attachment selected along with its host phases indirectly regardless of target order.
    fn phase_selected(&mut self, controller: Seat, selected: &[u64]) {
        let mut roots = Vec::new();
        let length: usize = self.players.iter().map(|p| p.battlefield.len()).sum();
        for &id in selected {
            let mut parent = self
                .player(controller)
                .battlefield
                .iter()
                .find(|b| b.id == id)
                .and_then(|b| b.phase_parent(controller));
            let mut indirect = false;
            for _ in 0..length {
                let Some(host) = parent else {
                    break;
                };
                if host.controller == controller && selected.contains(&host.id) {
                    indirect = true;
                    break;
                }
                parent = self
                    .player(host.controller)
                    .battlefield
                    .iter()
                    .find(|b| b.id == host.id)
                    .and_then(|b| b.phase_parent(host.controller));
            }
            if !indirect {
                roots.push(PermanentRef { controller, id });
            }
        }
        for source in roots {
            self.phase_out_tree(source, None);
        }
    }

    fn phase_in_tree(&mut self, root: PermanentRef) {
        for controller in self.seat_order_from(root.controller) {
            let p = self.player_mut(controller);
            for i in (0..p.phased.len()).rev() {
                let phased = &p.phased[i];
                if (controller == root.controller && phased.body.id == root.id)
                    || phased.with == Some(root)
                {
                    let body = p.phased.remove(i).body;
                    p.has_ability_grants |= body.before_ability_grants.is_some();
                    let index = p.battlefield.partition_point(|b| b.id < body.id);
                    p.battlefield.insert(index, body);
                }
            }
        }
    }
    pub(super) fn phasing_entry_target(&self, caster: Seat, colors: u8) -> Option<PermanentRef> {
        [caster.opponent(), caster]
            .into_iter()
            .find_map(|controller| {
                let body = self
                    .player(controller)
                    .battlefield
                    .iter()
                    .filter(|b| b.targetable_from(caster, controller, colors))
                    .max_by_key(|b| {
                        let value = crate::state_evaluator::creature(b).unwrap_or(0);
                        if controller == caster { -value } else { value }
                    })?;
                Some(PermanentRef {
                    controller,
                    id: body.id,
                })
            })
    }

    fn legal_phase_target(&self, caster: Seat, target: PermanentRef, colors: u8) -> bool {
        self.player(target.controller)
            .battlefield
            .iter()
            .any(|b| b.id == target.id && b.targetable_from(caster, target.controller, colors))
    }

    pub fn choose_phasing_entry_target(
        &mut self,
        target: PermanentRef,
    ) -> Result<(), &'static str> {
        let Some(super::StackItem::PhaseUntilLeaves { actor, colors, .. }) = self.stack.announced()
        else {
            return Err("expected a linked phasing trigger");
        };
        if !self.legal_phase_target(*actor, target, *colors) {
            return Err("illegal phasing target");
        }
        self.stack.revise_targets(|item| {
            let super::StackItem::PhaseUntilLeaves { target: t, .. } = item else {
                unreachable!()
            };
            *t = target;
        });
        Ok(())
    }

    pub(super) fn phase_until_source_leaves(
        &mut self,
        actor: Seat,
        source: PermanentRef,
        target: PermanentRef,
        colors: u8,
    ) {
        let Some(host) = self
            .player(source.controller)
            .battlefield
            .iter()
            .find(|b| b.id == source.id)
        else {
            return;
        };
        let edition = host.card.edition;
        if !self.legal_phase_target(actor, target, colors) {
            return;
        }
        self.phase_out_in_resolution(target);
        self.set_normal_phase_return(target, false)
            .expect("direct phase");
        self.set_player_effect(
            actor,
            PlayerEffect::PhaseUntilLeaves { source, target },
            true,
            edition,
        );
    }

    pub(super) fn release_phased_by(&mut self, leaving: PermanentRef) {
        while let Some((actor, target)) = [Seat::One, Seat::Two].into_iter().find_map(|seat| {
            self.player(seat)
                .command_zone
                .iter()
                .find_map(|c| match c.player_effect {
                    Some(PlayerEffect::PhaseUntilLeaves { source, target })
                        if source == leaving =>
                    {
                        Some((seat, target))
                    }
                    _ => None,
                })
        }) {
            self.set_player_effect(
                actor,
                PlayerEffect::PhaseUntilLeaves {
                    source: leaving,
                    target,
                },
                false,
                "???",
            );
            let p = &mut self.players[target.controller as usize];
            if let Some(phased) = p
                .phased
                .iter_mut()
                .find(|p| p.body.id == target.id && p.with.is_none())
            {
                phased.body.set_tapped(true, &mut self.events);
                self.phase_in_tree(target);
                self.finish_phasing();
            }
        }
    }

    fn forget_phased_in(&mut self, target: PermanentRef) {
        for p in &mut self.players {
            p.command_zone.retain(|c| !matches!(c.player_effect, Some(PlayerEffect::PhaseUntilLeaves {target: t, ..}) if t == target));
        }
    }

    pub(super) fn phase_all_controlled(&mut self, seat: Seat) {
        let ids = self
            .player(seat)
            .battlefield
            .iter()
            .map(|b| b.id)
            .collect::<Vec<_>>();
        self.phase_selected(seat, &ids);
        self.finish_phasing();
    }
    pub(super) fn phase_controlled_nonlands(
        &mut self,
        seat: Seat,
        spell: &Card,
        targets: &[PermanentRef],
    ) {
        let p = self.player_mut(seat);
        let legal: Vec<_> = p
            .battlefield
            .iter()
            .filter(|b| {
                targets.contains(&PermanentRef {
                    controller: seat,
                    id: b.id,
                }) && b.controlled_spell_target(spell)
            })
            .map(|b| b.id)
            .collect();
        self.phase_selected(seat, &legal);
        self.finish_phasing();
    }

    pub fn phase_out(&mut self, source: PermanentRef) -> Result<(), &'static str> {
        if self.outcome != Outcome::InProgress
            || !self
                .player(source.controller)
                .battlefield
                .iter()
                .any(|b| b.id == source.id)
        {
            return Err("permanent unavailable for phasing");
        }
        self.phase_out_in_resolution(source);
        self.check_losses();
        Ok(())
    }

    pub(super) fn phase_out_in_resolution(&mut self, source: PermanentRef) {
        self.phase_out_tree(source, None);
        self.finish_phasing();
    }

    /// Some effects specify an event that releases the permanent instead of its normal untap.
    pub fn set_normal_phase_return(
        &mut self,
        source: PermanentRef,
        normal: bool,
    ) -> Result<(), &'static str> {
        let phased = self
            .player_mut(source.controller)
            .phased
            .iter_mut()
            .find(|p| p.body.id == source.id && p.with.is_none())
            .ok_or("expected a directly phased-out permanent")?;
        phased.returns_normally = normal;
        for attached in self
            .players
            .iter_mut()
            .flat_map(|p| &mut p.phased)
            .filter(|p| p.with == Some(source))
        {
            attached.returns_normally = normal;
        }
        Ok(())
    }

    pub fn phase_in(&mut self, source: PermanentRef) -> Result<(), &'static str> {
        if self.outcome != Outcome::InProgress
            || !self
                .player(source.controller)
                .phased
                .iter()
                .any(|p| p.body.id == source.id && p.with.is_none())
        {
            return Err("expected a directly phased-out permanent");
        }
        self.phase_in_tree(source);
        self.forget_phased_in(source);
        self.finish_phasing();
        self.check_losses();
        Ok(())
    }

    fn finish_phasing(&mut self) {
        self.refresh_conditional_characteristics();
        self.refresh_room_types();
        self.refresh_damage_rules();
        self.refresh_land_types();
        self.refresh_reflected_mana();
        for p in &mut self.players {
            p.refresh_granted_haste();
        }
    }

    pub(super) fn phase_before_untap(&mut self, seat: Seat) {
        let p = self.player(seat);
        if p.phased.is_empty() && !p.has_phasing {
            return;
        }
        let incoming: Vec<_> = p
            .phased
            .iter()
            .filter(|p| p.with.is_none() && p.returns_normally)
            .map(|p| p.body.id)
            .collect();
        let outgoing: Vec<_> = p
            .battlefield
            .iter()
            .filter(|b| b.card.keywords.phasing)
            .map(|b| b.id)
            .collect();
        if incoming.is_empty() && outgoing.is_empty() {
            return;
        }
        self.phase_selected(seat, &outgoing);
        for id in incoming {
            self.phase_in_tree(PermanentRef {
                controller: seat,
                id,
            });
            self.forget_phased_in(PermanentRef {
                controller: seat,
                id,
            });
        }
        self.finish_phasing();
    }
}

impl Phased<'_> {
    pub(super) fn same_checkpoint(&self, other: &Self) -> bool {
        self.with == other.with
            && self.returns_normally == other.returns_normally
            && self.body.same_checkpoint(&other.body)
    }
}
