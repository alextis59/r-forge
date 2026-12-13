use super::{CardTranslations, oracle::nickname};
use crate::{ability::field, printing::PrintDb};
use std::collections::{HashMap, HashSet};

fn cost_text(params: &str) -> Result<String, String> {
    let prefix = field(params, "PrecostDesc").map_or_else(String::new, |s| format!("{s} "));
    if let Some(description) = field(params, "CostDesc") {
        return Ok(format!("{prefix}{description} "));
    }
    if field(params, "AlternateCost").is_some() {
        return Err("unsupported alternate cost description".into());
    }
    let cost = field(params, "Cost").ok_or("missing activation cost")?;
    let mut mana = String::new();
    let mut actions = Vec::new();
    for symbol in cost.split_whitespace() {
        if let Some((order, label)) = action_cost(symbol) {
            actions.push((order, label));
        } else if symbol
            .bytes()
            .all(|c| b"0123456789WUBRGCSPXYZ/".contains(&c))
        {
            let symbol = if symbol.len() == 2
                && !symbol.bytes().all(|c| c.is_ascii_digit())
                && !symbol.contains('/')
            {
                format!("{}/{}", &symbol[..1], &symbol[1..])
            } else {
                symbol.to_owned()
            };
            mana.push_str(&format!("{{{symbol}}}"));
        } else {
            return Err(format!("unsupported activation cost description {symbol}"));
        }
    }
    if !mana.is_empty() {
        actions.push((-2, mana));
    }
    actions.sort_by_key(|(order, _)| *order);
    let separator = if prefix.starts_with("Equip") {
        ""
    } else {
        ": "
    };
    let shown = actions
        .into_iter()
        .map(|(_, label)| label)
        .collect::<Vec<_>>()
        .join(", ");
    Ok(format!("{prefix}{shown}{separator}"))
}

fn action_cost(symbol: &str) -> Option<(i8, String)> {
    let (rank, text) = match symbol {
        "T" => (-1, "{T}"),
        "Q" => (20, "{Q}"),
        "Sac<1/CARDNAME>" => (15, "Sacrifice CARDNAME"),
        "Sac<1/Creature>" => (15, "Sacrifice a creature"),
        "Sac<1/Artifact>" => (15, "Sacrifice an artifact"),
        "Sac<1/Land>" => (15, "Sacrifice a land"),
        "Sac<1/Permanent>" => (15, "Sacrifice a permanent"),
        "ExileFromHand<1/CARDNAME>" => (15, "Exile CARDNAME from your hand"),
        "Exile<1/CARDNAME>" => (15, "Exile CARDNAME"),
        "Discard<1/CARDNAME>" => (10, "Discard CARDNAME"),
        "Discard<1/Card>" => (10, "Discard a card"),
        "Discard<0/Hand>" => (10, "Discard your hand"),
        other => {
            let amount = other.strip_prefix("PayLife<")?.strip_suffix('>')?;
            amount.parse::<u32>().ok()?;
            return Some((7, format!("Pay {amount} life")));
        }
    };
    Some((rank, text.to_owned()))
}

impl CardTranslations {
    /// Display explicitly scripted activated abilities on the ordinary printing of this face.
    pub fn activated_texts(
        &mut self,
        face: &str,
        printings: &PrintDb,
    ) -> Result<Vec<String>, String> {
        let face = face.split("\nALTERNATE").next().unwrap_or(face);
        let name = face
            .lines()
            .find_map(|l| l.trim_start_matches('\u{feff}').strip_prefix("Name:"))
            .ok_or("missing face name")?;
        let oracle = face
            .lines()
            .find_map(|l| l.strip_prefix("Oracle:"))
            .unwrap_or("");
        // CardFactory passes the empty variant identifier for ordinary prints of a card
        // with variants. CardState's display lookup still uses the unsuffixed face name.
        let has_variants = face.lines().any(|l| l.starts_with("Variant:"))
            || printings
                .prints_of(name)
                .any(|p| !p.variant.is_empty() || !p.flavor_name.is_empty());
        self.register_face(name, oracle, has_variants.then_some(""));
        let translated = self.name(name);
        let vars: HashMap<_, _> = face
            .lines()
            .filter_map(|l| l.strip_prefix("SVar:")?.split_once(':'))
            .collect();
        let mut result = Vec::new();
        for root in face
            .lines()
            .filter_map(|l| l.strip_prefix("A:"))
            .filter(|s| field(s, "AB").is_some())
        {
            let mut nodes = Vec::new();
            let mut node = root;
            let mut seen = HashSet::new();
            loop {
                let raw = if let Some(body) = field(node, "SpellDescription") {
                    let cost = if nodes.is_empty() {
                        cost_text(node)?
                    } else {
                        String::new()
                    };
                    format!("{cost}{body}").replace("VERT", "|")
                } else {
                    String::new()
                };
                let text = self
                    .description(name, &raw)
                    .replace("CARDNAME", &translated)
                    .replace("NICKNAME", nickname(&translated))
                    .replace("ORIGINALHOST", &translated);
                nodes.push(text);
                let Some(next) = field(node, "SubAbility") else {
                    break;
                };
                if !seen.insert(next) {
                    return Err(format!("cyclic SubAbility {next}"));
                }
                node = vars
                    .get(next)
                    .ok_or_else(|| format!("missing SubAbility {next}"))?;
            }
            result.push(nodes.join(" "));
        }
        Ok(result)
    }
}
