//! Draw replacement and draw-replacement choices for cards with dredge.
use super::{Card, Destination, Game, Player, Seat, StackItem};
use crate::ai_lists::AiLists;

pub(super) type MilledCardChooser<'c> = dyn Fn(&[&Card]) -> Option<usize> + 'c;

/// Forge's valuation for a dredger when several replacements can be chosen.
pub fn dredge_choice_score(amount: i32, library: i32) -> i32 {
    if amount <= 0 || amount > library {
        return i32::MIN / 2;
    }
    amount
        .wrapping_mul(12)
        .wrapping_sub(25 * (12 - (library - amount)).max(0))
}

pub(super) use crate::ability::field;

pub fn works_from_graveyard(types: &str, script: &str) -> bool {
    if types.split_whitespace().any(|t| t == "Land") {
        return false;
    }
    script
        .lines()
        .take_while(|&s| s != "ALTERNATE")
        .any(|line| {
            let Some((kind, value)) = line.split_once(':') else {
                return false;
            };
            let zone = match kind {
                "K" => {
                    return matches!(
                        value.split(':').next(),
                        Some("Dredge" | "Flashback" | "Unearth" | "Escape")
                    );
                }
                "T" => "TriggerZones",
                "R" => "ActiveZones",
                "S" => "EffectZone",
                "A" if field(value, "AB").is_some() => "ActivationZone",
                _ => return false,
            };
            field(value, zone).is_some_and(|list| list.split(',').any(|z| z.trim() == "Graveyard"))
        })
}

pub(crate) fn fuel_spell(card: &Card) -> bool {
    let front = card.script.split("ALTERNATE").next().unwrap_or_default();
    let costs_discards = front
        .lines()
        .filter_map(|l| l.strip_prefix("A:"))
        .filter(|l| field(l, "SP").is_some())
        .filter_map(|l| field(l, "Cost"))
        .any(|cost| {
            cost.split("Discard<")
                .skip(1)
                .filter_map(|s| s.split_once('>'))
                .any(|(spec, _)| !spec.split('/').any(|v| v == "CARDNAME"))
        });
    costs_discards || ((card.has_type("Instant") || card.has_type("Sorcery")) && self_fuel(front))
}

/// Forge identifies this mana ability by the sacrifice and discard in its cost.
pub fn is_hand_discard_mana(ability: &str) -> bool {
    let ability = ability.strip_prefix("A:").unwrap_or(ability);
    matches!(field(ability, "AB"), Some("Mana" | "ManaReflected"))
        && field(ability, "Cost")
            .is_some_and(|cost| cost.contains("Sac<") && cost.contains("Discard<"))
}

fn has_hand_discard_mana(card: &Card) -> bool {
    card.script
        .lines()
        .take_while(|&l| l != "ALTERNATE")
        .filter(|l| l.starts_with("A:"))
        .any(is_hand_discard_mana)
}
pub(crate) fn is_refill(card: &Card) -> bool {
    AiLists::bundled().has("DREDGE_REFILL", Some(card.name))
}

fn can_refill(player: &Player) -> bool {
    player.library.len() >= 24
        && player
            .hand
            .iter()
            .any(|c| !c.has_type("Land") && works_from_graveyard(c.types, c.script))
        && player
            .hand
            .iter()
            .chain(&player.graveyard)
            .any(|c| dredge_amount(c).is_some())
}

fn refill_setup(player: &Player) -> i32 {
    if player.library.len() < 24
        || !player.hand.iter().any(|c| dredge_amount(c).is_some())
        || !player
            .hand
            .iter()
            .any(|c| AiLists::bundled().has("DREDGE_REFILL", Some(c.name)))
    {
        return 0;
    }
    if player
        .battlefield
        .iter()
        .any(|b| has_hand_discard_mana(&b.card))
    {
        110
    } else if player.hand.iter().any(has_hand_discard_mana) {
        60
    } else {
        30
    }
}
pub(crate) fn has_linked_effect(
    script: &str,
    activated: bool,
    mut predicate: impl FnMut(&str, &str) -> bool,
) -> bool {
    let front = script.split("ALTERNATE").next().unwrap_or_default();
    let vars: std::collections::HashMap<_, _> = front
        .lines()
        .filter_map(|s| s.strip_prefix("SVar:")?.split_once(':'))
        .collect();
    for rule in front
        .lines()
        .filter_map(|s| s.strip_prefix("A:"))
        .filter(|s| field(s, "SP").is_some() || activated && field(s, "AB").is_some())
    {
        let mut line = rule;
        for _ in 0..=vars.len() {
            if field(line, "SP")
                .or_else(|| field(line, "AB"))
                .or_else(|| field(line, "DB"))
                .is_some_and(|op| predicate(op, line))
            {
                return true;
            }
            let Some(next) = field(line, "SubAbility").and_then(|key| vars.get(key)) else {
                break;
            };
            line = next;
        }
    }
    false
}
pub(crate) fn self_fuel(script: &str) -> bool {
    has_linked_effect(script, false, |op, line| {
        matches!(op, "Mill" | "Discard")
            && field(line, "Defined").is_some_and(|s| s.contains("You"))
            || op == "ChangeZone"
                && field(line, "Origin") == Some("Library")
                && field(line, "Destination") == Some("Graveyard")
    })
}
pub fn discard_outlet(types: &str, script: &str) -> bool {
    if types.split_whitespace().any(|ty| ty == "Land") {
        return false;
    }
    let front = script.split("ALTERNATE").next().unwrap_or_default();
    if !front.contains("Discard") {
        return false;
    }
    let discard_cost = front
        .lines()
        .filter_map(|l| field(l.strip_prefix("A:")?, "Cost"))
        .any(|cost| {
            cost.split("Discard<")
                .skip(1)
                .filter_map(|s| s.split_once('>'))
                .any(|(parts, _)| !parts.split('/').any(|part| part == "CARDNAME"))
        });
    discard_cost
        || has_linked_effect(front, true, |op, l| {
            op == "Discard" && field(l, "Defined") == Some("You")
        })
}

#[derive(PartialEq, Clone, Debug, Default)]
pub struct DredgePlan {
    dredgers: usize,
    fuel: usize,
    payoffs: std::collections::BTreeSet<String>,
    enablers: std::collections::BTreeSet<String>,
}
impl DredgePlan {
    pub(crate) fn describe(&self, report: &crate::deck_plan::report::Details) -> String {
        format!(
            "dredge={}, fuel={}, payoffs={}",
            self.dredgers,
            self.fuel,
            report.names(&self.payoffs)
        )
    }
    /// Analyze front-face spells in the player's deck. The list includes repeated copies.
    pub fn detect<'a>(cards: impl IntoIterator<Item = (&'a str, &'a str, &'a str)>) -> Self {
        let mut plan = Self::default();
        for (name, types, script) in cards {
            if types.split_whitespace().any(|s| s == "Land") {
                continue;
            }
            let mut keywords = script
                .lines()
                .take_while(|&s| s != "ALTERNATE")
                .filter_map(|s| s.strip_prefix("K:"));
            if keywords.clone().any(|s| s.starts_with("Dredge:")) {
                plan.dredgers += 1;
                plan.enablers.insert(name.to_owned());
            } else if keywords.any(|s| s.starts_with("Cycling:"))
                || (types
                    .split_whitespace()
                    .any(|s| matches!(s, "Instant" | "Sorcery"))
                    && self_fuel(script))
            {
                plan.fuel += 1;
                plan.enablers.insert(name.to_owned());
            }
            if AiLists::bundled().has("DREDGE_PAYOFF", Some(name)) {
                plan.payoffs.insert(name.to_owned());
            }
        }
        plan
    }
    pub fn active(&self) -> bool {
        self.dredgers >= 4 && self.fuel >= 4 && !self.payoffs.is_empty()
    }
    pub(crate) fn strength(&self) -> usize {
        if self.active() {
            25 + 5 * self.dredgers.min(8) + 3 * self.fuel.min(8)
        } else {
            0
        }
    }

    pub(crate) fn piece(&self, name: &str) -> bool {
        self.enablers.contains(name) || self.payoffs.contains(name)
    }

    fn belongs_in_graveyard(&self, card: &Card) -> bool {
        dredge_amount(card).is_some()
            || self.payoffs.contains(card.name) && works_from_graveyard(card.types, card.script)
    }
    pub(super) fn is_piece(&self, card: &Card) -> bool {
        self.active() && (self.payoffs.contains(card.name) || self.enablers.contains(card.name))
    }
    pub fn must_wait(&self, p: &Player, card: &Card) -> bool {
        self.active()
            && is_refill(card)
            && (!can_refill(p) || !p.battlefield.iter().any(|b| has_hand_discard_mana(&b.card)))
    }

    pub fn response(&self, game: &Game, seat: Seat) -> Option<u64> {
        let Some(StackItem::Spell(spell)) = game.stack.last() else {
            return None;
        };
        let p = game.player(seat);
        if !self.active() || spell.caster != seat || !is_refill(&spell.card) || !can_refill(p) {
            return None;
        }
        p.battlefield
            .iter()
            .find(|b| b.card.hand_discard_mana.is_some())
            .map(|b| b.id)
    }
    pub fn graveyard_value(&self, player: &Player) -> i32 {
        if !self.active() {
            return 0;
        }
        let library = player.library.len();
        if library <= 8 {
            return -200;
        }
        let mut dredgers = 0_i32;
        let mut payoffs = 0_i32;
        for card in &player.graveyard {
            if dredge_amount(card).is_some() {
                dredgers += 1;
            } else if self.payoffs.contains(card.name)
                && works_from_graveyard(card.types, card.script)
            {
                payoffs += 1;
            }
        }
        let mut score =
            40 * dredgers.min(1) + 15 * (dredgers - 1).clamp(0, 2) + 55 * payoffs.min(4);
        if library < 16 {
            score = score * library as i32 / 16;
        }
        (score + refill_setup(player)).min(250)
    }
    pub fn fuel_first(&self, player: &Player) -> bool {
        self.active()
            && player.library.len() > 12
            && player
                .graveyard
                .iter()
                .filter(|c| dredge_amount(c).is_some())
                .take(2)
                .count()
                < 2
            && player.hand.iter().any(|c| self.belongs_in_graveyard(c))
    }
    pub fn preferred_discards(
        &self,
        player: &Player,
        valid: &[Card],
        count: usize,
    ) -> Option<Vec<usize>> {
        if !self.active() || count == 0 || valid.len() < count {
            return None;
        }
        let away = player
            .graveyard
            .iter()
            .filter(|c| dredge_amount(c).is_some())
            .take(2)
            .count();
        let lands = player
            .battlefield
            .iter()
            .filter(|b| b.card.is_land())
            .count();
        let mut choices: Vec<_> = valid
            .iter()
            .enumerate()
            .filter_map(|(index, card)| {
                let score = if let Some(amount) = dredge_amount(card) {
                    300 + if away < 2 { 60 } else { -40 } + i32::from(amount)
                } else if self.belongs_in_graveyard(card) {
                    300
                } else if card.is_land() && lands >= 5 {
                    15
                } else {
                    return None;
                };
                Some((index, score))
            })
            .collect();
        if choices.len() < count {
            return None;
        }
        choices.sort_by_key(|&(_, score)| std::cmp::Reverse(score));
        Some(choices.into_iter().take(count).map(|(i, _)| i).collect())
    }
    /// Give an opinion only when every option is dredge and at least two are present.
    pub fn choose_replacement<T: Copy>(
        &self,
        library: usize,
        options: impl IntoIterator<Item = (T, Option<u16>)>,
    ) -> Option<T> {
        if !self.active() {
            return None;
        }
        let library = i32::try_from(library).unwrap_or(i32::MAX);
        let mut options = options.into_iter();
        let (mut best, amount) = options.next()?;
        let mut best_score = dredge_choice_score(i32::from(amount?), library);
        let mut multiple = false;
        for (id, amount) in options {
            multiple = true;
            let score = dredge_choice_score(i32::from(amount?), library);
            if score > best_score {
                best = id;
                best_score = score;
            }
        }
        multiple.then_some(best)
    }
}

// Deck analysis also accepts printed cards whose other abilities are awaiting an executable port.
fn dredge_amount(card: &Card) -> Option<u16> {
    card.dredge.or_else(|| {
        card.script
            .lines()
            .take_while(|&s| s != "ALTERNATE")
            .find_map(|line| line.strip_prefix("K:Dredge:")?.parse().ok())
    })
}

impl<'a> Game<'a> {
    pub(crate) fn dredge_plan(&self, seat: Seat) -> &DredgePlan {
        &self.dredge_decks[seat as usize]
    }

    /// Apply the combo guard used by both heuristic picks and spell rollouts.
    pub fn dredge_cast_problem(&self, seat: Seat, card: &Card) -> Option<&'static str> {
        self.dredge_plan(seat)
            .must_wait(self.player(seat), card)
            .then_some("dredge-line-incomplete")
    }
    pub(super) fn answer_refill(&mut self) -> Result<bool, &'static str> {
        let Some(StackItem::Spell(spell)) = self.stack.last() else {
            return Ok(false);
        };
        let seat = spell.caster;
        let Some(id) = self.dredge_plan(seat).response(self, seat) else {
            return Ok(false);
        };
        let available = self
            .player(seat)
            .battlefield
            .iter()
            .find(|b| b.id == id)
            .unwrap()
            .card
            .hand_discard_mana
            .unwrap()
            .colors;
        // The hand is discarded before choosing the color. Own spells are still visible on the stack.
        let colors = [
            super::Color::White,
            super::Color::Blue,
            super::Color::Black,
            super::Color::Red,
            super::Color::Green,
        ];
        let color = colors
            .into_iter()
            .rev()
            .filter(|&c| available & (1 << c as u8) != 0)
            .max_by_key(|&color| {
                self.stack_cards_of(seat)
                    .filter(|c| c.colors & (1 << color as u8) != 0)
                    .count()
            })
            .ok_or("missing colored output for discard ability")?;
        self.activate_hand_discard_mana(seat, id, color)?;
        Ok(true)
    }
    /// Choose dredge for the first individual draw of this player's draw instruction.
    pub fn draw_with_dredge(
        &mut self,
        seat: Seat,
        graveyard_id: Option<u64>,
    ) -> Result<(), &'static str> {
        if let Some(id) = graveyard_id {
            if !self.can_draw(seat) {
                return Err("draw is prohibited");
            }
            self.dredge_for_draw(seat, id)?;
        }
        self.replace_draw_group(
            seat,
            1,
            &mut super::draw::Batch::with_dredge(seat, graveyard_id),
        )
    }

    fn dredge_for_draw(&self, seat: Seat, id: u64) -> Result<(usize, usize), &'static str> {
        let player = self.player(seat);
        let index = player
            .graveyard
            .iter()
            .position(|c| c.graveyard_id == Some(id))
            .ok_or("missing dredger")?;
        let amount = usize::from(player.graveyard[index].dredge.ok_or("card has no dredge")?);
        if amount > player.library.len() {
            return Err("too few cards to dredge");
        }
        Ok((index, amount))
    }

    pub(super) fn draw_one(
        &mut self,
        seat: Seat,
        graveyard_id: Option<u64>,
    ) -> Result<(), &'static str> {
        let Some(id) = graveyard_id else {
            self.priority_barrier("Card drawn");
            let turn = self.turn;
            let public_top = self.player(seat).public_library_top().is_some();
            let seen_by = if public_top {
                self.opponents(seat).next()
            } else {
                None
            };
            let player = self.player_mut(seat);
            player.revealed_top = None;
            if player.private_top_count() > 0 {
                player.peeked_top.pop();
            } else {
                player.peeked_top.clear();
            }
            if let Some(mut top) = player.library.pop() {
                let owner = top.owner.unwrap_or(seat);
                top.revealed_in_hand = public_top;
                player.revealed_bottom.truncate(player.library.len());
                if let Some(viewer) = seen_by {
                    top.seen_in_hand_by = Some((viewer, turn));
                }
                player.hand.push(top);
                player.draws_this_turn = player.draws_this_turn.saturating_add(1);
                let emblems = player
                    .command_zone
                    .iter()
                    .filter(|c| {
                        matches!(
                            c.player_effect,
                            Some(super::player_effect::PlayerEffect::Emblem {
                                trigger: Some(super::player_effect::EmblemTrigger::ExileOnDraw),
                                ..
                            })
                        )
                    })
                    .count();
                if emblems > 0 {
                    self.pending_triggers[seat as usize].extend(
                        std::iter::repeat_with(|| {
                            StackItem::TargetedPermanents(
                                super::targeted_permanents::Pending::on_draw(seat),
                            )
                        })
                        .take(emblems),
                    );
                }
                let first_in_step = self.phase == super::Phase::Draw
                    && !std::mem::replace(&mut self.first_draw_in_step_done[seat as usize], true);
                let first_draw = first_in_step && self.is_player_turn(seat);
                if !first_in_step {
                    let player = self.player_mut(seat);
                    player.extra_draws_this_turn = player.extra_draws_this_turn.saturating_add(1);
                }
                self.queue_draw_triggers(seat, owner, first_draw);
                self.update_draw_discounts();
            } else {
                self.miss_draw(seat);
            }
            return Ok(());
        };
        let (index, amount) = self.dredge_for_draw(seat, id)?;
        let dredger = self.player_mut(seat).graveyard.remove(index);
        self.mill(seat, amount);
        self.move_card(seat, dredger, Destination::Hand);
        Ok(())
    }

    pub fn mill(&mut self, seat: Seat, count: usize) {
        if count > 0 {
            self.priority_barrier("Cards milled");
        }
        self.group_graveyard_moves(|game| {
            for _ in 0..count {
                let Some(card) = game.player_mut(seat).library.pop() else {
                    break;
                };
                game.library_to_graveyard(seat, card, super::LibraryGraveyardAction::Mill);
            }
        });
        self.refresh_defined_stats();
    }

    /// Resolve the optional mill, then choose among the creatures actually milled by this trigger.
    pub fn resolve_combat_mill_with(
        &mut self,
        accept: bool,
        choose: impl FnOnce(&[&Card]) -> Option<usize>,
    ) -> Result<(), &'static str> {
        let Some(&StackItem::CombatHit(super::ninjutsu::Hit::MillForCreature, seat, n)) =
            self.stack.last()
        else {
            return Err("expected a combat mill and return trigger");
        };
        if self.outcome != super::Outcome::InProgress {
            return Err("game over");
        }
        if accept {
            let mut next = self.clone();
            next.stack.pop();
            if next
                .mill_and_recover(seat, n, |c| c.has_type("Creature"), choose)
                .is_err()
            {
                self.priority_barrier("Cards milled");
                return Err("choose a creature milled this way");
            }
            self.commit_game_copy(next);
        } else {
            self.stack.pop();
        }
        self.check_losses();
        self.stack_pending_triggers();
        Ok(())
    }

    /// The chooser sees only eligible cards from this mill, after graveyard replacements.
    pub fn resolve_milled_permanent_with(
        &mut self,
        choose: impl Fn(&[&Card]) -> Option<usize>,
    ) -> Result<(), &'static str> {
        if !matches!(self.stack.last(), Some(StackItem::Spell(s)) if s.card.spell.iter().any(|e| matches!(e, super::Effect::RecoverMilledPermanent { .. })))
        {
            return Err("expected a spell returning a milled permanent");
        }
        let mut next = self.clone();
        if let Err(error) =
            next.resolve_top_choices(super::ResolutionChoice::MilledPermanent(&choose), None)
        {
            self.priority_barrier("Cards milled");
            return Err(error);
        }
        self.commit_game_copy(next);
        Ok(())
    }

    pub(super) fn mill_and_recover(
        &mut self,
        seat: Seat,
        n: u16,
        eligible: impl Fn(&Card<'a>) -> bool,
        choose: impl FnOnce(&[&Card<'a>]) -> Option<usize>,
    ) -> Result<Option<&Card<'a>>, &'static str> {
        let remembered: Vec<_> = self
            .player(seat)
            .library
            .iter()
            .rev()
            .take(n.into())
            .filter_map(|c| Some((c.owner.unwrap_or(seat), c.game_id?, c.zone_changes + 1)))
            .collect();
        self.mill(seat, n.into());
        let choices: Vec<_> = remembered
            .into_iter()
            .filter_map(|(owner, id, visit)| {
                let p = self.player(owner);
                [(&p.graveyard, false), (&p.exile, true)]
                    .into_iter()
                    .find_map(|(zone, exiled)| {
                        let i = zone.iter().position(|c| {
                            c.game_id == Some(id) && c.zone_changes == visit && eligible(c)
                        })?;
                        Some((owner, exiled, i, &zone[i]))
                    })
            })
            .collect();
        if choices.is_empty() {
            return Ok(None);
        }
        let cards: Vec<_> = choices.iter().map(|&(_, _, _, c)| c).collect();
        let Some(i) = choose(&cards) else {
            return Ok(None);
        };
        let &(owner, exiled, index, card) =
            choices.get(i).ok_or("choose a card milled this way")?;
        let id = card.game_id;
        let p = self.player_mut(owner);
        let card = if exiled {
            p.exile.remove(index)
        } else {
            p.graveyard.remove(index)
        };
        self.move_card(owner, card, Destination::Hand);
        let turn = self.turn;
        let moved = self
            .player_mut(owner)
            .hand
            .last_mut()
            .filter(|c| c.game_id == id);
        if let Some(c) = moved {
            c.seen_in_hand_by = Some((owner.opponent(), turn));
            return Ok(Some(c));
        }
        Ok(None)
    }

    pub(super) fn library_to_graveyard(
        &mut self,
        seat: Seat,
        card: Card<'a>,
        action: super::LibraryGraveyardAction,
    ) -> Option<super::cauldron::GraveyardCard> {
        let card = if action == super::LibraryGraveyardAction::Search {
            self.divert_search_result(seat, card)?
        } else {
            card
        };
        let trigger = card.returns_when_milled;
        let owner = card
            .commander
            .map_or(card.owner.unwrap_or(seat), |c| c.owner);
        let id = self.player(owner).next_graveyard;
        self.move_card(seat, card, Destination::Graveyard);
        if self.player(owner).next_graveyard == id {
            return None;
        }
        self.player_mut(owner)
            .graveyard
            .last_mut()
            .expect("card entered graveyard")
            .library_graveyard_action = Some(action);
        if trigger {
            self.stack
                .trigger(owner, StackItem::ReturnWhenMilled(owner, id));
        }
        Some(super::cauldron::GraveyardCard { owner, id })
    }

    pub(super) fn return_from_graveyard(&mut self, owner: Seat, id: u64, tapped: bool) {
        self.return_graveyard_card(owner, super::cauldron::GraveyardCard { owner, id }, tapped);
    }

    pub(super) fn return_graveyard_card(
        &mut self,
        controller: Seat,
        location: super::cauldron::GraveyardCard,
        tapped: bool,
    ) {
        let restrictions = self.graveyard_and_library_entries();
        let yard = &mut self.player_mut(location.owner).graveyard;
        if let Some(index) = yard
            .iter()
            .position(|card| card.graveyard_id == Some(location.id) && restrictions.allows(card))
        {
            let origin = super::counters::EntryOrigin::from_graveyard(yard, None);
            let mut card = yard.remove(index);
            if controller != location.owner {
                card.owner.get_or_insert(location.owner);
            }
            self.enter_permanents(controller, card, tapped, 1, origin);
        }
    }
    /// Resolve the optional zone-change trigger after both players have had priority.
    pub fn resolve_milled_return(&mut self, accept: bool) -> Result<(), &'static str> {
        let Some(&StackItem::ReturnWhenMilled(owner, id)) = self.stack.last() else {
            return Err("expected mill-return trigger");
        };
        self.finish_optional_return(owner, id, accept);
        Ok(())
    }
    pub fn resolve_landfall_return(&mut self, accept: bool) -> Result<(), &'static str> {
        let Some(&StackItem::ReturnOnLandEntry(owner, id)) = self.stack.last() else {
            return Err("expected a graveyard landfall trigger");
        };
        self.finish_optional_return(owner, id, accept);
        Ok(())
    }
    fn finish_optional_return(&mut self, owner: Seat, id: u64, accept: bool) {
        self.stack.pop();
        if accept {
            self.return_from_graveyard(owner, id, false);
        }
        self.check_losses();
    }

    pub(super) fn preferred_dredger(&self, seat: Seat) -> Option<u64> {
        let p = self.player(seat);
        let library = p.library.len();
        if p.graveyard.is_empty()
            || (library <= 8
                && !p
                    .battlefield
                    .iter()
                    .any(|b| b.card.name == "Laboratory Maniac"))
        {
            return None;
        }
        let options = p.graveyard.iter().filter_map(|c| {
            let amount = c.dredge?;
            (usize::from(amount) <= library).then_some((c.graveyard_id?, Some(amount)))
        });
        self.dredge_decks[seat as usize]
            .choose_replacement(library, options.clone())
            .or_else(|| options.into_iter().next().map(|(id, _)| id))
    }
}

pub(super) fn detect_game_deck<'a>(
    cards: impl Iterator<Item = &'a Card<'a>> + Clone,
    recognized: bool,
) -> DredgePlan {
    if !recognized && !cards.clone().any(|c| c.dredge.is_some()) {
        return DredgePlan::default();
    }
    DredgePlan::detect(cards.map(|c| (c.name, c.types, c.script)))
}
