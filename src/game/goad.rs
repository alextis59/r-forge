use super::{
    Card, EntryAction, Game, GameLogEntry, InPlay, PlayerChoice, ResolutionChoice, Seat, StackItem,
    control::Visit, counters::EntryOrigin,
};

pub(super) type RecipientChooser<'c> = dyn Fn(&Card<'_>, &[Seat]) -> Seat + 'c;

impl InPlay<'_> {
    pub fn is_goaded_by(&self, player: Seat) -> bool {
        self.goaded_by & (1 << player as usize) != 0
    }

    pub(super) fn attack_requirement_score(&self, player: Option<Seat>) -> usize {
        let avoid = player.map_or(0, |seat| {
            (self.goaded_by & !(1 << seat as usize)).count_ones()
        });
        usize::from(self.has_ordinary_attack_requirement())
            + self.goaded_by.count_ones() as usize
            + avoid as usize
    }
}

impl Game<'_> {
    /// Choose a different opponent for each creature put onto the battlefield by the trigger.
    pub fn resolve_goad_recipients(
        &mut self,
        choose: impl Fn(&Card<'_>, &[Seat]) -> Seat,
    ) -> Result<(), &'static str> {
        if !matches!(
            self.stack.last(),
            Some(StackItem::Entry { trigger, .. })
                if trigger.action == EntryAction::RevealCreaturesAndGiveToOpponents
        ) {
            return Err("expected a trigger that goads and gives away creatures");
        }
        let mut next = self.clone();
        if let Err(error) =
            next.resolve_top_choices(ResolutionChoice::GoadRecipients(&choose), None)
        {
            self.priority_barrier("Information revealed");
            return Err(error);
        }
        self.commit_game_copy(next);
        Ok(())
    }

    pub(super) fn reveal_creatures_and_give_to_opponents(
        &mut self,
        seat: Seat,
        choose: Option<&RecipientChooser<'_>>,
    ) -> Result<(), &'static str> {
        let mut choices: Vec<_> = self.opponents(seat).collect();
        if choices.is_empty() {
            return Ok(());
        }
        let eligible =
            |c: &Card| c.has_type("Creature") && c.owner.is_none_or(|owner| owner == seat);
        let library = &self.player(seat).library;
        let mut creatures = 0;
        let mut revealed = Vec::new();
        for card in library.iter().rev() {
            revealed.push(card.name);
            creatures += usize::from(eligible(card));
            if creatures == choices.len() {
                break;
            }
        }
        let bottom = library.len() - revealed.len();
        for name in revealed {
            self.log_reveal(GameLogEntry::Revealed {
                player: seat,
                name: name.into(),
            });
        }
        let restrictions = self.graveyard_and_library_entries();
        let entering: Vec<_> = self
            .player_mut(seat)
            .library
            .extract_if(bottom.., |c| eligible(c) && restrictions.allows(c))
            .collect();
        let first = self.player(seat).next_permanent;
        self.return_cards_together(
            seat,
            entering.into_iter().rev().collect(),
            EntryOrigin::Library,
            false,
        );
        self.shuffle_library(seat);
        let visits: Vec<_> = self
            .player_mut(seat)
            .battlefield
            .iter_mut()
            .filter(|b| b.id >= first)
            .filter_map(|b| {
                b.goaded_by |= 1 << seat as usize;
                Visit::of(b)
            })
            .collect();
        for visit in visits {
            let Some(target) = visit.find(self) else {
                continue;
            };
            let recipient = if let Some(choose) = choose {
                choose(&self.permanent_by_ref(target).unwrap().card, &choices)
            } else {
                self.choose_player(seat, &choices, PlayerChoice::Curse)
                    .expect("one distinct opponent per creature")
            };
            let index = choices
                .iter()
                .position(|&s| s == recipient)
                .ok_or("choose a different opponent for each creature")?;
            choices.remove(index);
            self.gain_control(target, recipient, false);
        }
        Ok(())
    }
}
