use forge_native::mana::{Color::*, ManaCost};
#[test]
fn testPayManaViaConvoke() {
    for (cost, pay, expected) in [
        (
            "1 W W",
            [White, Colorless, White],
            ["{1}{W}{W}", "{1}{W}", "{W}"],
        ),
        (
            "1 W W",
            [Colorless, White, White],
            ["{1}{W}{W}", "{W}{W}", "{W}"],
        ),
        (
            "1 W W",
            [Green, White, White],
            ["{1}{W}{W}", "{W}{W}", "{W}"],
        ),
        ("1 W G", [Green, Red, White], ["{1}{W}{G}", "{1}{W}", "{W}"]),
    ] {
        let mut cost = cost.parse::<ManaCost>().unwrap();
        for (color, remainder) in pay.into_iter().zip(expected) {
            assert_eq!(cost.to_string(), remainder);
            assert!(cost.convoke(color));
        }
        assert_eq!(cost.to_string(), "0");
    }
}
