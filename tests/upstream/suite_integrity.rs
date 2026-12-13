use std::{collections::BTreeMap, process::Command};

#[test]
fn testEveryTestClassCanBeInspectedByTestNG() {
    // Libtest resolves all registered tests, including those marked ignored, in this binary.
    // The pinned list makes it a failure if a previously verified port disappears.
    let listing = Command::new(std::env::current_exe().unwrap())
        .args(["--list", "--format", "terse"])
        .output()
        .unwrap();
    assert!(
        listing.status.success(),
        "libtest could not list the upstream ports"
    );
    let mut registered: BTreeMap<_, usize> = BTreeMap::new();
    for line in std::str::from_utf8(&listing.stdout).unwrap().lines() {
        let name = line
            .strip_suffix(": test")
            .expect("unexpected libtest registration");
        *registered.entry(name).or_default() += 1;
    }

    let mut upstream = BTreeMap::<_, Vec<_>>::new();
    for line in include_str!("../../upstream-tests.tsv").lines() {
        let (id, _) = line
            .split_once('\t')
            .expect("upstream method and test metadata");
        let (class, method) = id.rsplit_once('.').unwrap();
        let (_, suite) = class.rsplit_once('.').unwrap();
        upstream
            .entry(format!("{suite}::{method}"))
            .or_default()
            .push(id);
    }
    let mut problems = Vec::new();
    let mut names = BTreeMap::new();
    for (name, count) in registered {
        match (count, upstream.get(name).map(Vec::as_slice)) {
            (1, Some([id])) => {
                names.insert(*id, name);
            }
            _ => problems.push(format!(
                "{name} has {count} registrations and no unique upstream match"
            )),
        }
    }
    let required = include_str!("../../registered-ports.txt");
    assert!(!required.is_empty(), "expected at least one pinned port");
    let mut previous = "";
    for id in required.lines() {
        assert!(id > previous, "duplicate or out-of-order pinned port {id}");
        previous = id;
        if !names.contains_key(id) {
            problems.push(format!("missing previously registered port {id}"));
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}
