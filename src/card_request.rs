//! The name, set, art index and collector number in a Forge deck entry.
#[derive(Debug, PartialEq, Eq)]
pub struct Request<'a> {
    pub name: &'a str,
    pub foil: bool,
    pub edition: Option<&'a str>,
    pub art: Option<u8>,
    pub collector: Option<&'a str>,
}
pub fn is_foil(name: &str) -> bool {
    name.trim_end().ends_with('+')
}
pub fn with_foil(name: &str, foil: bool) -> String {
    let base = name.trim_end().strip_suffix('+').unwrap_or(name);
    if foil {
        format!("{base}+")
    } else {
        base.to_string()
    }
}
impl<'a> Request<'a> {
    pub fn parse(text: &'a str) -> Self {
        let mut parts = text.split('|').peekable();
        let raw = parts.next().unwrap_or_default();
        let foil = is_foil(raw);
        let name = if foil {
            raw.trim_end().strip_suffix('+').unwrap_or(raw)
        } else {
            raw
        };
        let edition = parts
            .next_if(|p| !p.bytes().all(|b| b.is_ascii_digit()) || p.is_empty())
            .filter(|&s| s != "???");
        let mut art = parts
            .next_if(|p| !p.is_empty() && p.len() <= 2 && p.bytes().all(|b| b.is_ascii_digit()))
            .and_then(|s| s.parse().ok());
        let collector = parts
            .next()
            .and_then(|x| x.strip_prefix('['))
            .and_then(|x| x.strip_suffix(']'));
        if art.is_none() && collector.is_none() {
            art = Some(1);
        }
        Self {
            name,
            foil,
            edition,
            art,
            collector,
        }
    }
}
pub enum Printing<'a> {
    Set,
    Art(i32),
    Collector(Option<&'a str>),
    ArtAndCollector(i32, Option<&'a str>),
}
pub fn compose(name: Option<&str>, edition: Option<&str>, printing: Printing) -> String {
    let name = name.unwrap_or("");
    let base = if name.contains('|') {
        Request::parse(name).name
    } else {
        name
    };
    let set = edition
        .filter(|s| !s.trim().is_empty() && *s != "???")
        .unwrap_or("");
    let mut result = format!("{base}|{set}");
    if let Printing::Art(n) | Printing::ArtAndCollector(n, _) = printing {
        result.push_str(&format!("|{}", n.max(1)));
    }
    if let Printing::Collector(n) | Printing::ArtAndCollector(_, n) = printing {
        result.push('|');
        if let Some(raw) = n {
            let raw = raw.trim();
            if !raw.starts_with('[') {
                result.push('[');
            }
            result.push_str(raw);
            if !raw.ends_with(']') {
                result.push(']');
            }
        }
    }
    result
}
