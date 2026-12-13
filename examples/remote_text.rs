use forge_native::netplay::{
    JavaString,
    text::{for_display, for_log},
};

fn parse_units(hex: &str) -> Option<JavaString> {
    if hex == "-" {
        return None;
    }
    assert!(hex.is_ascii() && hex.len().is_multiple_of(4), "{hex}");
    let units = (0..hex.len())
        .step_by(4)
        .map(|start| u16::from_str_radix(&hex[start..start + 4], 16).unwrap())
        .collect();
    Some(JavaString(units))
}

fn main() -> std::io::Result<()> {
    let path = std::env::args_os().nth(1).expect("Java log text fixture");
    let source = std::fs::read_to_string(path)?;
    let mut cases = 0;
    for line in source.lines() {
        let fields: Vec<_> = line.split('\t').collect();
        let [limit, input, log, display] = fields.as_slice() else {
            panic!("expected four fields in Java text fixture");
        };
        let limit: usize = limit.parse().expect("UTF-16 text limit");
        let text = parse_units(input);
        assert_eq!(
            for_log(text.as_ref(), limit),
            parse_units(log),
            "log case {cases}"
        );
        assert_eq!(
            for_display(text.as_ref(), limit),
            parse_units(display),
            "display case {cases}"
        );
        cases += 1;
    }
    assert_eq!(cases, 72);
    println!("Rust matched Java's log and display output for {cases} remote text cases.");
    Ok(())
}
