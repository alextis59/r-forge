//! Execute the original parameterized combo assembly scenario for each catalog entry with native card rules.
#[path = "combo_assembly/fixture.rs"]
mod fixture;

use forge_native::{catalog::Catalog, combo_catalog::Catalog as Combos, duel::parse_card};
use std::process::ExitCode;

fn main() -> Result<ExitCode, String> {
    let mut require_complete = false;
    for arg in std::env::args().skip(1) {
        if arg != "--require-complete" {
            return Err(format!("unknown option {arg}"));
        }
        require_complete = true;
    }
    let db = Catalog::installed()?;
    let read = |name: &str| {
        parse_card(db.get(name).ok_or_else(|| format!("unknown card {name}"))?)
            .map_err(|e| format!("{name}: {e}"))
    };
    let basics = ["Plains", "Island", "Swamp", "Mountain", "Forest"]
        .into_iter()
        .map(read)
        .collect::<Result<Vec<_>, _>>()?;
    let (mut passed, mut unsupported, mut failed) = (0, 0, 0);
    for e in Combos::bundled()
        .entries
        .iter()
        .filter(|e| !e.has_dedicated_play())
    {
        let mut pieces = Vec::new();
        let mut errors = Vec::new();
        for spec in &e.specs {
            match read(spec.split(" / ").next().unwrap()) {
                Ok(c) => pieces.push(c),
                Err(message) => errors.push(message),
            }
        }
        if !errors.is_empty() {
            unsupported += 1;
            println!("unsupported | {} | {}", e.name, errors.join(" | "));
        } else if let Err(message) = fixture::play(e, &pieces, &basics) {
            failed += 1;
            println!("failed | {} | {message}", e.name);
        } else {
            passed += 1;
            println!("passed | {}", e.name);
        }
    }
    let total = passed + unsupported + failed;
    println!(
        "{passed} of {total} full-turn assembly scenarios passed; {unsupported} require additional card rules; {failed} failed during play"
    );
    Ok(if failed == 0 && (!require_complete || unsupported == 0) {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    })
}
