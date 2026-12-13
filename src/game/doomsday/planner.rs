//! Forge's bounded search over ordered five-card piles.
use super::{Card, Game, PILE_SIZE, PileCard, Seat, draw_amount, role, winner};

#[derive(Clone, Copy)]
struct Spec<'a> {
    name: &'a str,
    cost: i32,
    draw: usize,
    gain: i32,
    life: i32,
    winner: bool,
    protection: bool,
}
impl<'a> Spec<'a> {
    fn new(c: &Card<'a>) -> Self {
        let name = c.name;
        let mut s = Self {
            name,
            cost: 0,
            draw: 0,
            gain: 0,
            life: 0,
            winner: winner(c),
            protection: false,
        };
        if s.winner {
            return s;
        }
        if role(c, "DOOMSDAY_DRAW") {
            match name {
                "Gitaxian Probe" | "Street Wraith" => {
                    s.draw = 1;
                    s.life = 2;
                }
                "Gush" => {
                    s.draw = 2;
                    s.cost = 2;
                }
                _ => {
                    s.draw = usize::from(draw_amount(c));
                    s.cost = c.printed_mana_value() as i32;
                }
            }
        } else if role(c, "DOOMSDAY_MANA") {
            match name {
                "Black Lotus" => s.gain = 3,
                "Dark Ritual" => {
                    s.gain = 3;
                    s.cost = 1;
                }
                "Mox Opal" => {}
                _ => s.gain = 1,
            }
        } else {
            s.protection = matches!(
                name,
                "Force of Will"
                    | "Force of Negation"
                    | "Flusterstorm"
                    | "Pact of Negation"
                    | "Mental Misstep"
                    | "Misdirection"
                    | "Daze"
                    | "Spell Pierce"
                    | "Spell Snare"
                    | "Mana Drain"
                    | "Counterspell"
                    | "Fierce Guardianship"
            );
        }
        s
    }
    fn useful(self) -> bool {
        self.winner || self.draw > 0 || self.gain > 0
    }
}
struct Start<'a> {
    mana: i32,
    blue: bool,
    castable: bool,
    life: i32,
    hand: Vec<Spec<'a>>,
}

impl<'a> Start<'a> {
    fn new(g: &Game<'a>, seat: Seat, resolving: bool) -> Self {
        let p = g.player(seat);
        let mut sources = 0;
        let (mut blue_only, mut black_only, mut dual) = (0, 0, 0);
        for b in p
            .battlefield
            .iter()
            .filter(|b| !b.tapped && b.power_toughness().is_none())
        {
            let base = p
                .effective_abilities(&b.card)
                .chain(b.card.hand_discard_mana)
                .filter(|a| a.can_pay_counters(b))
                .fold(0, |bits, a| bits | a.colors);
            let mask = b
                .card
                .mana_filters
                .iter()
                .fold(base, |bits, f| bits | p.mana_filter_output(f).colors());
            if mask == 0 {
                continue;
            }
            sources += 1;
            match mask & 6 {
                6 => dual += 1,
                4 => black_only += 1,
                2 => blue_only += 1,
                _ => {}
            }
        }
        let need_dual = 2 - blue_only.min(2);
        let buying = p.hand.iter().any(|c| role(c, "DOOMSDAY"));
        let mut mana = sources + p.mana_pool.len() as i32;
        let mut hand = Vec::new();
        let (mut hand_mana, mut any_color, mut ritual) = (0, 0, false);
        for c in p.hand.iter().filter(|c| !role(c, "DOOMSDAY")) {
            let s = Spec::new(c);
            if buying && s.gain > 0 {
                hand_mana += s.gain - s.cost;
                if s.cost == 0 {
                    any_color += s.gain;
                } else {
                    ritual = true;
                }
            } else {
                hand.push(s);
            }
        }
        let mut castable = true;
        if buying {
            let floating_black = p.mana_pool.iter().filter(|&&mask| mask & 4 != 0).count() as i32;
            let mut black = black_only + (dual - need_dual).max(0) + any_color + floating_black;
            if ritual && black >= 1 {
                black += 2;
            }
            castable = black >= 3;
            mana += hand_mana - 3;
        }
        let life = if buying || resolving {
            p.life - p.life.saturating_add(1) / 2
        } else {
            p.life
        };
        Self {
            mana,
            blue: dual >= need_dual,
            castable,
            life,
            hand,
        }
    }
    fn simulate(&self, pile: &[Spec<'a>]) -> Option<i32> {
        let (mut mana, mut life, mut drawn) = (self.mana, self.life, 0);
        let mut hand = self.hand.clone();
        loop {
            if pile.len() - drawn <= 2 && mana >= 3 && self.blue && hand.iter().any(|s| s.winner) {
                return Some(
                    1000 + 2 * (mana - 3)
                        + 3 * hand.iter().filter(|s| s.protection).count() as i32
                        + life,
                );
            }
            if let Some(i) = hand.iter().position(|s| s.gain > 0 && mana >= s.cost) {
                let s = hand.remove(i);
                mana += s.gain - s.cost;
                continue;
            }
            let mut best: Option<usize> = None;
            for (i, s) in hand.iter().enumerate() {
                if s.draw > 0
                    && mana >= s.cost
                    && life > s.life
                    && drawn + s.draw <= pile.len()
                    && best.is_none_or(|j| {
                        s.draw > hand[j].draw || s.draw == hand[j].draw && s.cost < hand[j].cost
                    })
                {
                    best = Some(i);
                }
            }
            let s = hand.remove(best?);
            life -= s.life;
            mana -= s.cost;
            hand.extend_from_slice(&pile[drawn..drawn + s.draw]);
            drawn += s.draw;
        }
    }
}

#[derive(Clone, Copy)]
struct Candidate<'a> {
    card: PileCard,
    spec: Spec<'a>,
}
fn candidates<'a>(options: impl IntoIterator<Item = (PileCard, Spec<'a>)>) -> Vec<Candidate<'a>> {
    let mut groups: Vec<(Spec, Vec<PileCard>)> = Vec::new();
    for (id, s) in options {
        if let Some((_, same)) = groups.iter_mut().find(|(c, _)| c.name == s.name) {
            same.push(id);
        } else {
            groups.push((s, vec![id]));
        }
    }
    let mut useful = Vec::new();
    let mut blanks = Vec::new();
    for (s, cards) in groups {
        let copies = if !s.winner && (s.useful() || s.protection) {
            2
        } else {
            1
        };
        for id in cards.into_iter().take(copies) {
            let candidate = Candidate { card: id, spec: s };
            if s.useful() {
                useful.push(candidate);
            } else if s.protection {
                blanks.insert(0, candidate);
            } else if blanks.len() < 3 {
                blanks.push(candidate);
            }
        }
    }
    useful.truncate(12);
    useful.extend(blanks.into_iter().take(3));
    useful
}
struct Search<'p, 'a> {
    start: &'p Start<'a>,
    candidates: &'p [Candidate<'a>],
    chosen: Vec<usize>,
    length: usize,
    best: Option<(i32, Vec<PileCard>)>,
    first_win: bool,
}
impl Search<'_, '_> {
    fn visit(&mut self, used: u16) {
        if self.chosen.len() == self.length {
            let mut pile = [self.candidates[0].spec; PILE_SIZE + 1];
            for (i, &j) in self.chosen.iter().enumerate() {
                pile[i] = self.candidates[j].spec;
            }
            if let Some(score) = self.start.simulate(&pile[..self.length])
                && self.best.as_ref().is_none_or(|b| score > b.0)
            {
                self.best = Some((
                    score,
                    self.chosen
                        .iter()
                        .map(|&i| self.candidates[i].card)
                        .collect(),
                ));
            }
            return;
        }
        for i in 0..self.candidates.len() {
            if used & (1 << i) != 0
                || (0..i).any(|j| {
                    used & (1 << j) == 0
                        && self.candidates[j].spec.name == self.candidates[i].spec.name
                })
            {
                continue;
            }
            self.chosen.push(i);
            self.visit(used | (1 << i));
            self.chosen.pop();
            if self.first_win && self.best.is_some() {
                return;
            }
        }
    }
}
impl Game<'_> {
    pub(super) fn planned_doomsday(
        &self,
        seat: Seat,
        resolving: bool,
        first_win: bool,
    ) -> Option<Vec<PileCard>> {
        let start = Start::new(self, seat, resolving);
        if !start.castable || !start.blue || !start.hand.iter().any(|s| s.draw > 0) {
            return None;
        }
        let p = self.player(seat);
        let options =
            candidates(
                p.library
                    .iter()
                    .rev()
                    .enumerate()
                    .map(|(depth, c)| (PileCard::Library(depth), Spec::new(c)))
                    .chain(p.graveyard.iter().filter_map(|c| {
                        Some((PileCard::Graveyard(c.graveyard_id?), Spec::new(c)))
                    })),
            );
        if options.len() < PILE_SIZE
            || (!start.hand.iter().any(|s| s.winner) && !options.iter().any(|c| c.spec.winner))
        {
            return None;
        }
        let mut search = Search {
            start: &start,
            candidates: &options,
            chosen: Vec::with_capacity(PILE_SIZE),
            length: PILE_SIZE,
            best: None,
            first_win,
        };
        search.visit(0);
        search.best.map(|(_, ids)| ids)
    }
    /// Order already chosen cards from top to bottom, preserving ties in the original order.
    pub fn order_doomsday_options(&self, seat: Seat, options: &[Card]) -> Vec<usize> {
        self.order_doomsday_refs(seat, &options.iter().collect::<Vec<_>>(), false)
    }
    pub(super) fn order_doomsday_refs(
        &self,
        seat: Seat,
        options: &[&Card],
        resolving: bool,
    ) -> Vec<usize> {
        let start = Start::new(self, seat, resolving);
        if start.castable && (2..=PILE_SIZE + 1).contains(&options.len()) {
            let cards = options
                .iter()
                .enumerate()
                .map(|(i, c)| Candidate {
                    card: PileCard::Library(i),
                    spec: Spec::new(c),
                })
                .collect::<Vec<_>>();
            let mut search = Search {
                start: &start,
                candidates: &cards,
                chosen: Vec::new(),
                length: options.len(),
                best: None,
                first_win: false,
            };
            search.visit(0);
            if let Some((_, pile)) = search.best {
                return pile
                    .into_iter()
                    .map(|id| match id {
                        PileCard::Library(i) => i,
                        PileCard::Graveyard(_) => unreachable!(),
                    })
                    .collect();
            }
        }
        let mut indices = (0..options.len()).collect::<Vec<_>>();
        indices.sort_by_key(|&i| {
            (
                winner(options[i]),
                std::cmp::Reverse(super::score(options[i])),
            )
        });
        indices
    }
    pub fn doomsday_progress(&self, seat: Seat) -> i32 {
        let p = self.player(seat);
        let n = p.library.len();
        if n > 2 * PILE_SIZE {
            return 0;
        }
        if super::winner_available(p) {
            return if n <= PILE_SIZE {
                200 + 15 * (PILE_SIZE - n) as i32
            } else {
                60
            };
        }
        if n <= PILE_SIZE && p.library.iter().any(winner) {
            let pile = p.library.iter().rev().map(Spec::new).collect::<Vec<_>>();
            return 80
                + 15 * (PILE_SIZE - n) as i32
                + if Start::new(self, seat, false).simulate(&pile).is_some() {
                    100
                } else {
                    0
                };
        }
        -100
    }
}

impl Game<'_> {
    /// The pile search budgets mana from hand. Make those mana plays first if casting
    /// Doomsday directly would spend sources needed to draw the pile or cast its winner.
    pub(crate) fn fund_doomsday(&self, seat: Seat) -> Option<super::PilePlay> {
        use super::super::{CastFrom, Effect, Target};
        let p = self.player(seat);
        let cut = p
            .hand
            .iter()
            .position(|c| c.spell.contains(&Effect::Doomsday))?;
        if seat != self.active
            || !self.main_with_priority()
            || p.life < 4
            || p.library.len() <= 2 * PILE_SIZE
        {
            return None;
        }
        self.planned_doomsday(seat, false, true)?;
        let mut paid = self.clone();
        if paid
            .try_ai_cast(CastFrom::Hand(cut), |_| Target::None)
            .is_ok()
            && paid.planned_doomsday(seat, true, true).is_some()
        {
            return Some(super::PilePlay::Cast(cut, Target::None));
        }
        p.hand.iter().enumerate().find_map(|(i, c)| {
            (Spec::new(c).gain > 0 && self.payment_from(CastFrom::Hand(i), Target::None).is_ok())
                .then_some(super::PilePlay::Cast(i, Target::None))
        })
    }

    pub fn next_doomsday_play(
        &self,
        seat: Seat,
        candidates: impl IntoIterator<Item = usize>,
    ) -> Option<super::PilePlay> {
        use super::super::{CastFrom, Effect, Outcome, Phase, Target};
        use super::PilePlay;
        let p = self.player(seat);
        let n = p.library.len();
        if self.outcome != Outcome::InProgress
            || self.active != seat
            || self.stack_size() != 0
            || !matches!(self.phase, Phase::Main1 | Phase::Main2)
            || !(1..=PILE_SIZE).contains(&n)
            || (!super::winner_available(p) && !p.library.iter().any(winner))
        {
            return None;
        }
        let start = Start::new(self, seat, false);
        let pile = p.library.iter().rev().map(Spec::new).collect::<Vec<_>>();
        start.simulate(&pile)?;
        let mut best: Option<(Spec, PilePlay)> = None;
        let mut mana = None;
        for i in candidates {
            let Some(c) = p.hand.get(i) else {
                continue;
            };
            let s = Spec::new(c);
            let target = if c.spell.iter().any(|e| matches!(e, Effect::DrawPlayer(_))) {
                Target::Player(seat)
            } else {
                Target::None
            };
            let cast = || self.payment_from(CastFrom::Hand(i), target).is_ok();
            if s.winner && n <= 2 && start.blue && cast() {
                return Some(PilePlay::Cast(i, target));
            }
            if s.draw > 0
                && s.draw <= n
                && best.is_none_or(|(b, _)| s.draw > b.draw || s.draw == b.draw && s.cost < b.cost)
            {
                let action = if c.cycling.is_some() && self.can_cycle_hand_card(seat, i) {
                    Some(PilePlay::Cycle(i))
                } else if !c.has_type("Creature") && cast() {
                    Some(PilePlay::Cast(i, target))
                } else {
                    None
                };
                if let Some(action) = action {
                    best = Some((s, action));
                }
            } else if s.gain > 0 && mana.is_none() && cast() {
                mana = Some(PilePlay::Cast(i, target));
            }
        }
        best.map(|(_, play)| play).or(mana)
    }
}
