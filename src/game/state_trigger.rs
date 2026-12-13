use super::{Game, activated::StackItem, control::Visit, depths::PermanentRef, stack::TriggerKey};

impl Game<'_> {
    pub(super) fn queue_state_sacrifices(&mut self) {
        for seat in self.turn_order() {
            let player = self.player(seat);
            if !player.seen_state_sacrifice {
                continue;
            }
            let sources: Vec<_> = player
                .battlefield
                .iter()
                .filter(|host| {
                    host.card.state_sacrifice.as_ref().is_some_and(|filter| {
                        let source = PermanentRef {
                            controller: seat,
                            id: host.id,
                        };
                        !player
                            .battlefield
                            .iter()
                            .any(|body| filter.matches(body, seat, seat, Some(source), self.turn))
                    })
                })
                .filter_map(Visit::of)
                .collect();
            for source in sources {
                let same = |item: &StackItem| {
                    matches!(item,
                    StackItem::StateSacrifice(_, visit)
                    | StackItem::MandatoryTrigger(TriggerKey::StateSacrifice(visit), _)
                    if *visit == source)
                };
                if !self.stack.has_source_trigger(same)
                    && !self.pending_triggers.iter().flatten().any(same)
                {
                    self.pending_triggers[seat as usize].push(StackItem::MandatoryTrigger(
                        TriggerKey::StateSacrifice(source),
                        Box::new(StackItem::StateSacrifice(seat, source)),
                    ));
                }
            }
        }
    }
}
