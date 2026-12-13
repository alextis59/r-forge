//! Static activation restrictions use the source's current battlefield characteristics.
use super::{
    Card, Game, InPlay, Player, Seat, cast_restriction::Chosen, control::Visit,
    depths::PermanentRef,
};
use crate::{ability::field, mana::ManaCost};
use std::sync::Arc;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct BattlefieldRule<'a> {
    pub(crate) valid: &'a str,
    pub(crate) enchanted_only: bool,
    pub(crate) blocks: Blocked,
    pub(crate) opponents_only: bool,
    pub(crate) controller_turn: bool,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) struct Blocked(u8);

impl Blocked {
    pub(crate) const MANA: Self = Self(1);
    pub(crate) const LOYALTY: Self = Self(2);
    pub(crate) const OTHER: Self = Self(4);
    pub(crate) const NONMANA: Self = Self(Self::LOYALTY.0 | Self::OTHER.0);
    pub(crate) const ALL: Self = Self(Self::MANA.0 | Self::NONMANA.0);

    fn contains(self, kind: Self) -> bool {
        self.0 & kind.0 != 0
    }

    fn include(&mut self, kind: Self) {
        self.0 |= kind.0;
    }
}

impl<'a> Player<'a> {
    fn activation_blocked(&self, card: &Card, kind: Blocked) -> bool {
        self.battlefield_activation_blocks
            .iter()
            .any(|&(id, blocked)| Some(id) == card.game_id && blocked.contains(kind))
    }

    pub(super) fn mana_ability_allowed(&self, card: &Card) -> bool {
        !self.activation_blocked(card, Blocked::MANA)
    }

    pub(crate) fn effective_mana_filters<'b>(
        &self,
        card: &'b Card,
    ) -> impl Iterator<Item = &'b crate::mana::ManaFilter> + use<'b> {
        let filters: &[_] = if self.mana_ability_allowed(card) {
            &card.mana_filters
        } else {
            &[]
        };
        let at_max_speed = self.at_max_speed();
        filters
            .iter()
            .filter(move |f| !f.requires_max_speed || at_max_speed)
    }
}

impl InPlay<'_> {
    pub(super) fn named_cards(&self) -> impl Iterator<Item = &Arc<str>> {
        match &self.entry_choice {
            Some(Chosen::Name(name)) => Some(name),
            _ => None,
        }
        .into_iter()
        .chain(&self.additional_named_cards)
    }

    fn first_named_card(&self) -> Option<&str> {
        match self.entry_choice.as_ref()? {
            Chosen::Name(name) => Some(name),
            _ => None,
        }
    }

    pub(super) fn names_card(&self, card: &Card) -> bool {
        self.first_named_card()
            .is_some_and(|name| card.is_named(name))
            || self
                .additional_named_cards
                .iter()
                .any(|name| card.is_named(name))
    }
}

impl<'a> Game<'a> {
    pub(super) fn refresh_activation_restrictions(&mut self) {
        if !self
            .players
            .iter()
            .any(|p| p.seen_battlefield_activation_restriction)
        {
            return;
        }
        let active = self.active;
        let sources: Vec<_> = self
            .seats()
            .iter()
            .flat_map(|&controller| {
                self.player(controller)
                    .battlefield
                    .iter()
                    .filter_map(move |body| {
                        let rule = body.card.battlefield_activation_restriction?;
                        ((!rule.controller_turn || controller == active)
                            && (!rule.enchanted_only || body.enchanted.is_some()))
                        .then(|| (controller, Visit::of(body), body.enchanted, rule))
                    })
            })
            .collect();
        if sources.is_empty() {
            for player in self.players.iter_mut() {
                player.battlefield_activation_blocks.clear();
            }
            return;
        }
        let players = self.player_slots();
        let by_controller = Seat::ALL.map(|controller| {
            let player = players[controller as usize];
            player
                .into_iter()
                .flat_map(|player| &player.battlefield)
                .filter_map(|body| {
                    let id = body.card.game_id?;
                    let mut blocked = Blocked::default();
                    for &(actor, source, enchanted, rule) in &sources {
                        if (!rule.opponents_only || !self.allied(actor, controller))
                            && (!rule.enchanted_only
                                || enchanted
                                    == Some(PermanentRef {
                                        controller,
                                        id: body.id,
                                    }))
                            && super::validity::battlefield_matches_in_game(
                                self, body, rule.valid, controller, actor, source,
                            )
                        {
                            blocked.include(rule.blocks);
                        }
                    }
                    (blocked != Blocked::default()).then_some((id, blocked))
                })
                .collect::<Vec<_>>()
        });
        for (player, blocked) in self.players.iter_mut().zip(by_controller) {
            player.battlefield_activation_blocks = blocked;
        }
    }

    /// Append to Forge's per-visit named-card list (separate from the copyable card definition).
    pub fn add_named_card(
        &mut self,
        source: PermanentRef,
        card: &Card,
    ) -> Result<(), &'static str> {
        let host = self
            .player_mut(source.controller)
            .battlefield
            .iter_mut()
            .find(|body| body.id == source.id)
            .ok_or("missing naming permanent")?;
        if !card.has_printed_name() {
            return Err("invalid printed name");
        }
        let name = Arc::from(card.name);
        if host.entry_choice.is_none() {
            host.entry_choice = Some(Chosen::Name(name));
        } else if !host.names_card(card) {
            host.additional_named_cards.push(name);
        }
        self.update_spell_costs();
        Ok(())
    }

    pub fn nonmana_activation_allowed(&self, card: &Card) -> bool {
        self.activation_allowed(card, Blocked::OTHER)
    }

    pub(super) fn loyalty_activation_allowed(&self, card: &Card) -> bool {
        self.activation_allowed(card, Blocked::LOYALTY)
    }

    fn activation_allowed(&self, card: &Card, kind: Blocked) -> bool {
        if self.phase == super::Phase::Restarted {
            return false;
        }
        if self
            .players
            .iter()
            .any(|player| player.activation_blocked(card, kind))
        {
            return false;
        }
        !self.players.iter().any(|p| p.seen_activation_restriction)
            || !self
                .players
                .iter()
                .flat_map(|p| &p.battlefield)
                .any(|b| b.card.restrict_named_activations && b.names_card(card))
    }

    pub(super) fn nonmana_source(&self, seat: Seat, id: u64) -> Option<&InPlay<'a>> {
        self.player(seat)
            .battlefield
            .iter()
            .find(|b| b.id == id)
            .filter(|b| self.nonmana_activation_allowed(&b.card))
    }

    pub(super) fn check_battlefield_activation(
        &self,
        seat: Seat,
        id: u64,
    ) -> Result<(), &'static str> {
        if self
            .players
            .iter()
            .any(|p| p.seen_activation_restriction || !p.battlefield_activation_blocks.is_empty())
            && self.nonmana_source(seat, id).is_none()
        {
            return Err("unavailable activated ability");
        }
        Ok(())
    }

    pub(super) fn look_before_naming(
        &mut self,
        observer: Seat,
        kind: Option<super::cast_restriction::ChoiceKind>,
    ) {
        use super::cast_restriction::ChoiceKind;
        if !matches!(
            kind,
            Some(ChoiceKind::LookAndName | ChoiceKind::LookAndNameDefault)
        ) {
            return;
        }
        let opponent = self
            .player_mut(observer)
            .entry_look_choices
            .pop_front()
            .or_else(|| self.opponents(observer).next());
        let Some(opponent) = opponent else { return };
        if self.player(opponent).hand.is_empty() {
            return;
        }
        let turn = self.turn;
        for card in &mut self.player_mut(opponent).hand {
            card.seen_in_hand_by = Some((observer, turn));
        }
        self.priority_barrier("Information revealed");
    }

    pub(super) fn choose_activation_name(
        &self,
        seat: Seat,
        entering: &Card,
        look_at_hand: bool,
    ) -> String {
        let opp = self.player(seat.opponent());
        let mut scores = Vec::<(&str, i32)>::new();
        let mut key = None;
        let stack_cards = |seat| {
            self.stack.iter().filter_map(move |item| match item {
                super::StackItem::Spell(spell) if spell.caster == seat => Some(&spell.card),
                _ => None,
            })
        };
        for c in opp
            .cards_in_zone_order()
            .chain(stack_cards(seat.opponent()))
        {
            let permanent = opp.battlefield.iter().find(|b| std::ptr::eq(&b.card, c));
            let on_board = permanent.is_some();
            let known_hand = look_at_hand && opp.hand.iter().any(|h| std::ptr::eq(h, c));
            let ability = match permanent {
                Some(body) => self
                    .ability_sources(PermanentRef {
                        controller: seat.opponent(),
                        id: body.id,
                    })
                    .map(|(donor, definition)| {
                        ability_score(definition, donor.is_none(), look_at_hand)
                    })
                    .sum(),
                None => ability_score(c, true, look_at_hand),
            };
            if ability == 0 {
                continue;
            }
            let name = c.display_name();
            if opp.registered_key_cards.iter().any(|k| k == name) {
                let score = ability
                    + if on_board {
                        20
                    } else if known_hand {
                        8
                    } else {
                        0
                    };
                if key.is_none_or(|(_, prior)| score > prior) {
                    key = Some((name, score));
                }
            }
            add_score(
                &mut scores,
                name,
                ability
                    + if on_board {
                        10
                    } else if known_hand {
                        5
                    } else {
                        0
                    },
            );
        }
        if let Some((name, _)) = key {
            return name.to_owned();
        }
        for b in self.players.iter().flat_map(|p| &p.battlefield) {
            if b.card.is_named("Pithing Needle")
                && let Some(n) = b.first_named_card()
            {
                add_score(&mut scores, n, -10);
            }
        }
        let p = self.player(seat);
        let mut counted_entering = false;
        for c in p.cards_in_zone_order().chain(stack_cards(seat)) {
            counted_entering |=
                std::ptr::eq(c, entering) || c.game_id.is_some() && c.game_id == entering.game_id;
            let board = p.battlefield.iter().any(|b| std::ptr::eq(&b.card, c));
            add_score(&mut scores, c.display_name(), if board { -10 } else { -4 });
        }
        if !counted_entering {
            add_score(&mut scores, entering.display_name(), -4);
        }
        let size = scores.len();
        scores
            .into_iter()
            .rev()
            .max_by_key(|(name, n)| {
                (
                    *n,
                    std::cmp::Reverse(super::cast_restriction::type_bucket(name, size)),
                )
            })
            .map_or("Liliana of the Veil", |(name, _)| name)
            .to_owned()
    }
}

fn add_score<'a>(scores: &mut Vec<(&'a str, i32)>, name: &'a str, score: i32) {
    if let Some((_, total)) = scores.iter_mut().find(|(n, _)| *n == name) {
        *total += score;
    } else {
        scores.push((name, score));
    }
}

// SpecialCardAi.PithingNeedle weights ability kind, mana cost and sacrifice costs.
fn ability_score(card: &Card, include_statics: bool, include_mana: bool) -> i32 {
    if card.face_down || card.intrinsic_abilities_removed {
        return 0;
    }
    let mut total = if include_mana && include_statics && card.is_land() {
        15 * ["Plains", "Island", "Swamp", "Mountain", "Forest"]
            .iter()
            .filter(|ty| card.has_type(ty))
            .count() as i32
    } else {
        0
    };
    for line in card.script.lines().take_while(|line| *line != "ALTERNATE") {
        if let Some(rule) = line.strip_prefix("S:") {
            if include_statics && field(rule, "Affected").unwrap_or("Self").contains("Self") {
                total += 10 * i32::from(field(rule, "AddAbility").is_some());
                total += 10 * i32::from(field(rule, "GainsAbilitiesOf").is_some());
            }
        } else if let Some(a) = line.strip_prefix("A:")
            && let Some(api) = field(a, "AB")
        {
            if !include_mana
                && crate::ability::mana::ActivatedMana::read(card.script, a)
                    .is_ok_and(|classification| classification.is_mana_ability)
            {
                continue;
            }
            let effect = match api {
                "Destroy" => 20,
                "DamageAll" | "DestroyAll" => 30,
                "WinsGame" | "LosesGame" => 50,
                "Draw" => 10,
                "GainControl" | "Play" | "DealDamage" => 15,
                "ChangeZone" if field(a, "Destination") == Some("Battlefield") => 15,
                _ => 5,
            };
            total += score_ability(effect, field(a, "Cost").unwrap_or("0"));
        } else if let Some(k) = line.strip_prefix("K:") {
            let mut fields = k.split(':');
            let keyword = fields.next().unwrap_or("");
            let (effect, cost) = match keyword {
                "Cycling" => (10, fields.next()),
                "TypeCycling" => (5, fields.nth(1)),
                "Transmute" | "Equip" | "Outlast" | "Reinforce" | "Scavenge" | "Monstrosity"
                | "Level up" => (5, fields.next_back()),
                "Crew" | "Saddle" | "Station" => (5, Some("T")),
                "Ninjutsu" | "Commander ninjutsu" | "Unearth" => (15, fields.next()),
                _ => continue,
            };
            total += score_ability(effect, cost.unwrap_or("0"));
        }
    }
    total
}

fn score_ability(effect: i32, cost: &str) -> i32 {
    let mut value = 0;
    let mut has_mana = false;
    for part in cost.split_whitespace() {
        if let Ok(pip) = part.parse::<ManaCost>() {
            has_mana = true;
            value += pip.remaining() as i32;
        }
    }
    let bonus = if !has_mana {
        0
    } else if cost.contains('X') {
        15
    } else {
        (20 - value.saturating_mul(value)).max(0)
    };
    effect + 10 + bonus + 10 * i32::from(cost.contains("Sac<"))
}
