//! Printed roles in Forge's go-wide, mill and affinity plans.
use crate::{ability::field, ai_lists::AiLists, game::dredge::has_linked_effect};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Role {
    #[default]
    Other,
    Enabler,
    Payoff,
    Tutor,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Roles {
    pub wide: Role,
    pub creature_copy: Role,
    pub mill: Role,
    pub affinity: Role,
    pub atog: Role,
    pub madness: Role,
}

impl Roles {
    pub fn read(name: &str, types: &str, script: &str, mv: u32) -> Self {
        let has_type = |ty| types.split_whitespace().any(|t| t == ty);
        if has_type("Land") {
            return Self::default();
        }
        let front = script.split("ALTERNATE").next().unwrap_or(script);
        let named = |role| AiLists::bundled().has(role, Some(name));
        let creature = has_type("Creature");
        let overrun = named("OVERRUN")
            || ((!creature || mv >= 5)
                && front.contains("PumpAll")
                && has_linked_effect(front, true, |op, a| {
                    let att = field(a, "NumAtt").unwrap_or("").trim_start_matches('+');
                    op == "PumpAll"
                        && field(a, "ValidCards").is_some_and(|s| s.contains("YouCtrl"))
                        && (att == "X" || att.parse::<u64>().is_ok_and(|n| n >= 3))
                }));
        let wide = if overrun {
            Role::Payoff
        } else if named("FINISHER_TUTOR") {
            Role::Tutor
        } else if mv <= 3
            && (creature
                || front
                    .lines()
                    .filter_map(|s| s.strip_prefix("A:"))
                    .any(|a| field(a, "SP").or_else(|| field(a, "AB")) == Some("Token")))
        {
            Role::Enabler
        } else {
            Role::Other
        };
        let mill = if named("MILL_PAYOFF") {
            Role::Payoff
        } else if front.contains("Mill")
            && has_linked_effect(front, true, |op, a| {
                op == "Mill"
                    && (field(a, "ValidTgts").is_some()
                        || field(a, "Defined").is_some_and(|s| s.contains("Opponent")))
            })
        {
            Role::Enabler
        } else {
            Role::Other
        };
        let affinity = if front
            .lines()
            .any(|s| s.starts_with("K:Affinity:") || s == "K:Improvise")
        {
            Role::Payoff
        } else if has_type("Artifact") && mv <= 2 {
            Role::Enabler
        } else {
            Role::Other
        };
        let mut grows = false;
        let mut cycles = false;
        let mut outlet = false;
        for line in front.lines() {
            cycles |= line.starts_with("K:Cycling:") || line.starts_with("K:TypeCycling:");
            let Some(a) = line.strip_prefix("A:") else {
                continue;
            };
            let Some(api) = field(a, "AB") else { continue };
            let Some(cost) = field(a, "Cost") else {
                continue;
            };
            grows |= creature && api == "Pump" && cost.contains("ExileFromGrave<");
            for kind in cost
                .split("Discard<")
                .skip(1)
                .filter_map(|s| s.split_once('>')?.0.split('/').nth(1))
            {
                let self_discard = matches!(kind, "CARDNAME" | "NICKNAME");
                cycles |= self_discard;
                outlet |= !self_discard;
                grows |= creature && api == "Pump" && !self_discard;
            }
        }
        let atog = if grows {
            Role::Payoff
        } else if cycles || has_type("Instant") || has_type("Sorcery") {
            Role::Enabler
        } else {
            Role::Other
        };
        let madness = if front.lines().any(|l| l.starts_with("K:Madness:")) {
            Role::Payoff
        } else if outlet
            || front.contains("Discard")
                && has_linked_effect(front, false, |op, l| {
                    op == "Discard" && field(l, "Defined").is_some_and(|s| s.contains("You"))
                })
        {
            Role::Enabler
        } else {
            Role::Other
        };
        let creature_copy = if named("COPY_ENGINE") {
            Role::Payoff
        } else if named("COPY_TARGET") {
            Role::Enabler
        } else {
            Role::Other
        };
        Self {
            creature_copy,
            madness,
            wide,
            mill,
            affinity,
            atog,
        }
    }
}
