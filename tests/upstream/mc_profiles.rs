use forge_native::ai_profile::{Profile, defaults};

fn required_number(p: &Profile, key: &str) -> i32 {
    p.overrides()[key].trim().parse().unwrap()
}

#[test]
fn everyFlatMcKeyOfTheProfilesIsARealProperty() {
    for name in [
        "Default",
        "Reckless",
        "Cautious",
        "Experimental",
        "Hard",
        "Hardest",
    ] {
        let p = Profile::installed(name).unwrap();
        for key in p.overrides().keys().filter(|k| k.starts_with("FLAT_MC_")) {
            assert!(defaults().contains_key(key.as_str()), "{name}: {key}");
        }
    }
}

#[test]
fn theThreeProfilesHaveTheirOwnFlatMcSection() {
    for name in ["Reckless", "Cautious", "Experimental"] {
        let p = Profile::installed(name).unwrap();
        for &key in defaults().keys().filter(|k| k.starts_with("FLAT_MC_")) {
            if !matches!(key, "FLAT_MC_DECK_PLAN" | "FLAT_MC_MULLIGAN") {
                assert!(p.overrides().contains_key(key), "{name}: {key}");
            }
        }
    }
}

#[test]
fn theProfilesAreOrderedTheWayTheirNamesSay() {
    let [reckless, default, cautious, experimental] =
        ["Reckless", "Default", "Cautious", "Experimental"]
            .map(|name| Profile::installed(name).unwrap());
    for key in [
        "FLAT_MC_RISK_WEIGHT",
        "FLAT_MC_HOLD_MANA_WEIGHT",
        "FLAT_MC_HEURISTIC_BONUS",
        "FLAT_MC_OVERRIDE_MAJORITY",
    ] {
        let [r, d, c] = [&reckless, &default, &cautious].map(|p| required_number(p, key));
        assert!(r < d && d < c, "{key}: {r}, {d}, {c}");
    }
    assert_eq!(reckless.overrides()["FLAT_MC_CONSIDER_HOLDING"], "false");
    assert!(required_number(&cautious, "FLAT_MC_OPPONENT_LOOKAHEAD") > 0);
    assert_eq!(cautious.overrides()["FLAT_MC_REACTIVE"], "true");
    assert_eq!(reckless.overrides()["FLAT_MC_ATTACK"], "true");
    assert_eq!(experimental.overrides()["FLAT_MC_BROAD_DISCOVERY"], "true");
    assert_eq!(experimental.overrides()["FLAT_MC_ATTACK"], "true");
}
