use super::{LazyLock, Regex, Section};

static NAME: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^(?://\s*)?(?:deck|name\s?)[:=]\s*(?<name>[a-zA-Z0-9',/\-\s)\](\[#]+)\s*.*$")
        .unwrap()
});
static WORD: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^[^a-zA-Z]*\s*(?:[A-Za-z0-9_]+:\s*)?(?<word>[a-zA-Z]+)[^a-zA-Z]*$").unwrap()
});
static CMC: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)^[^a-zA-Z]*\s*cm?c\s?(?<n>[0-9]{1,2})[^0-9]*$").unwrap());
static RARITY: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^[^a-zA-Z]*\s*(?<rarity>(?:un)?common|(?:mythic)?\s*(?:rare)?|land|special)[^a-zA-Z]*$").unwrap()
});
static MANA: LazyLock<Regex> = LazyLock::new(|| {
    let color = r"(?:\{(?:w|u|b|r|g|c|m|wu|ub|br|rg|gw|wb|ur|bg|rw|gu)\}|white|blue|black|red|green|colou?rless|multicolou?r)";
    Regex::new(&format!(
        r"(?i)^[^a-zA-Z]*\s*(?<first>{color})(?:[\s|\-](?<second>{color}))?[^a-zA-Z]*$"
    ))
    .unwrap()
});
pub fn deck_name(line: &str) -> Option<&str> {
    Some(NAME.captures(line.trim())?.name("name")?.as_str())
}
pub(super) fn word(line: &str) -> Option<&str> {
    Some(WORD.captures(line.trim())?.name("word")?.as_str())
}
pub fn section_name(line: &str) -> Option<Section> {
    Section::named(word(line)?)
}
pub fn card_type(line: &str) -> Option<&str> {
    let w = word(line)?;
    let lower = w.to_ascii_lowercase();
    [
        "artifact",
        "battle",
        "conspiracy",
        "creature",
        "dungeon",
        "enchantment",
        "instant",
        "kindred",
        "land",
        "phenomenon",
        "plane",
        "planeswalker",
        "scheme",
        "sorcery",
        "tribal",
        "vanguard",
        "stickers",
        "sorceries",
        "aura",
        "mana",
        "spell",
        "other spell",
    ]
    .iter()
    .any(|prefix| lower.starts_with(prefix))
    .then_some(w)
}
pub fn rarity(line: &str) -> Option<&str> {
    Some(RARITY.captures(line.trim())?.name("rarity")?.as_str())
}
pub fn cmc(line: &str) -> Option<&str> {
    Some(CMC.captures(line.trim())?.name("n")?.as_str())
}

fn color(s: &str) -> (&'static str, &'static str) {
    match s {
        "w" | "white" => ("White", "W"),
        "u" | "blue" => ("Blue", "U"),
        "b" | "black" => ("Black", "B"),
        "r" | "red" => ("Red", "R"),
        "g" | "green" => ("Green", "G"),
        "c" | "colorless" | "colourless" => ("Colorless", "C"),
        _ => ("Multicolor", "M"),
    }
}
pub fn mana_label(line: &str, localize: impl Fn(&'static str) -> &str) -> Option<String> {
    let c = MANA.captures(line.trim())?;
    let first = c
        .name("first")?
        .as_str()
        .trim_matches(['{', '}'])
        .to_ascii_lowercase();
    let second = c
        .name("second")
        .map(|m| m.as_str().trim_matches(['{', '}']).to_ascii_lowercase());
    let (a, b) = if first.len() == 2 {
        (color(&first[..1]), Some(color(&first[1..])))
    } else {
        (color(&first), second.as_deref().map(color))
    };
    let label = |(name, symbol)| {
        if symbol == "M" {
            format!("{} {{W}}{{U}}{{B}}{{R}}{{G}}", localize(name))
        } else {
            format!("{} {{{symbol}}}", localize(name))
        }
    };
    let Some(b) = b.filter(|b| *b != a) else {
        return Some(label(a));
    };
    let pair = ["WU", "UB", "BR", "RG", "GW", "WB", "UR", "BG", "RW", "GU"]
        .into_iter()
        .find(|code| code.contains(a.1) && code.contains(b.1));
    Some(match pair {
        Some(code) => format!("{}/{} {{{code}}}", localize(a.0), localize(b.0)),
        None => format!("{} // {}", label(a), label(b)),
    })
}
