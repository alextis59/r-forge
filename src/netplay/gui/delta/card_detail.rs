use super::{DeltaKey, DeltaState};
use crate::netplay::object_stream::{EnumClass, Value};
use std::fmt::Write;

impl DeltaState {
    /// Compose the current face's rules and match annotations from the viewer's state.
    /// The attachment separators are part of Forge's card detail markup.
    pub fn compose_card_text(&self, id: i32, can_show: bool) -> String {
        let card = DeltaKey::Card(id);
        let Some(face) = self.reference(card, "CurrentState") else {
            return String::new();
        };
        if !can_show || self.detail_text(face, "Name").is_empty() {
            return String::new();
        }

        let mut text = String::with_capacity(512);
        let kind = [
            ("Token", "Token"),
            ("TokenCard", "Token card"),
            ("IsEmblem", "Emblem"),
            ("IsBoon", "Boon"),
        ]
        .into_iter()
        .find_map(|(property, label)| self.detail_flag(card, property).then_some(label));
        if let Some(kind) = kind {
            text.push_str(kind);
            text.push('\n');
        } else if self.enum_is(card, "GamePieceType", "EFFECT") {
            text.push_str("Effect\n");
        }

        let mut rules = self.detail_text(face, "RulesText");
        if !rules.is_empty() {
            rules.push_str("\r\n\r\n");
        }
        let split = self.detail_flag(card, "SplitCard")
            && !self.detail_flag(card, "Facedown")
            && !self.enum_is(card, "Zone", "Battlefield")
            && !self.enum_is(card, "Zone", "Stack");
        match (
            self.reference(card, "LeftSplitState").filter(|_| split),
            self.reference(card, "RightSplitState").filter(|_| split),
        ) {
            (Some(left), Some(right)) => {
                for (prefix, state) in [("", left), ("\r\n\r\n", right)] {
                    let name = self.detail_text(state, "Name");
                    let ability = self.face_ability_text(state);
                    let _ = write!(rules, "{prefix}({name}) {ability}");
                }
            }
            _ => rules.push_str(&self.face_ability_text(face)),
        }
        let features = self.detail_text(card, "NonAbilityText");
        if !features.is_empty() {
            rules.push_str("\r\n \r\nNon ability features: \r\n");
            rules.push_str(&features.replace("CARDNAME", &self.detail_text(face, "Name")));
        }
        let stickers = self.detail_text(card, "Stickers");
        if !stickers.is_empty() {
            rules.push_str("\r\n\r\n");
            rules.push_str(&stickers);
        }
        rules.push_str(&self.detail_text(card, "Remembered"));
        text.push_str(
            &rules
                .trim()
                .replace("\\r", "\r")
                .replace("\\n", "\n")
                .replace(",,,", "\n")
                .replace("., ", ".\n"),
        );

        if self.detail_flag(card, "PhasedOut") {
            text.push_str("\nPhased Out");
        }
        if let Some(Value::Multiset(counters)) = self.data(card, "Counters") {
            for (counter, count) in counters {
                if *count > 0
                    && let Some(label) = counter.as_deref().and_then(counter_label)
                {
                    let _ = write!(text, "\n{label} counters: {count}");
                }
            }
        }
        for (property, label) in [
            ("Damage", "Damage"),
            ("AssignedDamage", "Assigned Damage"),
            ("ShieldCount", "Regeneration Shields"),
        ] {
            let amount = self.integer(card, property);
            if amount > 0 {
                let _ = write!(text, "\n{label}: {amount}");
            }
        }
        let prevented = self.integer(card, "PreventNextDamage");
        if prevented > 0 {
            let name = self.detail_text(face, "Name");
            let _ = write!(
                text,
                "\nPrevent the next {prevented} damage that would be dealt to {name} this turn."
            );
        }
        let attached = self.collection(card, "AttachedCards");
        if !attached.is_empty() {
            let attached = attached
                .iter()
                .map(|&key| self.detail_entity(key))
                .collect::<Vec<_>>()
                .join(", ");
            let _ = write!(text, "\n=Attached: {attached}=");
        }
        if let Some(entity) = self.reference(card, "EntityAttachedTo") {
            let label = if matches!(entity, DeltaKey::Player(_)) {
                "Enchanting"
            } else {
                "Attached to"
            };
            let _ = write!(text, "\n*{label} {}*", self.detail_entity(entity));
        }
        if let Some(owner) = self.reference(card, "Owner")
            && Some(owner) != self.reference(card, "Controller")
        {
            let _ = write!(text, "\n\nOwner: {}", self.detail_entity(owner));
        }
        text.trim().to_owned()
    }

    fn detail_entity(&self, key: DeltaKey) -> String {
        let name = self.detail_text(key, "Name");
        match key {
            DeltaKey::Card(_) if name.is_empty() && self.detail_flag(key, "Facedown") => {
                let hidden_id = self.integer(key, "HiddenId");
                if hidden_id > 0 {
                    format!("Face-down card (H{hidden_id})")
                } else {
                    "Face-down card".to_owned()
                }
            }
            DeltaKey::Card(id) if id > 0 && !name.is_empty() => format!("{name} ({id})"),
            _ => name,
        }
    }

    fn face_ability_text(&self, face: DeltaKey) -> String {
        if self.data(face, "AbilityText").is_some() {
            self.detail_text(face, "AbilityText")
        } else {
            self.detail_text(face, "OracleText")
        }
    }

    fn detail_text(&self, key: DeltaKey, name: &str) -> String {
        match self.data(key, name) {
            Some(Value::Text(text)) => text.to_string(),
            _ => String::new(),
        }
    }

    fn detail_flag(&self, key: DeltaKey, name: &str) -> bool {
        matches!(self.data(key, name), Some(Value::Boolean(true)))
    }

    fn enum_is(&self, key: DeltaKey, name: &str, expected: &str) -> bool {
        matches!(self.data(key, name), Some(Value::Enum(value))
            if value.name.0.iter().copied().eq(expected.encode_utf16()))
    }
}

fn counter_label(counter: &Value) -> Option<String> {
    match counter {
        Value::Text(name) => Some(name.to_string()),
        Value::Enum(value) if value.class == EnumClass::CounterEnumType => {
            let label = value.name.to_string();
            Some(match label.as_str() {
                "P1P1" => "+1/+1".to_owned(),
                "M1M1" => "-1/-1".to_owned(),
                _ => label
                    .chars()
                    .take(1)
                    .chain(label.chars().skip(1).map(|c| c.to_ascii_lowercase()))
                    .collect(),
            })
        }
        _ => None,
    }
}
