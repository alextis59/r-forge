use forge_native::mana::{Color::*, ManaCost};
use std::io::{self, Write};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let symbols: Vec<_> = std::env::args().skip(1).collect();
    let colors = [White, Blue, Black, Red, Green, Colorless];
    let mut out = io::BufWriter::new(io::stdout().lock());
    for a in &symbols {
        for b in &symbols {
            let printed = format!("{a} {b}");
            let cost: ManaCost = printed.parse()?;
            for (first, &c) in colors.iter().enumerate() {
                for (second, &d) in colors.iter().enumerate() {
                    let mut unpaid = cost;
                    let paid = unpaid.convoke(c);
                    let middle = unpaid.to_string();
                    let done = unpaid.convoke(d);
                    writeln!(
                        out,
                        "{printed}|{first}{second}|{cost}|{paid}:{middle}|{done}:{unpaid}|{}",
                        unpaid.remaining()
                    )?;
                }
            }
        }
    }
    Ok(())
}
