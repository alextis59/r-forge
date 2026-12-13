//! Continuous prohibitions apply when proposing a cast, before paying its costs.
use super::{
    Card, CastCosts, CastFrom, Game, InPlay, Phase, ResolutionChoice, Seat, StackItem, Target,
    card_identity::CardId, player_effect::PlayerEffect,
};
use crate::mana::Color;
use std::sync::Arc;

// Forge iterates Java hash buckets both to break frequency ties and to choose its first legal type.
pub(super) fn type_bucket(name: &str, count: usize) -> usize {
    let buckets = (count * 4).div_ceil(3).next_power_of_two().max(16);
    let hash = name
        .encode_utf16()
        .fold(0u32, |h, c| h.wrapping_mul(31).wrapping_add(u32::from(c)));
    ((hash ^ (hash >> 16)) as usize) & (buckets - 1)
}

fn default_creature_type() -> &'static str {
    static FIRST: std::sync::LazyLock<&'static str> = std::sync::LazyLock::new(|| {
        let types: Vec<_> = crate::deck_hints::creature_type_names(include_str!(
            "../../resources/lists/TypeLists.txt"
        ))
        .collect();
        types
            .iter()
            .min_by_key(|t| type_bucket(t, types.len()))
            .copied()
            .expect("pinned creature types")
    });
    *FIRST
}

fn prominent_creature_type<'a, 'g>(
    cards: impl Iterator<Item = (&'g Card<'a>, usize)>,
    include_tokens: bool,
) -> Option<&'static str>
where
    'a: 'g,
{
    let tokens = include_tokens
        .then(|| crate::token::TokenDb::for_game().ok())
        .flatten();
    let mut counts = Vec::<(&'static str, usize)>::new();
    let mut count = |ty, weight| {
        if let Some((_, n)) = counts.iter_mut().find(|(t, _)| *t == ty) {
            *n += weight;
        } else {
            counts.push((ty, weight));
        }
    };
    for (card, weight) in cards.filter(|(card, _)| {
        !card.face_down
            && (include_tokens || !card.is_token)
            && !card.all_creature_types
            && !card.copy_creature_on_entry
    }) {
        for ty in card
            .current_types()
            .split_whitespace()
            .filter_map(super::animation::canonical_creature_type)
            .chain(card.has_type("Time Lord").then_some("Time Lord"))
        {
            count(ty, weight);
        }
        if let Some(db) = tokens {
            for types in card
                .token_effects()
                .flat_map(|effect| effect.scripts())
                .filter_map(|script| {
                    db.rules(script)?
                        .lines()
                        .find_map(|line| line.strip_prefix("Types:"))
                })
            {
                if types.split_whitespace().any(|ty| ty == "Creature") {
                    for ty in types
                        .split_whitespace()
                        .filter_map(super::animation::canonical_creature_type)
                        .chain(types.contains("Time Lord").then_some("Time Lord"))
                    {
                        count(ty, 1);
                    }
                }
            }
        }
    }
    let size = counts.len();
    counts
        .into_iter()
        .rev()
        .max_by_key(|(ty, n)| (*n, std::cmp::Reverse(type_bucket(ty, size))))
        .map(|(ty, _)| ty)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ChoiceKind {
    NonlandName,
    ActivationName,
    LookAndName,
    LookAndNameDefault,
    Color,
    ControllerDeckColor,
    ManaColor { allowed: u8 },
    ControllerCreatureType,
    ControllerCreatureTypeWithTokens,
    ControllerBattlefieldCreatureType,
    OpponentBattlefieldCreatureType,
    ControllerGraveyardCreatureType,
    BattleProtector,
}
impl ChoiceKind {
    pub(crate) fn is_creature_type(self) -> bool {
        matches!(
            self,
            Self::ControllerCreatureType
                | Self::ControllerCreatureTypeWithTokens
                | Self::ControllerBattlefieldCreatureType
                | Self::OpponentBattlefieldCreatureType
                | Self::ControllerGraveyardCreatureType
        )
    }

    fn accepts_name(self, land: bool) -> bool {
        match self {
            Self::ActivationName | Self::LookAndName | Self::LookAndNameDefault => true,
            Self::NonlandName => !land,
            _ => false,
        }
    }
}

impl Card<'_> {
    pub(super) fn has_printed_name(&self) -> bool {
        !self.name.is_empty() && !self.types.is_empty() && !self.is_token && !self.face_down
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Chosen {
    Name(Arc<str>),
    Color(Color),
    CreatureType(&'static str),
    BattleProtector(Seat),
}

/// A controller's choice for a permanent entering the battlefield through any effect.
#[derive(Clone, Copy)]
pub enum EntryChoice<'c, 'a> {
    Name(&'c Card<'a>),
    Color(Color),
    CreatureType(&'c str),
    PayLife(bool),
    /// Reveal this card from the controller's hand, or decline the entry cost.
    Reveal(Option<super::card_identity::CardId>),
    /// Permanents to sacrifice before a land enters. Use an empty list if no full payment is possible.
    Sacrifice(&'c [u64]),
    /// Choose haste for one riot replacement, or pay its +1/+1 counter cost.
    RiotHaste(bool),
    BattleProtector(Seat),
    LookAtOpponent(Seat),
}
impl EntryChoice<'_, '_> {
    fn queue(self, player: &mut super::Player) -> Result<(), &'static str> {
        match self {
            Self::Name(card) if card.has_printed_name() => {
                player
                    .entry_choices
                    .push_back((Chosen::Name(Arc::from(card.name)), card.is_land()));
            }
            Self::Color(c) if c != Color::Colorless => {
                player.entry_choices.push_back((Chosen::Color(c), false))
            }
            Self::CreatureType(name) => {
                let ty = super::animation::canonical_creature_type(name)
                    .ok_or("unknown creature type")?;
                player
                    .entry_choices
                    .push_back((Chosen::CreatureType(ty), false))
            }
            Self::Reveal(card) => player.entry_reveal_choices.push_back(card),
            Self::Sacrifice(ids) => player.entry_sacrifice_choices.push_back(Some(ids.into())),
            Self::PayLife(pay) => player.entry_life_choices.push_back(pay),
            Self::RiotHaste(haste) => player.riot_choices.push_back(haste),
            Self::LookAtOpponent(opponent) => player.entry_look_choices.push_back(opponent),
            Self::BattleProtector(seat) => player
                .entry_choices
                .push_back((Chosen::BattleProtector(seat), false)),
            _ => return Err("invalid entry choice"),
        }
        Ok(())
    }
}
impl Chosen {
    pub(super) fn matches(&self, kind: ChoiceKind, land_name: bool) -> bool {
        match self {
            Self::Name(_) => kind.accepts_name(land_name),
            Self::BattleProtector(_) => kind == ChoiceKind::BattleProtector,
            Self::CreatureType(_) => kind.is_creature_type(),
            Self::Color(c) => match kind {
                ChoiceKind::Color | ChoiceKind::ControllerDeckColor => true,
                ChoiceKind::ManaColor { allowed } => allowed & (1 << *c as u8) != 0,
                _ => false,
            },
        }
    }
}

impl super::Player<'_> {
    pub(super) fn take_entry_choice(&mut self, kind: ChoiceKind) -> Option<Chosen> {
        let index = self
            .entry_choices
            .iter()
            .position(|(choice, land)| choice.matches(kind, *land))?;
        self.entry_choices.remove(index).map(|(choice, _)| choice)
    }
}

impl InPlay<'_> {
    pub(super) fn set_entry_choice(&mut self, choice: Option<Chosen>) {
        if let Some(Chosen::BattleProtector(seat)) = choice {
            self.battle_protector = Some(seat);
            return;
        }
        if matches!(self.card.entry_choice, Some(ChoiceKind::ManaColor { .. }))
            && let Some(Chosen::Color(color)) = choice
        {
            self.card.chosen_mana_colors = 1 << color as u8;
        }
        self.entry_choice = choice;
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Spells {
    All,
    Creatures,
    Noncreature,
    Nonartifact,
    Instant,
    ChosenName,
    ChosenColor,
    NoncreatureAtLeast(u32),
    AtMost(u32),
    NoncreatureWithX,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Caster {
    Anyone,
    You,
    Opponent,
    Nonactive,
    YouOutsideYourTurn,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Origin {
    Any,
    Hand,
    OutsideHand,
    Graveyard,
    GraveyardOrLibrary,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Rule {
    pub spells: Spells,
    pub caster: Caster,
    pub origin: Origin,
    pub controller_turn: bool,
    pub combat: bool,
    pub outside_sorcery_timing: bool,
    pub turn_limit: Option<u16>,
}

#[derive(PartialEq, Default, Clone, Copy, Debug)]
pub(super) struct CastCounts {
    pub all: u32,
    pub noncreature: u32,
    pub nonartifact: u32,
    pub instant_or_sorcery: u32,
    pub airbend_casts: u32,
    pub cast_nonlemur_flier: bool,
}
impl CastCounts {
    pub(super) fn record(&mut self, card: &Card) {
        self.all += 1;
        self.cast_nonlemur_flier |= card.is_nonlemur_flier();
        self.noncreature += u32::from(!card.has_type("Creature"));
        self.nonartifact += u32::from(!card.has_type("Artifact"));
        self.instant_or_sorcery += u32::from(card.has_type("Instant") || card.has_type("Sorcery"));
    }
}
#[derive(Clone, Copy, Eq, PartialEq)]
pub(super) enum CastZone {
    Hand,
    Library,
    Graveyard,
    Command,
    ExileWithPriority,
    ResolvingExile,
    ResolvingGraveyard,
    ResolvingLibrary,
    ResolvingSideboard,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct AssemblyCast {
    pub(crate) source: CastFrom,
    card: CardId,
    x: u16,
}

fn assembly_costs(x: u16) -> CastCosts<'static> {
    CastCosts {
        ai: true,
        assembly_fallback: true,
        x,
        ..Default::default()
    }
}

impl CastFrom {
    pub(super) fn is_from_graveyard(self) -> bool {
        matches!(
            CastZone::from(self),
            CastZone::Graveyard | CastZone::ResolvingGraveyard
        )
    }

    pub(super) fn is_from_exile(self) -> bool {
        matches!(
            CastZone::from(self),
            CastZone::ExileWithPriority | CastZone::ResolvingExile
        )
    }

    pub(super) fn is_from_own_graveyard_or_exile(self, caster: Seat) -> bool {
        self.is_from_exile() || (self.zone_owner(caster) == caster && self.is_from_graveyard())
    }
}

impl From<CastFrom> for CastZone {
    fn from(source: CastFrom) -> Self {
        match source {
            CastFrom::Hand(_) => Self::Hand,
            CastFrom::LibraryTop => Self::Library,
            CastFrom::EffectLibrary(_) => Self::ResolvingLibrary,
            CastFrom::EffectSideboard(_) => Self::ResolvingSideboard,
            CastFrom::Command(_) => Self::Command,
            CastFrom::Deferred(_)
            | CastFrom::Airbent(_)
            | CastFrom::GrantedExile { .. }
            | CastFrom::FreeExile { .. } => Self::ExileWithPriority,
            CastFrom::EffectExile(_) => Self::ResolvingExile,
            CastFrom::EffectGraveyard(_) => Self::ResolvingGraveyard,
            CastFrom::OtherGraveyard { .. }
            | CastFrom::Graveyard(_)
            | CastFrom::Flashback { .. }
            | CastFrom::CreatureGraveyard { .. }
            | CastFrom::Escape { .. }
            | CastFrom::GrantedEscape { .. }
            | CastFrom::ManaFlashback(_)
            | CastFrom::FlashbackThree { .. } => Self::Graveyard,
        }
    }
}

#[derive(Clone, Copy)]
struct Proposed<'b, 'a> {
    caster: Seat,
    card: &'b Card<'a>,
    zone: CastZone,
    x: u16,
}
impl Rule {
    fn applies(&self, game: &Game, host: &InPlay, controller: Seat, proposed: Proposed) -> bool {
        let Proposed {
            caster,
            card,
            zone,
            x,
        } = proposed;
        let eligible = match self.caster {
            Caster::Anyone => true,
            Caster::You => controller == caster,
            Caster::Opponent => !game.allied(controller, caster),
            Caster::Nonactive => !game.is_player_turn(caster),
            Caster::YouOutsideYourTurn => caster == controller && !game.is_player_turn(caster),
        };
        if !eligible
            || self.controller_turn && !game.is_player_turn(controller)
            || self.combat && !matches!(game.phase, Phase::Combat | Phase::CombatEnd)
            || self.outside_sorcery_timing
                && game.main_with_priority_for(caster)
                && !matches!(
                    zone,
                    CastZone::ResolvingExile
                        | CastZone::ResolvingGraveyard
                        | CastZone::ResolvingLibrary
                        | CastZone::ResolvingSideboard
                )
        {
            return false;
        }
        let grave = matches!(zone, CastZone::Graveyard | CastZone::ResolvingGraveyard);
        let in_zone = match self.origin {
            Origin::Any => true,
            Origin::Hand => zone == CastZone::Hand,
            Origin::OutsideHand => zone != CastZone::Hand,
            Origin::Graveyard => grave,
            Origin::GraveyardOrLibrary => {
                grave || matches!(zone, CastZone::Library | CastZone::ResolvingLibrary)
            }
        };
        if !in_zone {
            return false;
        }
        if let Some(limit) = self.turn_limit {
            let counts = game.player(caster).cast_counts;
            let cast = match self.spells {
                Spells::All => counts.all,
                Spells::Noncreature => counts.noncreature,
                Spells::Nonartifact => counts.nonartifact,
                _ => return false,
            };
            if cast < u32::from(limit) {
                return false;
            }
        }
        let mana_value = || {
            card.printed_mana_value()
                .saturating_add(u32::from(x) * u32::from(card.cost.x_symbols))
        };
        match self.spells {
            Spells::AtMost(limit) => mana_value() <= limit,
            Spells::All => true,
            Spells::Creatures => card.has_type("Creature"),
            Spells::Instant => card.has_type("Instant"),
            Spells::Noncreature => !card.has_type("Creature"),
            Spells::Nonartifact => !card.has_type("Artifact"),
            Spells::NoncreatureWithX => !card.has_type("Creature") && card.cost.x_symbols != 0,
            Spells::NoncreatureAtLeast(n) => !card.has_type("Creature") && mana_value() >= n,
            Spells::ChosenName => host.names_card(card),
            Spells::ChosenColor => {
                matches!(host.entry_choice, Some(Chosen::Color(c)) if card.colors & (1 << c as u8) != 0)
            }
        }
    }
}

impl<'a> Game<'a> {
    /// Apply choices for the next matching entries during the action. Invalid or unused choices leave the game available for a retry.
    pub fn with_entry_choices<R>(
        &mut self,
        choices: &[(Seat, EntryChoice)],
        action: impl FnOnce(&mut Self) -> Result<R, &'static str>,
    ) -> Result<R, &'static str> {
        let mut trial = self.clone();
        for &(seat, choice) in choices {
            if let EntryChoice::BattleProtector(protector) = choice
                && !trial.opponents(seat).any(|p| p == protector)
            {
                return Err("choose an opponent to protect the Siege");
            }
            if let EntryChoice::LookAtOpponent(opponent) = choice
                && !trial.opponents(seat).any(|p| p == opponent)
            {
                return Err("choose an opponent whose hand to look at");
            }
            choice.queue(trial.player_mut(seat))?;
        }
        let result = action(&mut trial)?;
        if trial.players.iter().any(|p| {
            !p.entry_choices.is_empty()
                || !p.entry_life_choices.is_empty()
                || !p.entry_reveal_choices.is_empty()
                || !p.entry_look_choices.is_empty()
                || !p.entry_sacrifice_choices.is_empty()
                || !p.riot_choices.is_empty()
        }) {
            return Err("unused entry choice");
        }
        self.commit_game_copy(trial);
        Ok(result)
    }

    fn battlefield_type_cards(
        &self,
        seats: impl Iterator<Item = Seat>,
    ) -> impl Iterator<Item = (&Card<'a>, usize)> {
        seats.flat_map(move |seat| {
            self.player(seat)
                .battlefield
                .iter()
                .map(|body| (&body.card, 1 + usize::from(body.card.commander.is_some())))
        })
    }

    pub(super) fn has_battlefield_creature_type(
        &self,
        seats: impl Iterator<Item = Seat> + Clone,
    ) -> bool {
        prominent_creature_type(self.battlefield_type_cards(seats.clone()), true).is_some()
            || self
                .battlefield_type_cards(seats)
                .any(|(card, _)| card.has_type("Creature") && card.all_creature_types)
    }

    pub(super) fn choose_creature_type(&self, seat: Seat, kind: ChoiceKind) -> &'static str {
        let weight = |card: &Card, in_hand| 1 + usize::from(card.commander.is_some() || in_hand);
        let all_cards = |controller| {
            let player = self.player(controller);
            player
                .cards_in_zone_order()
                .chain(self.stack_cards_of(controller))
                .map(|card| {
                    let in_hand = player.hand.iter().any(|held| std::ptr::eq(held, card));
                    (card, weight(card, in_hand))
                })
        };
        let preferred = match kind {
            ChoiceKind::ControllerCreatureType => None,
            ChoiceKind::ControllerCreatureTypeWithTokens => {
                prominent_creature_type(all_cards(seat), true)
            }
            ChoiceKind::ControllerBattlefieldCreatureType => {
                prominent_creature_type(self.battlefield_type_cards(std::iter::once(seat)), true)
            }
            ChoiceKind::OpponentBattlefieldCreatureType => {
                prominent_creature_type(self.battlefield_type_cards(self.opponents(seat)), true)
                    .or_else(|| {
                        prominent_creature_type(self.opponents(seat).flat_map(all_cards), true)
                    })
            }
            ChoiceKind::ControllerGraveyardCreatureType => prominent_creature_type(
                self.player(seat)
                    .graveyard
                    .iter()
                    .map(|card| (card, weight(card, false))),
                true,
            ),
            _ => unreachable!("expected a creature type choice"),
        };
        preferred
            .or_else(|| prominent_creature_type(all_cards(seat), false))
            .unwrap_or_else(default_creature_type)
    }

    pub(super) fn default_entry_choice(
        &self,
        seat: Seat,
        kind: ChoiceKind,
        entering: &Card,
    ) -> Chosen {
        if kind == ChoiceKind::BattleProtector {
            return Chosen::BattleProtector(self.opponents(seat).next().unwrap_or(seat));
        }
        if kind.is_creature_type() {
            return Chosen::CreatureType(self.choose_creature_type(seat, kind));
        }
        let subject = if matches!(
            kind,
            ChoiceKind::ControllerDeckColor | ChoiceKind::ManaColor { .. }
        ) {
            seat
        } else {
            seat.opponent()
        };
        let mut cards =
            self.player(subject)
                .cards_in_zone_order()
                .chain(self.stack.iter().filter_map(|entry| match entry {
                    StackItem::Spell(s) if s.caster == subject => Some(&s.card),
                    _ => None,
                }));
        match kind {
            ChoiceKind::ActivationName | ChoiceKind::LookAndName => Chosen::Name(
                self.choose_activation_name(seat, entering, kind == ChoiceKind::LookAndName)
                    .into(),
            ),
            ChoiceKind::LookAndNameDefault => Chosen::Name(Arc::from(
                self.opponents(seat)
                    .flat_map(|opponent| self.player(opponent).cards_in_zone_order())
                    .find(|card| !card.is_land() && !card.face_down && !card.name.is_empty())
                    .map_or("Morphling", |card| card.name),
            )),
            ChoiceKind::NonlandName => {
                let name = cards
                    .find(|c| c.face_down || !c.is_land())
                    .map(|c| if c.face_down { "" } else { c.name })
                    .unwrap_or("Morphling");
                Chosen::Name(Arc::from(name))
            }
            ChoiceKind::Color | ChoiceKind::ControllerDeckColor | ChoiceKind::ManaColor { .. } => {
                let mut counts = [0usize; 5];
                for card in cards.filter(|c| !c.face_down) {
                    for (i, n) in counts.iter_mut().enumerate() {
                        *n += usize::from(card.colors & (1 << i) != 0);
                    }
                }
                let colors = [
                    Color::White,
                    Color::Blue,
                    Color::Black,
                    Color::Red,
                    Color::Green,
                ];
                let allowed = match kind {
                    ChoiceKind::ManaColor { allowed } => allowed,
                    _ => crate::mana::COLORS,
                };
                let best = (0..5)
                    .rev()
                    .filter(|i| allowed & (1 << i) != 0)
                    .max_by_key(|i| counts[*i])
                    .unwrap();
                Chosen::Color(colors[best])
            }
            _ => unreachable!("handled before selecting cards"),
        }
    }

    pub(crate) fn spell_has_flash(&self, caster: Seat, card: &Card) -> bool {
        self.can_cast_as_instant(caster, caster, card)
    }
    pub(crate) fn can_cast_as_instant(&self, caster: Seat, zone_owner: Seat, card: &Card) -> bool {
        if self.card_has_flash(zone_owner, card) {
            return true;
        }
        let player = self.player(caster);
        if !player.has_cast_restrictions {
            return false;
        }
        if card.has_type("Sorcery") && player.has_effect(PlayerEffect::SorceriesHaveFlash) {
            return true;
        }
        let attachment = card.has_type("Aura") || card.has_type("Equipment");
        player.battlefield.iter().any(|b| {
            b.card.grants_spells_flash || attachment && b.card.grants_attachment_spells_flash
        })
    }
    pub(crate) fn card_has_flash(&self, zone_owner: Seat, card: &Card) -> bool {
        let owner = self.player(card.owner.unwrap_or(zone_owner));
        card.keywords.flash
            || owner.has_cast_restrictions
                && !card.is_token
                && card.has_type("Creature")
                && owner
                    .battlefield
                    .iter()
                    .any(|b| b.card.grants_owned_creatures_flash)
    }

    pub(super) fn permits_spell(
        &self,
        seat: Seat,
        card: &Card,
        source: impl Into<CastZone>,
    ) -> bool {
        self.permits_spell_at_x(seat, card, source, 0)
    }
    pub(super) fn permits_spell_at_x(
        &self,
        seat: Seat,
        card: &Card,
        source: impl Into<CastZone>,
        x: u16,
    ) -> bool {
        let proposed = Proposed {
            caster: seat,
            card,
            zone: source.into(),
            x,
        };
        if !self.player(seat).permits_spell(card) {
            return false;
        }
        for controller in self.seat_order_from(seat) {
            let p = self.player(controller);
            if !p.has_cast_restrictions {
                continue;
            }
            if p.has_effect(PlayerEffect::CannotCast(seat))
                || controller != seat
                    && matches!(
                        proposed.zone,
                        CastZone::Graveyard | CastZone::ResolvingGraveyard
                    )
                    && p.has_effect(PlayerEffect::ShamansTrance)
            {
                return false;
            }
            if p.battlefield.iter().any(|b| {
                b.card.cast_restrictions.as_ref().is_some_and(|rules| {
                    rules
                        .iter()
                        .any(|r| r.applies(self, b, controller, proposed))
                })
            }) {
                return false;
            }
        }
        true
    }

    pub(crate) fn assembly_fallback_cast(&self, source: CastFrom) -> Option<AssemblyCast> {
        let seat = self.active;
        let card = source.card_in(self, seat)?;
        // AiController.assemblyApproved falls back to Spell.canPlay and cost checks
        // for untargeted spells. That path omits StaticAbilityCantBeCast.
        if !matches!(source, CastFrom::Hand(_))
            || card.has_type("Aura")
            || card.choice_spec().is_some()
            || card
                .script
                .lines()
                .filter_map(|line| line.strip_prefix("A:"))
                .find(|line| crate::ability::field(line, "SP").is_some())
                .is_some_and(|line| crate::ability::field(line, "ValidTgts").is_some())
        {
            return None;
        }
        let payment = |x| self.payment_for_cast(seat, source, Target::None, assembly_costs(x));
        let x = self.ai_x_with_payment(seat, source, Target::None, payment);
        if (card.cost.x_symbols > 0 && x == 0)
            || self.permits_spell_at_x(seat, card, source, x)
            || payment(x).is_err()
        {
            return None;
        }
        Some(AssemblyCast {
            source,
            card: card.game_id?,
            x,
        })
    }

    pub(crate) fn cast_assembly_fallback(
        &mut self,
        seat: Seat,
        cast: AssemblyCast,
    ) -> Result<(), &'static str> {
        if !self.main_with_priority_for(seat)
            || self.ai_failed_to_cast(cast.source)
            || cast
                .source
                .card_in(self, seat)
                .and_then(|card| card.game_id)
                != Some(cast.card)
        {
            return Err("the combo assembly cast is no longer available");
        }
        self.commit_cast(
            seat,
            cast.source,
            Target::None,
            assembly_costs(cast.x),
            |_, _| {},
        )
    }

    pub(crate) fn upkeep_restriction(&self, seat: Seat) -> Option<(CastFrom, Target)> {
        if self.active == seat
            || self.phase != Phase::Upkeep
            || self.players.iter().any(|p| {
                p.has_cast_restrictions && p.has_effect(PlayerEffect::CannotCast(self.active))
            })
        {
            return None;
        }
        self.player(seat)
            .hand
            .iter()
            .enumerate()
            .find_map(|(i, c)| {
                let super::Effect::PreventCasting { targeted } = c.spell.first()? else {
                    return None;
                };
                let target = if *targeted {
                    self.active.into()
                } else {
                    Target::None
                };
                let from = CastFrom::Hand(i);
                self.payment_for_cast(seat, from, target, Default::default())
                    .ok()
                    .map(|_| (from, target))
            })
    }

    pub(crate) fn cast_upkeep_restriction(
        &mut self,
        caster: Seat,
        source: CastFrom,
        target: Target,
    ) -> Result<(), &'static str> {
        let kicks = if self
            .player(self.active)
            .battlefield
            .iter()
            .any(|b| b.card.has_type("Creature") && !b.attack_forbidden())
        {
            self.payable_kicks(caster, source, target, 0)
        } else {
            0
        };
        self.cast_kicked(caster, source, target, kicks)
    }

    pub(super) fn accepts_resolving_name(&self, card: &Card) -> bool {
        let Some(StackItem::Spell(spell)) = self.stack.last() else {
            return false;
        };
        card.has_printed_name()
            && (spell
                .card
                .entry_choice
                .is_some_and(|kind| kind.accepts_name(card.is_land()))
                || !card.is_land() && spell.card.spell.contains(&super::Effect::NameNonland)
                || spell.card.is_consultation())
    }

    pub(super) fn expects_entry_choice(&self, kind: ChoiceKind) -> bool {
        matches!(self.stack.last(), Some(StackItem::Spell(s)) if s.card.entry_choice == Some(kind))
    }

    pub fn resolve_choosing_color(&mut self, color: Color) -> Result<(), &'static str> {
        if color == Color::Colorless
            || !(self.expects_entry_choice(ChoiceKind::Color)
                || self.expects_entry_choice(ChoiceKind::ControllerDeckColor)
                || matches!(self.stack.last(), Some(StackItem::Entry {trigger, ..}) if matches!(&trigger.action, super::EntryAction::Mana(mana) if mana.allows_one_color(color))))
        {
            return Err("expected a choice of one of the five colors");
        }
        self.resolve_top_choices(ResolutionChoice::Color(color), None)
    }

    pub(crate) fn attacks_prohibited(&self) -> bool {
        self.players
            .iter()
            .any(|p| p.has_cast_restrictions && p.has_effect(PlayerEffect::NoAttacks))
    }
}
