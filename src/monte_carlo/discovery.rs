//! Text-based discovery for spells. Activated abilities and mana-X plays have their own timing and target checks.
use crate::{
    ability::{field, front, svar},
    game::Card,
};

impl<'a> Card<'a> {
    /// Walk the first printed spell ability and its linked subabilities, in resolution order.
    pub fn first_spell_abilities(&self) -> impl Iterator<Item = (&'a str, &'a str)> {
        let script = self.script;
        let mut next = front(script)
            .filter_map(|line| line.strip_prefix("A:"))
            .find_map(|line| Some((field(line, "SP")?, line)));
        let mut followed = Vec::new();
        std::iter::from_fn(move || {
            let current = next.take()?;
            if let Some(key) = field(current.1, "SubAbility")
                && !followed.contains(&key)
                && let Some(line) = svar(script, key)
            {
                followed.push(key);
                next = field(line, "DB").map(|api| (api, line));
            }
            Some(current)
        })
    }

    /// Whether the main spell's effects qualify for discovery in the narrow or broad profile.
    pub fn discoverable_spell_effects(&self, broad: bool) -> bool {
        if self.is_land() || self.cost.x_symbols != 0 {
            return false;
        }
        if self.rollout_cantrip() {
            return true;
        }
        #[derive(PartialEq)]
        enum Kind {
            Creature,
            Strategic,
            Interaction,
        }
        let mut kind = self.has_type("Creature").then_some(Kind::Creature);
        let mut targets = 0;
        let mut target_api = None;
        let mut development = self.is_permanent_card();
        for (api, rule) in self.first_spell_abilities() {
            let targeted = field(rule, "ValidTgts").is_some();
            if targeted {
                targets += 1;
                target_api = Some(api);
            }
            if kind.is_none() {
                kind = match api {
                    "Draw" | "Dig" | "Scry" | "Surveil" | "Investigate" | "GainLife" => {
                        Some(Kind::Strategic)
                    }
                    "Counter" | "Destroy" | "DestroyAll" | "DamageAll" | "DealDamage" | "Fight"
                    | "Tap" | "TapAll" => Some(Kind::Interaction),
                    "ChangeZone" if targeted => Some(Kind::Interaction),
                    _ => None,
                };
            }
            if api == "Effect"
                && field(rule, "Abilities").is_some_and(|abilities| {
                    abilities.split(',').any(|name| {
                        svar(self.script, name.trim())
                            .is_some_and(|line| field(line, "AB") == Some("Mana"))
                    })
                })
            {
                return true;
            }
            development |= matches!(
                api,
                "Token" | "PutCounter" | "PutCounterAll" | "Animate" | "ChangeZone"
            );
        }
        match kind {
            Some(Kind::Strategic) => targets == 0,
            Some(Kind::Interaction) => {
                targets == 1 && matches!(target_api, Some("ChangeZone" | "Destroy" | "Tap"))
            }
            _ => broad && development && targets == 0 && !self.has_type("Aura"),
        }
    }
}
