# r-forge handoff · 13 December 2026

## Scope

Continue the standalone local Rust port of [Card-Forge 2.0.16](https://github.com/Card-Forge/forge/tree/583714b8bfbd9cb04f8bc39ad95861190caf7691). The goal is full feature and test parity, verified against Java, with measured performance improvements. Work paused in Magic World after the Dauthi Voidwalker step. Resume here when requested. Magic World's production evaluator still runs Java. Integration, cloud deployment and changing that default are separate future decisions.

This repository contains the crate at its root. The [README](README.md) is the detailed behavior and benchmark record. The original Cargo package name, pinned data formats and cache paths remain stable. The installer, Commander deck data and Java Commander benchmark bridge are local snapshots from Magic World. No sibling checkout is needed. The reference bridge under tools/reference is for measurements only.

## Bootstrap

Use stable Rust with edition 2024 support, Node 22+, JDK 21, Bash, Git, curl, tar, bzip2, unzip and sha256sum. The existing machine already has the release, source and Java dependencies cached. From the repository root on a fresh machine run

```bash
export CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0
tools/install-forge.sh
export FORGE_SOURCE="${FORGE_SOURCE:-${XDG_CACHE_HOME:-$HOME/.cache}/magic-world/forge-src-2.0.16}"
if [ ! -e "$FORGE_SOURCE" ]; then
  git clone --branch forge-2.0.16 --depth 1 --filter=blob:none --no-checkout https://github.com/Card-Forge/forge "$FORGE_SOURCE"
  git -C "$FORGE_SOURCE" sparse-checkout set --no-cone '*/src/test/*' '/forge-gui-mobile/test/*' '/forge-gui-mobile/src/forge/adventure/util/ScreenAspectCorrection.java'
  git -C "$FORGE_SOURCE" checkout --quiet
fi
git -C "$FORGE_SOURCE" rev-parse HEAD
cargo build --locked --release
target/release/forge-native fixtures/decks/dimir_voidwalker.dck fixtures/decks/graveyard_return.dck 100 42
```

Check HEAD against the linked commit. FORGE_HOME can point to an extracted release containing the desktop jar and res/. The default is `$XDG_CACHE_HOME/magic-world/forge-2.0.16` with ~/.cache as fallback. Reference runs fetch checksummed Maven jars. For production Java source inspection in a sparse clone use `git -C "$FORGE_SOURCE" show HEAD:path/to/file.java`. Keep archives, dependency caches and target/ out of Git. The local target directory alone occupied over 8 GB. Limit Cargo jobs when linking many suites.

## Baseline and next work

* 1,730 of 1,744 upstream declarations pass in Rust. Run `node tools/parity.mjs --list` to enumerate the remaining three enabled and eleven disabled cases. The count measures test methods. Many methods cover multiple scenarios. It does not measure overall feature parity.
* 9,720 of 34,465 scripts compile (28.20%). Compiling is only the first check. Exercise choices, timing, costs, replacements, triggers, player visibility, rollback, AI and outcomes separately.
* Start with `FlatMonteCarloVintageSmokeTest.eachDeckPlaysATurn`. See tests/vintage_scam_spells.rs and fixtures/vintage-noncombo-decks.tsv. Five of eight smoke decks work. Abzan Initiative accepts 46/59 distinct cards, Red Prison 42/56 and Goblins 32/59. Together they lack 54 distinct scripts. Group missing cards by shared rules, add actual script fixtures and run all eight original scenarios before registering the method.
* For `SpellAbilityPickerSimulationTest.ensureAllLandsArePlayable`, run `tools/reference.sh --land-plays --details`. Require complete coverage before counting it. For `PerfPatchRulesTest.hashCodes_identicalToObjectsHash`, inspect the original assertions and compare actual Java hash behavior on identical inputs. Locate original source paths in upstream-tests.tsv.
* Review each disabled test individually, including GUI, model, image and draft dependencies. Preserve its upstream status and document what can be executed. Avoid treating skips or stand-ins as passing ports.
* After closing test gaps, reconcile the full upstream module and feature inventory against the Rust implementation. Include desktop/mobile behavior, network interoperability, multiplayer, deck formats, AI and complete card interactions. Track unsupported paths even where Java has no tests. The README records partial implementations and intentional differences, including the Channeler/Price Lynx trace.

## Development and evidence

Read src/catalog.rs and src/duel.rs for archive lookup and compilation, src/spell_script/ for script parsing, src/game.rs and src/game/ for state transitions, and src/monte_carlo/ for search. Start at src/main.rs for CLI options. Keep unsupported scripts explicit. Prefer implementing general rule behavior over special cases for card names.

For each upstream method, read its setup, parameter sets and assertions. Port them under tests/upstream/ and wire into tests/upstream.rs with the exact class and method mapping. Run the original Java class and the Rust port. Add its full ID to registered-ports.txt only after verifying behavior. Keep the pinned inventory intact. For new rules, pair a focused integration test with a Java trace in tools/ and a comparison in tools/reference.sh. Document discrepancies and rerun the affected suites.

```bash
cargo fmt --all -- --check
cargo clippy --locked --test voidwalker -- -D warnings
cargo test --locked --test voidwalker --test death_replacements --test exile_cast
tools/reference.sh --voidwalker-trace
node tools/parity.mjs --list
cargo run --release --locked --example card_coverage
cargo run --release --locked --example card_coverage -- --rules
node tools/duel-bench.mjs 100 --voidwalker
node tools/duel-bench.mjs 1 --commander --java-only
```

For broader verification run `cargo test --locked` and `tools/reference.sh` with sufficient time and disk. The parity tool runs the release upstream suite including ignored Rust tests and rejects regressions against registered IDs. It does not itself run Java. Final gates include `node tools/parity.mjs --require-complete`, `cargo run --release --locked --example card_coverage -- --require-complete` and `tools/reference.sh --land-plays --require-complete`. Expect failures until gaps are resolved. Also compare identical scripted positions and representative 100-game batches with reported seed, policy, environment and timing method.

## Last completed slice

Dauthi Voidwalker uses the pre-move battlefield for simultaneous deaths and marks opposing nontoken cards in exile. The affected player can prefer its replacement over Rest in Peace. Its tap and sacrifice ability grants permission for one specific visit to exile until cleanup. Normal timing and land limits apply. The heuristic weighs the available card against sacrificing the creature. Review src/game/zone.rs, board_ability.rs and exile_grant.rs alongside tests/voidwalker.rs and tools/VoidwalkerTrace.java.

The focused suites passed 43 tests. Ten trace checkpoints agreed with Java, including a card returning to exile. At seed 42 Dimir Voidwalker beat Graveyard Return 73–27 in Rust and 68–32 in Java with Monte Carlo off. Rust took 1.11 and 1.62 seconds wall time for 100 games. Java reported 134.776 seconds summed over individual games. These clocks differ and the engines shuffle and choose moves independently. Use the benchmark tool for comparable process timings.
