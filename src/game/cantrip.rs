//! The flat Monte Carlo picker reserves cheap draw spells once the AI expects to win.
use super::Card;
use crate::ability::field;

pub(crate) fn from_script(types: &str, script: &str, mana_value: u32) -> bool {
    let has = |t| types.split_whitespace().any(|s| s == t);
    if mana_value > 2 || has("Land") || has("Creature") || !(has("Instant") || has("Sorcery")) {
        return false;
    }
    let front = script.split("ALTERNATE").next().unwrap_or_default();
    for spell in front
        .lines()
        .filter_map(|l| l.strip_prefix("A:"))
        .filter(|l| field(l, "SP").is_some())
    {
        let mut line = spell;
        let mut seen = Vec::new();
        let mut replaces = false;
        loop {
            match field(line, "SP").or_else(|| field(line, "DB")) {
                Some("ChangeZone")
                    if field(line, "Origin") == Some("Hand")
                        && field(line, "Destination") == Some("Library") => {}
                Some(
                    api @ ("Draw"
                    | "Dig"
                    | "Scry"
                    | "Surveil"
                    | "RearrangeTopOfLibrary"
                    | "Mana"
                    | "RevealHand"
                    | "Reveal"),
                ) if api == "RevealHand" || field(line, "ValidTgts").is_none() => {
                    replaces |= matches!(api, "Draw" | "Dig");
                }
                _ => break,
            }
            let Some(key) = field(line, "SubAbility") else {
                if replaces {
                    return true;
                }
                break;
            };
            if seen.contains(&key) {
                break;
            }
            seen.push(key);
            let Some(next) = front
                .lines()
                .filter_map(|v| v.strip_prefix("SVar:")?.split_once(':'))
                .find_map(|(k, v)| (k == key).then_some(v))
            else {
                break;
            };
            line = next;
        }
    }
    false
}
impl Card<'_> {
    pub fn is_cantrip(&self) -> bool {
        self.opening
            .cantrip
            .unwrap_or_else(|| from_script(self.types, self.script, self.printed_mana_value()))
    }
}
