//! Compare stateful on-demand card and edition lookups with the original lazy Java database.
use forge_native::{
    catalog::Catalog,
    printing::{PrintDb, lazy::LazyPrintDb},
};
use std::fs;
fn main() -> Result<(), String> {
    let cards = Catalog::installed()?;
    let source = PrintDb::installed(&cards)?;
    let mut db = LazyPrintDb::new(&source);
    let data = fs::read_to_string(std::env::args().nth(1).ok_or("expected fixture path")?)
        .map_err(|e| e.to_string())?;
    for (step, line) in data.lines().enumerate() {
        let fields: Vec<_> = line.split('|').collect();
        let mut value = String::new();
        let found = match fields.as_slice() {
            ["load", name, set] => {
                db.load(name, Some(set));
                None
            }
            ["reset"] => {
                db.reset();
                None
            }
            ["all"] => {
                db.load_all();
                None
            }
            ["has", name] => {
                value = db.contains(name).to_string();
                None
            }
            ["get", name] => db.get_card(name),
            ["get", name, set] => db.get_card(&format!("{name}|{set}")),
            ["set", name, set] => db.from_set(name, set, None, None, false),
            _ => return Err(format!("invalid fixture {line}")),
        };
        if let Some(p) = found {
            value = format!("{}|{}|{}", p.print.name, p.edition.code, p.print.collector);
        }
        println!("LAZY\t{step}\t{line}\t{value}");
    }
    Ok(())
}
