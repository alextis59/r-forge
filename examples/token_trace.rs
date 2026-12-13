//! The same observable token records and unknown-host lookups as TokenTrace.java.
use forge_native::token::{TokenArt, TokenDb};

fn name(rules: &str) -> &str {
    rules
        .lines()
        .find_map(|l| l.trim_start_matches('\u{feff}').strip_prefix("Name:"))
        .unwrap()
}
fn main() -> Result<(), String> {
    let db = TokenDb::shared()?;
    for p in db.printings() {
        let Some(rules) = db.rules(&p.id) else {
            println!("INVALID\t{}\t{}", p.id, p.edition);
            continue;
        };
        let collector = if p.collector.is_empty() {
            "<unnumbered>"
        } else {
            &p.collector
        };
        println!(
            "TOKEN\t{}\t{}\t{}\t{}\t{}\t{}",
            p.id,
            name(rules),
            p.edition,
            collector,
            p.artist.as_deref().unwrap_or("null"),
            p.art
        );
    }
    for id in db.ids() {
        println!("RULE\t{id}\t{}", name(db.rules(id).unwrap()));
        let paper = db
            .get(id, "ZZQ", None, &TokenArt::default(), |_| 0)
            .unwrap();
        println!("FALLBACK\t{id}\t{}", paper.edition);
    }
    Ok(())
}
