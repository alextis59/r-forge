//! The X Forge's AI chooses for a mana cost, before it commits the payment.
use crate::game::{Game, Seat};
#[derive(Debug, Copy, Clone, Eq, PartialEq, Default)]
pub enum XChoice {
    #[default]
    Maximum,
    Chalice,
    Damage,
    DamageAll,
    Discard,
}
impl XChoice {
    pub fn for_ability(script: &str, activated: bool) -> Self {
        if !activated
            && script
                .lines()
                .any(|line| line.trim() == "Name:Chalice of the Void")
        {
            return Self::Chalice;
        }
        if !script
            .lines()
            .any(|line| line.trim() == "SVar:X:Count$xPaid")
        {
            return Self::Maximum;
        }
        let tag = if activated { "AB" } else { "SP" };
        for ability in script.lines().filter_map(|line| line.strip_prefix("A:")) {
            let mut f = ability
                .split('|')
                .filter_map(|part| part.trim().split_once('$'))
                .map(|(k, v)| (k.trim(), v.trim()));
            let Some((mode, api)) = f.next() else {
                continue;
            };
            if mode != tag {
                continue;
            }
            let dmg = f.clone().any(|p| p == ("NumDmg", "X"));
            match api {
                "DealDamage" if dmg => return Self::Damage,
                "DamageAll" if dmg && f.clone().any(|(k, _)| k == "ValidPlayers") => {
                    return Self::DamageAll;
                }
                "Discard" if f.any(|p| p == ("NumCards", "X")) => return Self::Discard,
                _ => {}
            }
        }
        Self::Maximum
    }
    pub fn adjust(self, g: &Game, seat: Seat, maximum: u16) -> u16 {
        let p = g.player(seat);
        let opp = g.player(seat.opponent());
        let capped = |n: u32| u32::from(maximum).min(n) as u16;
        match self {
            Self::Maximum => maximum,
            Self::Damage => {
                let largest = opp
                    .battlefield
                    .iter()
                    .filter_map(|b| {
                        b.power_toughness()
                            .map(|(_, t)| u32::from(t).saturating_sub(b.marked_damage()))
                    })
                    .max()
                    .unwrap_or(0);
                capped(largest.max(opp.life.max(1) as u32))
            }
            Self::DamageAll => capped(p.life.saturating_sub(1).min(opp.life).max(0) as u32),
            Self::Discard => maximum.min(u16::try_from(opp.hand.len()).unwrap_or(u16::MAX)),
            Self::Chalice => {
                let mut hits = [0usize; 3];
                for c in p
                    .hand
                    .iter()
                    .chain(&p.library)
                    .filter(|c| !c.has_type("Land"))
                {
                    if let Some(n) = hits.get_mut(c.printed_mana_value() as usize) {
                        *n += 1;
                    }
                }
                [1, 2, 0]
                    .into_iter()
                    .filter(|&x| x <= maximum)
                    .min_by_key(|&x| hits[usize::from(x)])
                    .unwrap_or(0)
            }
        }
    }
}
