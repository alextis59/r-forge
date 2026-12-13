//! Run the upstream one-turn Commander pair scenarios against the installed card scripts.
#[path = "commander_pairs/fixture.rs"]
mod fixture;

use fixture::{Fixture, ResultOfPair};
use forge_native::catalog::Catalog;
use std::process::ExitCode;

fn main() -> Result<ExitCode, String> {
    let mut args = std::env::args().skip(1);
    let mut stride = 50;
    let mut require_complete = false;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--stride" => {
                stride = args
                    .next()
                    .ok_or("expected a pair stride")?
                    .parse::<usize>()
                    .map_err(|_| "expected a positive pair stride")?
                    .max(1)
            }
            "--require-complete" => require_complete = true,
            _ => return Err(format!("unknown option {arg}")),
        }
    }
    let catalog = Catalog::installed()?;
    let fixture = Fixture::new(&catalog)?;
    let (mut passed, mut unsupported, mut failed, mut skipped) = (0, 0, 0, 0);
    for (index, pair) in fixture::cases(stride).enumerate() {
        let name = &pair.name;
        match fixture.run(pair, index as u64 + 42) {
            ResultOfPair::Skipped => {
                skipped += 1;
                println!("skipped | {name}");
            }
            ResultOfPair::Unsupported(error) => {
                unsupported += 1;
                println!("unsupported | {name} | {error}");
            }
            ResultOfPair::Failed(error) => {
                failed += 1;
                println!("failed | {name} | {error}");
            }
            ResultOfPair::Passed => {
                passed += 1;
                println!("passed | {name}");
            }
        }
    }
    let eligible = passed + unsupported + failed;
    println!(
        "{passed} of {eligible} eligible Commander pair scenarios passed; {unsupported} need additional card rules; {failed} failed during play; {skipped} skipped by the upstream fixture"
    );
    Ok(if failed == 0 && (!require_complete || unsupported == 0) {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    })
}
