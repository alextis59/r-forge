#!/usr/bin/env bash
# Run just the ported test methods from an original Forge checkout against the release jar.
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
cache=${XDG_CACHE_HOME:-$HOME/.cache}/magic-world
source_dir=${FORGE_SOURCE:-$cache/forge-src-2.0.16}
app=${FORGE_HOME:-$cache/forge-2.0.16}
jar="$app/forge-gui-desktop-2.0.16-jar-with-dependencies.jar"
deps="$cache/forge-test-deps"
tmp=$(mktemp -d)
trap 'rm -rf -- "$tmp"' EXIT
mkdir -p "$deps" "$tmp/classes" "$tmp/profile"
java "$root/tools/Inventory.java" "$source_dir" > "$tmp/inventory.tsv"
cmp "$tmp/inventory.tsv" "$root/upstream-tests.tsv"
cmp "$app/res/lists/TypeLists.txt" "$root/resources/lists/TypeLists.txt"
while read -r digest artifact; do
  name=${artifact##*/}.jar
  if ! (cd "$deps" && echo "$digest  $name" | sha256sum -c --status); then
    curl -fsSL --retry 2 "https://repo.maven.apache.org/maven2/$artifact.jar" -o "$tmp/$name"
    (cd "$tmp" && echo "$digest  $name" | sha256sum -c --status)
    mv "$tmp/$name" "$deps/$name"
  fi
  jars+=("$deps/$name")
done < "$root/tools/java-dependencies.txt"
cp=$(IFS=:; echo "${jars[*]}:$jar")
java -cp "$jar" "$root/tools/ProfileDefaults.java" > "$tmp/profile-defaults"
diff -u <(tail -n +2 "$root/resources/ai/property-defaults.txt") "$tmp/profile-defaults"
if [[ ${1:-} == --deck-generation-trace ]]; then
  javac -encoding UTF-8 -cp "$cp" -sourcepath "$source_dir/forge-gui-desktop/src/test/java" \
    -d "$tmp/classes" "$root/tools/DeckGenerationReference.java"
  (
    cd "$app"
    XDG_CONFIG_HOME="$tmp/profile/config" XDG_CACHE_HOME="$tmp/profile/cache" \
      java -Duser.home="$tmp/profile" -Djava.awt.headless=true -XX:ActiveProcessorCount=2 -Xmx1400m \
      -cp "$tmp/classes:$cp" DeckGenerationReference
  ) > "$tmp/java.log" 2>&1 || { tail -30 "$tmp/java.log" >&2; exit 1; }
  cargo test --manifest-path "$root/Cargo.toml" --locked --release --test deck_generation \
    -- --nocapture > "$tmp/rust.log" 2>&1 || { tail -30 "$tmp/rust.log" >&2; exit 1; }
  rg '^TRACE deck-generation\|' "$tmp/java.log" | LC_ALL=C sort > "$tmp/java.trace"
  rg -o 'TRACE deck-generation\|[^\r\n]+' "$tmp/rust.log" | LC_ALL=C sort > "$tmp/rust.trace"
  diff -u "$tmp/java.trace" "$tmp/rust.trace"
  echo "Verified $(wc -l < "$tmp/rust.trace") deck generation checkpoints against Java."
  exit 0
fi
if [[ ${1:-} == --commander-pairs ]]; then
  stride=${FORGE_PAIR_STRIDE:-50}
  [[ $stride =~ ^[1-9][0-9]*$ ]]
  javac -encoding UTF-8 -cp "$cp" -sourcepath "$source_dir/forge-gui-desktop/src/test/java" \
    -d "$tmp/classes" "$root/tools/CommanderPairsReference.java"
  (
    cd "$app"
    XDG_CONFIG_HOME="$tmp/profile/config" XDG_CACHE_HOME="$tmp/profile/cache" \
      java -Duser.home="$tmp/profile" -Djava.awt.headless=true -XX:ActiveProcessorCount=2 -Xmx1400m \
      -Dflatmc.pairs.stride="$stride" -cp "$tmp/classes:$cp" forge.ai.CommanderPairsReference
  ) > "$tmp/java.log" 2>&1 || { tail -30 "$tmp/java.log" >&2; exit 1; }
  cargo run --manifest-path "$root/Cargo.toml" --locked --release --quiet --example commander_pairs \
    -- --stride "$stride" > "$tmp/rust.log" 2>&1 || { tail -40 "$tmp/rust.log" >&2; exit 1; }
  sed -n 's/^PAIR //p' "$tmp/java.log" > "$tmp/java-pairs"
  awk -F ' [|] ' '/^(passed|failed|skipped|unsupported) \| / { print $2 }' "$tmp/rust.log" > "$tmp/rust-pairs"
  diff -u "$tmp/java-pairs" "$tmp/rust-pairs"
  rg '^Completed ' "$tmp/java.log"
  cat "$tmp/rust.log"
  exit 0
fi
if [[ ${1:-} == --commander-pair-cards-trace ]]; then
  javac -encoding UTF-8 -cp "$cp" -sourcepath "$source_dir/forge-gui-desktop/src/test/java" \
    -d "$tmp/classes" "$root/tools/CommanderPairCardsTrace.java"
  (
    cd "$app"
    XDG_CONFIG_HOME="$tmp/profile/config" XDG_CACHE_HOME="$tmp/profile/cache" \
      java -Duser.home="$tmp/profile" -Djava.awt.headless=true -XX:ActiveProcessorCount=2 -Xmx1400m \
      -cp "$tmp/classes:$cp" forge.ai.simulation.CommanderPairCardsTrace
  ) > "$tmp/java.log" 2>&1 || { tail -30 "$tmp/java.log" >&2; exit 1; }
  cargo test --manifest-path "$root/Cargo.toml" --locked --release --test commander_pair_cards \
    -- --nocapture --test-threads=1 > "$tmp/rust.log" 2>&1 || { tail -40 "$tmp/rust.log" >&2; exit 1; }
  rg '^TRACE commander-pairs\|' "$tmp/java.log" | LC_ALL=C sort > "$tmp/java.trace"
  rg -o 'TRACE commander-pairs\|[^\r\n]+' "$tmp/rust.log" | LC_ALL=C sort > "$tmp/rust.trace"
  diff -u "$tmp/java.trace" "$tmp/rust.trace"
  echo "Verified $(wc -l < "$tmp/rust.trace") Commander pair card checkpoints against Java."
  exit 0
fi
if [[ ${1:-} == --flatmc-benchmark ]]; then
  IFS=, read -r -a deck_files <<< "${FORGE_FLATMC_DECKS:-$root/fixtures/decks/goblin_burn.dck,$root/fixtures/decks/graveyard_return.dck}"
  if (( ${#deck_files[@]} < 2 || ${#deck_files[@]} % 2 != 0 )); then
    echo "FORGE_FLATMC_DECKS must contain pairs of deck paths." >&2
    exit 1
  fi
  for index in "${!deck_files[@]}"; do
    deck_files[index]=$(realpath -e -- "${deck_files[index]}")
  done
  FORGE_FLATMC_DECKS=$(IFS=,; echo "${deck_files[*]}")
  export FORGE_FLATMC_DECKS
  javac -encoding UTF-8 -cp "$cp" -sourcepath "$source_dir/forge-gui-desktop/src/test/java" \
    -d "$tmp/classes" "$root/tools/FlatMonteCarloBenchmarkReference.java"
  (
    cd "$app"
    XDG_CONFIG_HOME="$tmp/profile/config" XDG_CACHE_HOME="$tmp/profile/cache" \
      java -Duser.home="$tmp/profile" -Djava.awt.headless=true -XX:ActiveProcessorCount=2 -Xmx1400m \
      -Dflatmc.bench=true -Dflatmc.arms="${FORGE_FLATMC_ARMS:-H,MCnew}" \
      -Dflatmc.games="${FORGE_FLATMC_GAMES:-8}" -Dflatmc.timeout="${FORGE_FLATMC_TIMEOUT:-150}" \
      -Dflatmc.seed="${FORGE_FLATMC_SEED:-1000}" -Dflatmc.budget="${FORGE_FLATMC_BUDGET:-}" \
      -Dflatmc.decks="$FORGE_FLATMC_DECKS" -cp "$tmp/classes:$cp" forge.ai.FlatMonteCarloBenchmarkReference
  ) > "$tmp/java.log" 2>&1 || { tail -30 "$tmp/java.log" >&2; exit 1; }
  cargo test --manifest-path "$root/Cargo.toml" --locked --release --test upstream \
    FlatMonteCarloBenchmark::benchmark -- --exact --nocapture > "$tmp/rust.log" 2>&1 \
    || { tail -40 "$tmp/rust.log" >&2; exit 1; }
  for engine in java rust; do
    echo "Flat Monte Carlo benchmark with $engine"
    rg '^(GAME |MATCHUP |FLATMC-)' "$tmp/$engine.log"
  done
  exit 0
fi
if [[ ${1:-} == --storm-goldfish ]]; then
  javac -encoding UTF-8 -cp "$cp" -sourcepath "$source_dir/forge-gui-desktop/src/test/java" \
    -d "$tmp/classes" "$root/tools/StormGoldfishReference.java"
  (
    cd "$app"
    XDG_CONFIG_HOME="$tmp/profile/config" XDG_CACHE_HOME="$tmp/profile/cache" \
      java -Duser.home="$tmp/profile" -Djava.awt.headless=true -XX:ActiveProcessorCount=2 -Xmx1400m \
      -Dstorm.bench=true -Dstorm.games="${FORGE_STORM_GAMES:-6}" \
      -Dstorm.turns="${FORGE_STORM_TURNS:-5}" -Dstorm.mc="${FORGE_STORM_MC:-true}" \
      -Dstorm.seed="${FORGE_STORM_SEED:-4000}" -Dstorm.timeout="${FORGE_STORM_TIMEOUT:-120}" \
      -cp "$tmp/classes:$cp" forge.ai.simulation.StormGoldfishReference
  ) > "$tmp/java.log" 2>&1 || { tail -30 "$tmp/java.log" >&2; exit 1; }
  cargo test --manifest-path "$root/Cargo.toml" --locked --release --test upstream \
    StormGoldfishTest::goldfish -- --exact --nocapture > "$tmp/rust.log" 2>&1 \
    || { tail -40 "$tmp/rust.log" >&2; exit 1; }
  for engine in java rust; do
    echo "Storm goldfish with $engine"
    rg '^STORM-(GAME|SUMMARY)' "$tmp/$engine.log"
  done
  exit 0
fi
if [[ ${1:-} == --progress-window-trace ]]; then
  if [[ -z ${DISPLAY:-} ]]; then
    echo "The progress-window trace needs an X display such as Xvfb." >&2
    exit 1
  fi
  javac -encoding UTF-8 -cp "$cp" -d "$tmp/classes" "$root/tools/ProgressWindowTrace.java"
  (
    cd "$app"
    XDG_CONFIG_HOME="$tmp/profile/config" XDG_CACHE_HOME="$tmp/profile/cache" \
      timeout 90s java -Duser.home="$tmp/profile" -Djava.awt.headless=false -XX:ActiveProcessorCount=2 -Xmx1400m \
      -cp "$tmp/classes:$cp" ProgressWindowTrace
  ) > "$tmp/java-progress.log" 2>&1 || { tail -30 "$tmp/java-progress.log" >&2; exit 1; }
  GDK_BACKEND=x11 FORGE_PROGRESS_DISPLAY_TRACE=1 FORGE_HEADLESS=false \
    cargo test --manifest-path "$root/Cargo.toml" --locked --release --test upstream \
      GuiProgressBarWindowTest::guiProgressBarWindowTest1 -- --exact --nocapture > "$tmp/rust-progress.log" 2>&1 \
    || { tail -25 "$tmp/rust-progress.log" >&2; exit 1; }
  sed -n 's/^.*TRACE progress-window|/TRACE progress-window|/p' "$tmp/java-progress.log" > "$tmp/java-progress.trace"
  sed -n 's/^.*TRACE progress-window|/TRACE progress-window|/p' "$tmp/rust-progress.log" > "$tmp/rust-progress.trace"
  test -s "$tmp/java-progress.trace"
  diff -u "$tmp/java-progress.trace" "$tmp/rust-progress.trace"
  echo "Verified $(wc -l < "$tmp/rust-progress.trace") progress-window checkpoints against Java."
  exit 0
fi
if [[ ${1:-} == --event-records ]]; then
  suite_sources="$source_dir/forge-gui-desktop/src/test/java"
  javac -encoding UTF-8 -cp "$cp" -sourcepath "$suite_sources" -d "$tmp/classes" \
    "$root/tools/GameEventRecords.java" "$suite_sources/forge/game/event/GameEventSerializationTest.java"
  run=(java -Djava.awt.headless=true -XX:ActiveProcessorCount=2 -Xmx1400m -Duser.home="$tmp/profile" -cp "$tmp/classes:$cp")
  (
    cd "$app"
    export XDG_CONFIG_HOME="$tmp/profile/config" XDG_CACHE_HOME="$tmp/profile/cache"
    "${run[@]}" org.testng.TestNG -verbose 1 -usedefaultlisteners false \
      -testclass forge.game.event.GameEventSerializationTest
    "${run[@]}" forge.gamemodes.net.GameEventRecords schema > "$tmp/schema.tsv"
    "${run[@]}" forge.gamemodes.net.GameEventRecords capture > "$tmp/events.log" 2>&1
  )
  cmp "$tmp/schema.tsv" "$root/resources/netplay/game-event-records.tsv"
  sed -n '/^forge\.game\.event\./p' "$tmp/events.log" > "$tmp/java-events.tsv"
  FORGE_WIRE_EVENT_INPUT="$tmp/java-events.tsv" FORGE_WIRE_EVENT_OUTPUT="$tmp/rust-events.tsv" \
    cargo test --manifest-path "$root/Cargo.toml" --locked --release --test upstream \
    GameEventSerializationTest::testAllGameEventFieldsAreSerializable -- --exact
  (
    cd "$app"
    XDG_CONFIG_HOME="$tmp/profile/config" XDG_CACHE_HOME="$tmp/profile/cache" \
      "${run[@]}" forge.gamemodes.net.GameEventRecords verify "$tmp/rust-events.tsv" > "$tmp/verify.log" 2>&1
  ) || { tail -20 "$tmp/verify.log" >&2; exit 1; }
  echo "Java verified $(wc -l < "$tmp/rust-events.tsv") event records rebuilt by Rust."
  exit 0
fi
if [[ ${1:-} == --forwarder-interop ]]; then
  suite_sources="$source_dir/forge-gui-desktop/src/test/java"
  original="$suite_sources/forge/gui/control/GameEventForwarderTest.java"
  [[ $(rg -c -F 'new GameEventForwarder(gui)' "$original") == 1 ]]
  sed 's/new GameEventForwarder(gui)/ForwarderTrace.capture(game, gui)/' "$original" > "$tmp/GameEventForwarderTest.java"
  javac -encoding UTF-8 -cp "$cp" -sourcepath "$suite_sources" -d "$tmp/classes" \
    "$root/tools/ForwarderTrace.java" "$tmp/GameEventForwarderTest.java"
  mkdir "$tmp/forwarder"
  (
    cd "$app"
    XDG_CONFIG_HOME="$tmp/profile/config" XDG_CACHE_HOME="$tmp/profile/cache" \
      java -Djava.awt.headless=true -XX:ActiveProcessorCount=2 -Xmx1000m -Duser.home="$tmp/profile" \
        -Dforge.forwarder.trace="$tmp/forwarder" -cp "$tmp/classes:$cp" org.testng.TestNG \
        -verbose 1 -usedefaultlisteners false -listener forge.gui.control.ForwarderTrace \
        -testclass forge.gui.control.GameEventForwarderTest > "$tmp/forwarder.log" 2>&1
  ) || { tail -35 "$tmp/forwarder.log" >&2; exit 1; }
  rg 'Total tests run:' "$tmp/forwarder.log"
  [[ $(find "$tmp/forwarder" -maxdepth 1 -name '*.tsv' | wc -l) == 11 ]]
  if [[ ${2:-} == --capture ]]; then
    mkdir -p "$root/fixtures/netplay/forwarder"
    cp "$tmp/forwarder/"*.tsv "$root/fixtures/netplay/forwarder/"
  else
    diff -ru "$root/fixtures/netplay/forwarder" "$tmp/forwarder"
    cargo test --manifest-path "$root/Cargo.toml" --locked --release --test upstream GameEventForwarderTest
  fi
  exit 0
fi
if [[ ${1:-} == --client-interop ]]; then
  javac -encoding UTF-8 -cp "$cp" -sourcepath "$source_dir/forge-gui-desktop/src/test/java" \
    -d "$tmp/classes" "$root/tools/ClientInterop.java"
  client_java=(java -Duser.home="$tmp/profile" -Djava.awt.headless=true -XX:ActiveProcessorCount=2 \
    -Xmx1400m -cp "$tmp/classes:$cp" forge.net.ClientInterop)
  export XDG_CONFIG_HOME="$tmp/profile/config" XDG_CACHE_HOME="$tmp/profile/cache"
  if [[ ${2:-} == --card-details ]]; then
    FORGE_HOME="$app" FORGE_CARD_DETAIL_WIRE="$tmp/details.wire" \
      cargo test --manifest-path "$root/Cargo.toml" --locked --release \
      --test upstream PerfPatchFollowUpRulesTest::composeCardText_keepsTheMarkupAroundAttachmentLines
    cd "$app"
    "${client_java[@]}" verify-card-details "$tmp/details.wire"
    exit 0
  fi
  if [[ ${2:-} == --capture ]]; then
    cd "$app"
    "${client_java[@]}" capture "$root/fixtures/netplay/seated.wire"
    "${client_java[@]}" capture-resume "$root/fixtures/netplay/resume.wire"
    exit 0
  fi
  example=client_interop
  case ${2:-} in
    --native-host|--native-priority|--native-combat|--native-damage|--native-hand) example=hosted_match ;;
  esac
  cargo build --manifest-path "$root/Cargo.toml" --release --locked --message-format=json \
    --example "$example" > "$tmp/build.jsonl"
  binary=$(node --input-type=module - "$tmp/build.jsonl" "$example" <<'JS'
import { readFileSync } from "node:fs";
const artifacts = readFileSync(process.argv[2], "utf8").trim().split("\n").map(line => JSON.parse(line));
const binary = artifacts.find(entry => entry.reason === "compiler-artifact" && entry.target?.name === process.argv[3]);
if (!binary?.executable) throw new Error("Missing TCP interoperability example");
console.log(binary.executable);
JS
  )
  cd "$app"
  if [[ $example == hosted_match ]]; then
    host_args=("$tmp/port")
    client_method=receive-native-match
    client_result='^Java received .* native match deltas'
    if [[ ${2:-} == --native-priority ]]; then
      host_args+=(--remote-priority)
      client_method=play-native-match
      client_result='^Java verified [1-9][0-9]* native tap events, countered an AI spell'
    elif [[ ${2:-} == --native-combat ]]; then
      host_args+=(--remote-combat)
      client_method=play-native-combat
      client_result='^Java declared attackers and blockers, restored planned blocks, and checked combat damage'
    elif [[ ${2:-} == --native-damage ]]; then
      host_args+=(--remote-damage)
      client_method=play-native-damage
      client_result='^Java postponed an assignment, resynchronized, and assigned combat damage'
    elif [[ ${2:-} == --native-hand ]]; then
      host_args+=(--remote-hand)
      client_method=play-native-hand
      client_result='^Java cancelled, cycled, and played a land through the native host'
    fi
    FORGE_HOME="$app" "$binary" "${host_args[@]}" > "$tmp/server.log" 2>&1 &
  else
    "${client_java[@]}" verify "$root/fixtures/netplay/seated.wire" > "$tmp/fixture.log" 2>&1 || { tail -25 "$tmp/fixture.log" >&2; exit 1; }
    "${client_java[@]}" verify-resume "$root/fixtures/netplay/resume.wire" > "$tmp/fixture.log" 2>&1 || { tail -25 "$tmp/fixture.log" >&2; exit 1; }
    "${client_java[@]}" serve "$tmp/port" > "$tmp/server.log" 2>&1 &
  fi
  server_pid=$!
  trap 'kill "$server_pid" 2>/dev/null || true; wait "$server_pid" 2>/dev/null || true; rm -rf -- "$tmp"' EXIT
  for ((attempt = 0; attempt < 300; attempt++)); do
    [[ -s "$tmp/port" ]] && break
    kill -0 "$server_pid" 2>/dev/null || { tail -25 "$tmp/server.log" >&2; exit 1; }
    sleep 0.1
  done
  [[ -s "$tmp/port" ]] || { tail -25 "$tmp/server.log" >&2; exit 1; }
  if [[ $example == hosted_match ]]; then
    "${client_java[@]}" "$client_method" "$(cat "$tmp/port")" > "$tmp/client.log" 2>&1 || { tail -25 "$tmp/client.log" >&2; exit 1; }
    if rg 'Error (applying|creating)|NOT FOUND for delta application' "$tmp/client.log"; then exit 1; fi
    rg "$client_result" "$tmp/client.log"
    wait "$server_pid" || { tail -25 "$tmp/server.log" >&2; exit 1; }
    trap 'rm -rf -- "$tmp"' EXIT
    rg '^Rust hosted .* zero send errors' "$tmp/server.log"
    exit 0
  fi
  "$binary" "$(cat "$tmp/port")"
  wait "$server_pid" || { tail -25 "$tmp/server.log" >&2; exit 1; }
  trap 'rm -rf -- "$tmp"' EXIT
  rg '^Java received both login frames' "$tmp/server.log"
  rg '^Java received one resync request per snapshot' "$tmp/server.log"
  rg '^Java decoded the Rust-rebuilt in-combat snapshot' "$tmp/server.log"
  exit 0
fi
if [[ ${1:-} == --object-interop ]]; then
  javac -encoding UTF-8 -cp "$cp" -d "$tmp/classes" "$root/tools/ObjectStreamInterop.java"
  object_java=(java -Djava.awt.headless=true -Duser.home="$tmp/profile" -XX:ActiveProcessorCount=2
    -cp "$tmp/classes:$cp" forge.gamemodes.net.ObjectStreamInterop)
  if [[ ${2:-} == --capture ]]; then
    "${object_java[@]}" fixtures "$root/fixtures/netplay/objects"
    exit 0
  fi
  object_rust=(cargo run --manifest-path "$root/Cargo.toml" --release --locked --quiet --example object_stream_interop --)
  if [[ ${2:-} == --bench ]]; then
    "${object_java[@]}" bench > "$tmp/java.log"
    "${object_rust[@]}" --bench > "$tmp/rust.log"
    for runtime in java rust; do
      rg '^BENCH [0-9]+$' "$tmp/$runtime.log" | cut -d' ' -f2 | sort -n > "$tmp/rounds"
      [[ $(wc -l < "$tmp/rounds") == 7 ]]
      awk -v runtime="$runtime" 'NR==4 { printf "%s median for 1000 object stream round trips: %.3f ms\n", runtime, $1 / 1000000 }' "$tmp/rounds"
    done
    exit 0
  fi
  "${object_java[@]}" write "$tmp/java"
  "${object_rust[@]}" "$tmp/java" "$tmp/rust"
  "${object_java[@]}" verify "$tmp/rust"
  exit 0
fi
if [[ ${1:-} == --lobby-interop ]]; then
  javac -encoding UTF-8 -cp "$cp" -d "$tmp/classes" "$root/tools/LobbyInterop.java"
  lobby_java=(java -Djava.awt.headless=true -Duser.home="$tmp/profile" -cp "$tmp/classes:$cp" forge.gamemodes.net.LobbyInterop)
  "${lobby_java[@]}" write "$tmp/java.wire" > "$tmp/java.lobby"
  cargo run --manifest-path "$root/Cargo.toml" --release --locked --quiet --example lobby_interop -- \
    "$tmp/java.wire" "$tmp/rust.wire" > "$tmp/rust.lobby"
  diff -u "$tmp/java.lobby" "$tmp/rust.lobby"
  "${lobby_java[@]}" verify "$tmp/rust.wire"
  echo "Java verified seven lobby updates and seven authorized settings patches re-encoded in Rust."
  exit 0
fi
if [[ ${1:-} == --delta-interop ]]; then
  javac -encoding UTF-8 -cp "$cp" -d "$tmp/classes" "$root/tools/DeltaInterop.java"
  delta_java=(java -Djava.awt.headless=true -Duser.home="$tmp/profile" -cp "$tmp/classes:$cp" forge.gamemodes.replay.DeltaInterop)
  "${delta_java[@]}" write "$tmp/java.wire" "$tmp/java.frp" > "$tmp/java.delta"
  cargo run --manifest-path "$root/Cargo.toml" --release --locked --quiet --example delta_interop -- \
    "$tmp/java.wire" "$tmp/rust.wire" > "$tmp/rust.delta"
  diff -u "$tmp/java.delta" "$tmp/rust.delta"
  "${delta_java[@]}" verify "$tmp/rust.wire"
  cargo run --manifest-path "$root/Cargo.toml" --release --locked --quiet --bin forge-native -- \
    --replay-info "$tmp/java.frp" --events > "$tmp/inspector.jsonl"
  node --input-type=module - "$tmp/inspector.jsonl" <<'JS'
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
const rows = readFileSync(process.argv[2], "utf8").trim().split("\n").map(line => JSON.parse(line));
assert.equal(rows.length, 6);
assert.deepEqual(rows.slice(0, 4).map(row => row.delta.approximateStateBytes), [12, 24, 270, 898]);
assert.deepEqual(rows[1].delta.checksumProperties, [1, 5]);
assert.equal(rows[3].delta.newObjects, 4);
assert.equal(rows[4].method, "applyDelta");
assert.equal(rows[4].delta.eventCount, 1);
assert.equal(rows[4].delta.sequence, -1);
assert.equal(rows[5].frames, 5);
JS
  cat "$tmp/rust.delta"
  exit 0
fi
if [[ ${1:-} == --replay-interop ]]; then
  java -cp "$jar" "$root/tools/ChecksumLayout.java" "$app/res/languages" | sed -n '/^# Forge/,$p' > "$tmp/checksum-layout"
  cmp "$tmp/checksum-layout" "$root/resources/checksum-layout.tsv"
  javac -encoding UTF-8 -cp "$cp" -sourcepath "$source_dir/forge-gui-desktop/src/test/java" \
    -d "$tmp/classes" "$root/tools/ReplayInterop.java" "$root/tools/ReplayInteropArgs.java" \
    "$root/tools/ReplayGame.java" "$root/tools/ReplayDeltaState.java"
  replay_java=(java -Djava.awt.headless=true -Duser.home="$tmp/profile" -cp "$tmp/classes:$cp" forge.gamemodes.replay.ReplayInterop)
  if [[ ${2:-} == --text ]]; then
    "${replay_java[@]}" text > "$tmp/java-text.tsv"
    cargo run --manifest-path "$root/Cargo.toml" --release --locked --quiet --example remote_text -- "$tmp/java-text.tsv"
    exit 0
  fi
  if [[ ${2:-} == --bench ]]; then
    "${replay_java[@]}" bench
    cargo run --manifest-path "$root/Cargo.toml" --release --locked --quiet --example replay_interop -- --bench
    exit 0
  fi
  "${replay_java[@]}" methods > "$tmp/methods"
  cmp "$tmp/methods" "$root/resources/protocol-methods.txt"
  "${replay_java[@]}" write "$tmp/java.frp" "$tmp/java.wire"
  cargo run --manifest-path "$root/Cargo.toml" --release --locked --quiet --example replay_interop -- \
    "$tmp/java.frp" "$tmp/java.wire" "$tmp/rust.frp" "$tmp/rust.wire" "$tmp/copy.frp"
  cmp "$tmp/java.frp" "$tmp/copy.frp"
  "${replay_java[@]}" read "$tmp/rust.frp" "$tmp/rust.wire" 14
  "${replay_java[@]}" read "$tmp/copy.frp" "$tmp/rust.wire" 14
  mkdir "$tmp/java-events" "$tmp/rust-events"
  "${replay_java[@]}" wrap "$tmp/java-events"
  cargo run --manifest-path "$root/Cargo.toml" --release --locked --quiet --example replay_interop -- --wrapped "$tmp/java-events" "$tmp/rust-events"
  "${replay_java[@]}" unwrap "$tmp/rust-events"
  replay_fixture=()
  if [[ ${2:-} == --keywords ]]; then
    replay_fixture+=(-Dforge.replay.keywordFixture=true)
  fi
  replay_java_tool() (
    cd "$app"
    XDG_CONFIG_HOME="$tmp/profile/config" XDG_CACHE_HOME="$tmp/profile/cache" \
      java -Djava.awt.headless=true -XX:ActiveProcessorCount=2 -Xmx1000m -Duser.home="$tmp/profile" "${replay_fixture[@]}" \
        -cp "$tmp/classes:$cp" "$@"
  )
  replay_java_tool forge.gamemodes.replay.ReplayGame record "$tmp/match.frp" > "$tmp/match.log" 2>&1 || { tail -25 "$tmp/match.log" >&2; exit 1; }
  cargo run --manifest-path "$root/Cargo.toml" --release --locked --quiet --example replay_interop -- --game "$tmp/match.frp" "$tmp/rewritten.frp"
  replay_java_tool forge.gamemodes.replay.ReplayGame verify "$tmp/match.frp" "$tmp/rewritten.frp" > "$tmp/match.log" 2>&1 || { tail -25 "$tmp/match.log" >&2; exit 1; }
  rg '^Rust re-encoded ' "$tmp/match.log"
  cargo run --manifest-path "$root/Cargo.toml" --release --locked --quiet --example replay_interop -- --snapshots "$tmp/match.frp" "$tmp/snapshots.frp"
  replay_java_tool forge.gamemodes.replay.ReplayGame verify-snapshots "$tmp/match.frp" "$tmp/snapshots.frp" > "$tmp/snapshots.log" 2>&1 || { tail -25 "$tmp/snapshots.log" >&2; exit 1; }
  rg '^Java verified .* rebuilt match snapshots' "$tmp/snapshots.log"
  replay_java_tool forge.gamemodes.replay.ReplayDeltaState "$tmp/match.frp" > "$tmp/java-state.log" 2>&1 || { tail -25 "$tmp/java-state.log" >&2; exit 1; }
  rg '^(STATE|CHECKSUM) ' "$tmp/java-state.log" > "$tmp/java.state"
  cargo run --manifest-path "$root/Cargo.toml" --release --locked --quiet --example delta_interop -- \
    --state "$tmp/match.frp" "$tmp/java.state" > "$tmp/rust.state"
  diff -u "$tmp/java.state" "$tmp/rust.state"
  echo "Java and Rust matched $(rg -c '^STATE ' "$tmp/rust.state") replay delta states and their bundled event order."
  echo "Java and Rust matched $(rg -c '^CHECKSUM ' "$tmp/rust.state") sampled and stable checksums."
  cargo run --manifest-path "$root/Cargo.toml" --release --locked --quiet --example delta_interop -- \
    --rebuild "$tmp/match.frp" "$tmp/rebuilt-deltas.frp"
  replay_java_tool forge.gamemodes.replay.ReplayDeltaState "$tmp/rebuilt-deltas.frp" > "$tmp/rebuilt-state.log" 2>&1 || { tail -25 "$tmp/rebuilt-state.log" >&2; exit 1; }
  rg '^(STATE|CHECKSUM) ' "$tmp/rebuilt-state.log" > "$tmp/rebuilt.state"
  diff -u "$tmp/java.state" "$tmp/rebuilt.state"
  echo "Java applied the Rust-rebuilt deltas and reproduced the original state and event order."
  cargo run --manifest-path "$root/Cargo.toml" --release --locked --quiet --example delta_interop -- \
    --native-update "$tmp/match.frp" "$tmp/native-update.frp"
  replay_java_tool forge.gamemodes.replay.ReplayDeltaState "$tmp/native-update.frp" --native-update > "$tmp/native-update.log" 2>&1 || { tail -25 "$tmp/native-update.log" >&2; exit 1; }
  rg '^Java applied the Rust-authored update' "$tmp/native-update.log"
  replay_java_tool forge.gamemodes.replay.ReplayGame record-snapshots "$tmp/state-snapshots.frp" > "$tmp/state-snapshots.log" 2>&1 || { tail -25 "$tmp/state-snapshots.log" >&2; exit 1; }
  cargo run --manifest-path "$root/Cargo.toml" --release --locked --quiet --example delta_interop -- \
    --snapshot-diff "$tmp/state-snapshots.frp" "$tmp/derived-deltas.frp"
  replay_java_tool forge.gamemodes.replay.ReplayDeltaState "$tmp/state-snapshots.frp" --snapshots > "$tmp/state-snapshots.log" 2>&1 || { tail -25 "$tmp/state-snapshots.log" >&2; exit 1; }
  replay_java_tool forge.gamemodes.replay.ReplayDeltaState "$tmp/derived-deltas.frp" --derived-deltas > "$tmp/derived-deltas.log" 2>&1 || { tail -25 "$tmp/derived-deltas.log" >&2; exit 1; }
  if rg 'Error (applying|creating)|NOT FOUND for delta application' "$tmp/derived-deltas.log"; then exit 1; fi
  rg '^(STATE|STACK|COMBAT|CHECKSUM) ' "$tmp/state-snapshots.log" > "$tmp/state-snapshots.tsv"
  rg '^(STATE|STACK|COMBAT|CHECKSUM) ' "$tmp/derived-deltas.log" > "$tmp/derived-deltas.tsv"
  diff -u "$tmp/state-snapshots.tsv" "$tmp/derived-deltas.tsv"
  echo "Java applied $(rg -c '^STATE ' "$tmp/derived-deltas.tsv") Rust-derived state packets and matched the full snapshots, including combat and checksums."
  echo "The full snapshot recording used $(wc -c < "$tmp/state-snapshots.frp") bytes. The recording with deltas used $(wc -c < "$tmp/derived-deltas.frp") bytes."
  cargo run --manifest-path "$root/Cargo.toml" --release --locked --quiet --bin forge-native -- \
    --replay-info "$tmp/snapshots.frp" --events > "$tmp/inspector.jsonl"
  node --input-type=module - "$tmp/inspector.jsonl" <<'JS'
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
const rows = readFileSync(process.argv[2], "utf8").trim().split("\n").map(line => JSON.parse(line));
const snapshots = rows.filter(row => row.method === "setGameView");
assert(snapshots.length > 0);
for (const { gameView } of snapshots) {
  assert.equal(gameView.title, "Test (0-0)");
  assert.equal(gameView.players, 2);
  assert(Number.isInteger(gameView.gameId));
  assert(Number.isInteger(gameView.sequence));
}
const deltas = rows.filter(row => row.method === "applyDelta");
assert(deltas.length > 0);
assert(deltas.every(row => Number.isInteger(row.delta.eventCount)));
assert(deltas.some(row => row.delta.eventClasses?.length > 0));
JS
  echo "Both engines decoded 13 replay and wire messages each way. Java also decoded a state delta re-encoded by Rust. All 14 frames survived a byte-for-byte recording copy. Both engines resolved four wrapped card events."
  exit 0
fi
if [[ ${1:-} == --voidwalker-trace || ${1:-} == --channeler-price-trace || ${1:-} == --moonshadow-fog-trace || ${1:-} == --damage-choices-trace || ${1:-} == --vintage-interactions-trace || ${1:-} == --lantern-bilbo-trace || ${1:-} == --frog-flow-trace || ${1:-} == --vintage-scam-spells-trace || ${1:-} == --graveyard-recurrence-trace || ${1:-} == --discard-count-trace || ${1:-} == --converge-trace || ${1:-} == --graveyard-return-trace || ${1:-} == --targeted-destruction-trace || ${1:-} == --counter-costs-trace || ${1:-} == --murktide-trace || ${1:-} == --hogaak-trace || ${1:-} == --delve-trace || ${1:-} == --peacekeeper-trace || ${1:-} == --initiative-rules-trace || ${1:-} == --coin-flip-trace || ${1:-} == --paid-entry-copy-trace || ${1:-} == --counter-lifecycle-trace || ${1:-} == --spell-or-permanent-trace || ${1:-} == --graveyard-exile-trace || ${1:-} == --draw-triggers-trace || ${1:-} == --twists-trace || ${1:-} == --explore-trace || ${1:-} == --initiative-trace || ${1:-} == --bloodthirst-trace || ${1:-} == --mana-untap-trace || ${1:-} == --sticker-activation-trace || ${1:-} == --sticker-cast-trace || ${1:-} == --sticker-protection-trace || ${1:-} == --sticker-combat-trace || ${1:-} == --sticker-trait-trace || ${1:-} == --seek-trace || ${1:-} == --dice-trace || ${1:-} == --treasure-spent-trace || ${1:-} == --attraction-trace || ${1:-} == --conditional-land-trace || ${1:-} == --charge-mana-trace || ${1:-} == --storage-mana-trace || ${1:-} == --sacrifice-token-trace || ${1:-} == --sticker-grant-trace || ${1:-} == --permanent-copy-trace || ${1:-} == --target-trigger-trace || ${1:-} == --split-spell-trace || ${1:-} == --eldest-chapters-trace || ${1:-} == --distinct-reanimation-trace || ${1:-} == --siege-trace || ${1:-} == --phase-trigger-trace || ${1:-} == --phase-target-trace || ${1:-} == --spell-blink-trace || ${1:-} == --rebound-trace || ${1:-} == --self-prevention-trace || ${1:-} == --attachment-trigger-trace || ${1:-} == --entry-limit-trace || ${1:-} == --entry-condition-trace || ${1:-} == --named-group-trace || ${1:-} == --characteristic-amount-trace || ${1:-} == --chosen-type-trace || ${1:-} == --optional-entry-trace || ${1:-} == --entry-graveyard-trace || ${1:-} == --activation-lock-trace || ${1:-} == --land-play-trigger-trace || ${1:-} == --hand-placement-trace || ${1:-} == --mana-life-trace || ${1:-} == --life-recovery-trace || ${1:-} == --life-gain-trace || ${1:-} == --single-draw-trace || ${1:-} == --draw-exile-trace || ${1:-} == --draw-look-trace || ${1:-} == --board-cost-trace || ${1:-} == --escape-trace || ${1:-} == --bloodletter-trace || ${1:-} == --bloodletter-bench || ${1:-} == --entry-mana-trace || ${1:-} == --entry-mana-bench || ${1:-} == --flash-hulk-trace || ${1:-} == --scapeshift-trace || ${1:-} == --scepter-trace || ${1:-} == --scepter-bench || ${1:-} == --knowledge-pool-trace || ${1:-} == --knowledge-pool-bench || ${1:-} == --opposition-trace || ${1:-} == --opposition-bench || ${1:-} == --karn-artifacts-trace || ${1:-} == --metalworker-staff-trace || ${1:-} == --metalworker-staff-bench || ${1:-} == --ironworks-trace || ${1:-} == --ironworks-bench || ${1:-} == --architect-pili-trace || ${1:-} == --architect-pili-bench || ${1:-} == --urza-thopter-trace || ${1:-} == --urza-thopter-bench || ${1:-} == --splinter-twin-trace || ${1:-} == --splinter-twin-bench || ${1:-} == --ascendancy-trace || ${1:-} == --ascendancy-bench || ${1:-} == --worldgorger-trace || ${1:-} == --worldgorger-bench || ${1:-} == --marvel-trace || ${1:-} == --marvel-bench || ${1:-} == --drana-trace || ${1:-} == --drana-bench || ${1:-} == --storm-saga-trace || ${1:-} == --artifact-mana-trace || ${1:-} == --artifact-mana-bench || ${1:-} == --mindslaver-trace || ${1:-} == --mindslaver-bench || ${1:-} == --activation-copy-trace || ${1:-} == --activation-copy-bench || ${1:-} == --activation-cost-trace || ${1:-} == --activation-cost-bench ]]; then
  trace_args=()
  test_args=()
  case $1 in
    --sticker-activation-trace)
      trace=StickerGrantTrace
      test=sticker_traits
      marker=sticker-activation
      trace_args+=(activation-traits)
      ;;
    --sticker-cast-trace)
      trace=StickerGrantTrace
      test=sticker_traits
      marker=sticker-cast
      trace_args+=(cast-traits)
      ;;
    --sticker-protection-trace)
      trace=StickerGrantTrace
      test=sticker_traits
      marker=sticker-protection
      trace_args+=(protection-traits)
      ;;
    --sticker-combat-trace)
      trace=StickerGrantTrace
      test=sticker_traits
      marker=sticker-combat
      trace_args+=(combat-traits)
      ;;
    --sticker-trait-trace)
      trace=StickerGrantTrace
      test=sticker_traits
      marker=sticker-trait
      trace_args+=(traits)
      ;;
    --seek-trace)
      trace=SeekTrace
      test=seek
      marker=seek
      ;;
    --dice-trace)
      trace=DiceTrace
      test=dice
      marker=dice
      ;;
    --treasure-spent-trace)
      trace=TreasureSpentTrace
      test=treasure_spent
      marker=treasure-spent
      ;;
    --attraction-trace)
      trace=AttractionTrace
      test=attractions
      marker=attraction
      ;;
    --conditional-land-trace)
      trace=ConditionalLandTrace
      test=conditional_lands
      marker=conditional-land
      trace_args+=("$root/fixtures/conditional-lands.tsv")
      ;;
    --charge-mana-trace)
      trace=ChargeManaTrace
      test=charge_mana
      marker=charge-mana
      ;;
    --storage-mana-trace)
      trace=StorageManaTrace
      test=storage_mana
      marker=storage-mana
      trace_args+=("$root/fixtures/storage-lands.tsv")
      ;;
    --sacrifice-token-trace)
      trace=SacrificeTokenTrace
      test=sacrifice_token_abilities
      marker=sacrifice-token
      trace_args+=("$root/fixtures/sacrifice-token-abilities.tsv")
      ;;
    --sticker-grant-trace)
      trace=StickerGrantTrace
      test=sticker_grants
      marker=sticker-grant
      trace_args+=("$root/fixtures/sticker-attacks.tsv" "$root/fixtures/sticker-departures.tsv"
        "$root/fixtures/sticker-activations.tsv" "$root/fixtures/sticker-combat-hits.tsv"
        "$root/fixtures/printed-combat-hits.tsv")
      ;;
    --permanent-copy-trace)
      trace=PermanentCopyTrace
      test=upstream
      marker=permanent-copy
      test_args+=(--exact PerfPatchRulesTest::copyFrom_bumpsVersionsSoCopiedTraitsAreSeen)
      ;;
    --target-trigger-trace)
      trace=TargetTriggerTrace
      test=target_triggers
      marker=target-trigger
      ;;
    --split-spell-trace)
      trace=SplitSpellTrace
      test=split_spells
      marker=split-spell
      ;;
    --spell-or-permanent-trace)
      trace=SpellOrPermanentTrace
      test=stack_counters
      marker=spell-or-permanent
      ;;
    --counter-lifecycle-trace)
      trace=CounterLifecycleTrace
      test=counter_lifecycle
      marker=counter-lifecycle
      ;;
    --paid-entry-copy-trace)
      trace=PaidEntryCopyTrace
      test=paid_entry_copy
      marker=paid-entry-copy
      ;;
    --coin-flip-trace)
      trace=CoinFlipTrace
      test=coin_flip
      marker=coin-flip
      ;;
    --converge-trace)
      trace=ConvergeTrace
      test=converge
      marker=converge
      ;;
    --discard-count-trace)
      trace=DiscardCountTrace
      test=discard_count
      marker=discard-count
      ;;
    --graveyard-recurrence-trace)
      trace=GraveyardRecurrenceTrace
      test=graveyard_recurrence
      marker=graveyard-recurrence
      ;;
    --voidwalker-trace)
      trace=VoidwalkerTrace
      test=voidwalker
      marker=voidwalker
      ;;
    --channeler-price-trace)
      trace=ChannelerPriceTrace
      test=channeler_price
      marker=channeler-price
      ;;
    --moonshadow-fog-trace)
      trace=MoonshadowFogTrace
      test=moonshadow_fog
      marker=moonshadow-fog
      ;;
    --damage-choices-trace)
      trace=DamageChoicesTrace
      test=damage_choices
      marker=damage-choices
      ;;
    --vintage-interactions-trace)
      trace=VintageInteractionsTrace
      test=vintage_interactions
      marker=vintage-interactions
      ;;
    --lantern-bilbo-trace)
      trace=LanternBilboTrace
      test=lantern_bilbo
      marker=lantern-bilbo
      ;;
    --frog-flow-trace)
      trace=FrogFlowTrace
      test=frog_flow
      marker=frog-flow
      ;;
    --vintage-scam-spells-trace)
      trace=VintageScamSpellsTrace
      test=vintage_scam_spells
      marker=scam-spells
      ;;
    --graveyard-return-trace)
      trace=GraveyardReturnTrace
      test=graveyard_return_spells
      marker=graveyard-return
      ;;
    --targeted-destruction-trace)
      trace=TargetedDestructionTrace
      test=targeted_destruction
      marker=targeted-destruction
      ;;
    --counter-costs-trace)
      trace=CounterCostsTrace
      test=counter_costs
      marker=counter-costs
      ;;
    --murktide-trace)
      trace=MurktideTrace
      test=murktide
      marker=murktide
      ;;
    --hogaak-trace)
      trace=HogaakTrace
      test=hogaak
      marker=hogaak
      ;;
    --delve-trace)
      trace=DelveTrace
      test=delve
      marker=delve
      ;;
    --peacekeeper-trace)
      trace=InitiativeRulesTrace
      test=initiative_rules
      marker=peacekeeper
      trace_args+=(peacekeeper)
      test_args+=(peacekeeper)
      ;;
    --initiative-rules-trace)
      trace=InitiativeRulesTrace
      test=initiative_rules
      marker=initiative-rules
      ;;
    --eldest-chapters-trace)
      trace=EldestChaptersTrace
      test=saga_chapters
      marker=eldest-chapters
      ;;
    --distinct-reanimation-trace)
      trace=DistinctReanimationTrace
      test=distinct_reanimation
      marker=distinct-reanimation
      ;;
    --siege-trace)
      trace=SiegeTrace
      test=sieges
      marker=siege
      ;;
    --phase-trigger-trace)
      trace=PhaseTriggerTrace
      test=phase_triggers
      marker=phase-trigger
      ;;
    --phase-target-trace)
      trace=PhaseTargetTrace
      test=phase_targets
      marker=phase-target
      ;;
    --spell-blink-trace)
      trace=SpellBlinkTrace
      test=spell_blink
      marker=spell-blink
      ;;
    --rebound-trace)
      trace=ReboundTrace
      test=rebound
      marker=rebound
      ;;
    --self-prevention-trace)
      trace=SelfPreventionTrace
      test=damage_life_floor
      marker=self-prevention
      ;;
    --attachment-trigger-trace)
      trace=AttachmentTriggerTrace
      test=attachment_triggers
      marker=attachment-trigger
      ;;
    --entry-limit-trace)
      trace=EntryLimitTrace
      test=batch_entry
      marker=entry-limits
      ;;
    --entry-condition-trace)
      trace=EntryLimitTrace
      test=batch_entry
      marker=entry-conditions
      trace_args+=(conditions)
      ;;
    --named-group-trace)
      trace=EntryLimitTrace
      test=batch_entry
      marker=named-groups
      trace_args+=(named)
      ;;
    --characteristic-amount-trace)
      trace=CharacteristicAmountTrace
      test=characteristics
      marker=characteristic-amount
      ;;
    --chosen-type-trace)
      trace=ChosenTypeTrace
      test=chosen_type
      marker=chosen-type
      ;;
    --optional-entry-trace)
      trace=OptionalEntryTrace
      test=optional_entry
      marker=optional-entry
      ;;
    --entry-graveyard-trace)
      trace=EntryGraveyardTrace
      test=entry_graveyard
      marker=entry-graveyard
      ;;
    --activation-lock-trace)
      trace=ActivationLockTrace
      test=activation_locks
      marker=activation-lock
      ;;
    --land-play-trigger-trace)
      trace=LandPlayTriggerTrace
      test=land_play_triggers
      marker=played-land
      ;;
    --hand-placement-trace)
      trace=HandPlacementTrace
      test=hand_placement
      marker=hand-placement
      ;;
    --mana-life-trace)
      trace=ManaLifeTrace
      test=mana_life
      marker=mana-life
      ;;
    --mana-untap-trace)
      trace=ManaUntapTrace
      test=mana_untap
      marker=mana-untap
      trace_args+=("$root/fixtures/slow-mana-lands.tsv")
      test_args+=(--test-threads=1)
      ;;
    --twists-trace)
      trace=TwistsAndTurnsTrace
      test=twists_and_turns
      marker=twists
      test_args+=(--test-threads=1)
      ;;
    --draw-triggers-trace)
      trace=DrawTriggersTrace
      test=draw_triggers
      marker=draw-triggers
      test_args+=(--test-threads=1)
      ;;
    --graveyard-exile-trace)
      trace=PlayerGraveyardExileTrace
      test=player_graveyard_exile
      marker=graveyard-exile
      test_args+=(--test-threads=1)
      ;;
    --explore-trace)
      trace=ExploreTrace
      test=explore
      marker=explore
      test_args+=(--test-threads=1)
      ;;
    --initiative-trace)
      trace=InitiativeTrace
      test=initiative
      marker=initiative
      test_args+=(--test-threads=1)
      ;;
    --bloodthirst-trace)
      trace=BloodthirstTrace
      test=bloodthirst
      marker=bloodthirst
      test_args+=(--test-threads=1)
      ;;
    --life-recovery-trace)
      trace=LifeRecoveryTrace
      test=life_recovery
      marker=life-recovery
      ;;
    --life-gain-trace)
      trace=LifeGainTrace
      test=life_gain
      marker=life-gain
      ;;
    --single-draw-trace)
      trace=SingleDrawTrace
      test=single_draw
      marker=single-draw
      ;;
    --draw-exile-trace)
      trace=DrawExileTrace
      test=draw_exile
      marker=draw-exile
      ;;
    --board-cost-trace)
      trace=BoardCostTrace
      test=board_abilities
      marker=board-cost
      test_args+=(--test-threads=1)
      ;;
    --activation-cost-trace|--activation-cost-bench)
      trace=ActivationCostTrace
      test=activation_costs
      marker=activation-cost
      test_args+=(--test-threads=1)
      if [[ $1 == --activation-cost-bench ]]; then
        trace_args+=(--bench)
        test_args+=(--ignored --exact activation_cost_benchmark)
      fi
      ;;
    --activation-copy-trace|--activation-copy-bench)
      trace=ActivationCopyTrace
      test=activation_copies
      marker=activation-copy
      test_args+=(--test-threads=1)
      if [[ $1 == --activation-copy-bench ]]; then
        trace_args+=(--bench)
        test_args+=(--ignored --exact activation_copy_benchmark)
      fi
      ;;
    --storm-saga-trace)
      trace=StormSagaTrace
      test=storm_saga
      marker=storm-saga
      test_args+=(trace)
      ;;
    --artifact-mana-trace|--artifact-mana-bench)
      trace=ArtifactManaTrace
      test=artifact_mana
      marker=artifact-mana
      if [[ $1 == --artifact-mana-bench ]]; then
        trace_args+=(--bench)
        test_args+=(--ignored --exact artifact_mana_benchmark)
      else
        test_args+=(trace)
      fi
      ;;
    --mindslaver-trace|--mindslaver-bench)
      trace=MindslaverTrace
      test=mindslaver
      marker=mindslaver
      if [[ $1 == --mindslaver-bench ]]; then
        trace_args+=(--bench)
        test_args+=(--ignored --exact mindslaver_benchmark)
      else
        test_args+=(--exact mindslaver_trace)
      fi
      ;;
    --drana-trace|--drana-bench)
      trace=DranaLinvalaTrace
      test=drana_linvala
      marker=drana
      if [[ $1 == --drana-bench ]]; then
        trace_args+=(--bench)
        test_args+=(--ignored --exact drana_benchmark)
      else
        test_args+=(--exact drana_trace)
      fi
      ;;
    --marvel-trace|--marvel-bench)
      trace=AetherworksMarvelTrace
      test=aetherworks_marvel
      marker=marvel
      if [[ $1 == --marvel-bench ]]; then
        trace_args+=(--bench)
        test_args+=(--ignored --exact marvel_benchmark)
      else
        test_args+=(--exact marvel_trace)
      fi
      ;;
    --worldgorger-trace|--worldgorger-bench)
      trace=WorldgorgerTrace
      test=worldgorger
      marker=worldgorger
      if [[ $1 == --worldgorger-bench ]]; then
        trace_args+=(--bench)
        test_args+=(--ignored --exact worldgorger_benchmark)
      else
        test_args+=(--exact worldgorger_trace)
      fi
      ;;
    --ascendancy-trace|--ascendancy-bench)
      trace=AscendancyTrace
      test=ascendancy
      marker=ascendancy
      if [[ $1 == --ascendancy-bench ]]; then
        trace_args+=(--bench)
        test_args+=(--ignored --exact ascendancy_benchmark)
      else
        test_args+=(--exact ascendancy_trace)
      fi
      ;;
    --splinter-twin-trace|--splinter-twin-bench)
      trace=SplinterTwinTrace
      test=splinter_twin
      marker=splinter-twin
      if [[ $1 == --splinter-twin-bench ]]; then
        trace_args+=(--bench)
        test_args+=(--ignored --exact splinter_twin_benchmark)
      else
        test_args+=(--exact splinter_twin_trace)
      fi
      ;;
    --urza-thopter-trace|--urza-thopter-bench)
      trace=UrzaThopterTrace
      test=urza_thopter
      marker=urza-thopter
      test_args+=(--test-threads=1)
      if [[ $1 == --urza-thopter-bench ]]; then
        trace_args+=(--bench)
        test_args+=(--ignored --exact urza_thopter_benchmark)
      fi
      ;;
    --architect-pili-trace|--architect-pili-bench)
      trace=ArchitectPiliTrace
      test=architect_pili
      marker=architect-pili
      if [[ $1 == --architect-pili-bench ]]; then
        trace_args+=(--bench)
        test_args+=(--ignored --exact architect_pili_benchmark)
      else
        test_args+=(--exact architect_pili_trace)
      fi
      ;;
    --ironworks-trace|--ironworks-bench)
      trace=IronworksTrace
      test=ironworks
      marker=ironworks
      if [[ $1 == --ironworks-bench ]]; then
        trace_args+=(--bench)
        test_args+=(--ignored --exact ironworks_benchmark)
      else
        test_args+=(--exact ironworks_trace)
      fi
      ;;
    --metalworker-staff-trace|--metalworker-staff-bench)
      trace=MetalworkerStaffTrace
      test=metalworker_staff
      marker=metalworker-staff
      if [[ $1 == --metalworker-staff-bench ]]; then
        trace_args+=(--bench)
        test_args+=(--ignored --exact metalworker_staff_benchmark)
      else
        test_args+=(--exact metalworker_staff_trace)
      fi
      ;;
    --karn-artifacts-trace)
      trace=KarnArtifactsTrace
      test=karn_artifacts
      marker=karn-artifacts
      test_args+=(--exact karn_artifacts_trace)
      ;;
    --opposition-trace|--opposition-bench)
      trace=OppositionAgentTrace
      test=opposition_agent
      marker=opposition
      test_args+=(--test-threads=1)
      if [[ $1 == --opposition-bench ]]; then
        trace_args+=(--bench)
        test_args+=(--ignored --exact opposition_benchmark)
      fi
      ;;
    --knowledge-pool-trace|--knowledge-pool-bench)
      trace=KnowledgePoolTrace
      test=knowledge_pool
      marker=pool
      test_args+=(--test-threads=1)
      if [[ $1 == --knowledge-pool-bench ]]; then
        trace_args+=(--bench)
        test_args+=(--ignored --exact knowledge_pool_benchmark)
      fi
      ;;
    --scepter-trace|--scepter-bench)
      trace=ScepterTrace
      test=imprint
      marker=scepter
      test_args+=(--test-threads=1)
      if [[ $1 == --scepter-bench ]]; then
        trace_args+=(--bench)
        test_args+=(--ignored --exact scepter_benchmark)
      fi
      ;;
    --scapeshift-trace)
      trace=ScapeshiftTrace
      test=scapeshift
      marker=scapeshift
      test_args+=(--test-threads=1)
      ;;
    --flash-hulk-trace)
      trace=FlashHulkTrace
      test=flash_hulk
      marker=flash-hulk
      ;;
    --entry-mana-trace|--entry-mana-bench)
      trace=EntryManaTrace
      test=entry_mana
      marker=entry-mana
      test_args+=(--test-threads=1)
      if [[ $1 == --entry-mana-bench ]]; then
        trace_args+=(--bench)
        test_args+=(--ignored --exact echoes_benchmark)
      fi
      ;;
    --bloodletter-trace|--bloodletter-bench)
      trace=BloodletterTrace
      test=bloodletter
      marker=bloodletter
      test_args+=(--test-threads=1)
      if [[ $1 == --bloodletter-bench ]]; then
        trace_args+=(--bench)
        test_args+=(--ignored --exact life_loss_benchmark)
      fi
      ;;
    --escape-trace)
      trace=EscapeTrace
      test=graveyard_cast
      marker=escape
      ;;
    --draw-look-trace)
      trace=DrawLookTrace
      test=draw_look
      marker=draw-look
      ;;
  esac
  javac -encoding UTF-8 -cp "$cp" -sourcepath "$source_dir/forge-gui-desktop/src/test/java" \
    -d "$tmp/classes" "$root/tools/$trace.java"
  (
    cd "$app"
    XDG_CONFIG_HOME="$tmp/profile/config" XDG_CACHE_HOME="$tmp/profile/cache" \
      java -Duser.home="$tmp/profile" -Djava.awt.headless=true -XX:ActiveProcessorCount=2 -Xmx1400m \
      -cp "$tmp/classes:$cp" "forge.ai.simulation.$trace" "${trace_args[@]}"
  ) > "$tmp/java.log" 2>&1 || { tail -25 "$tmp/java.log" >&2; exit 1; }
  cargo test --manifest-path "$root/Cargo.toml" --locked --release --test "$test" \
    -- "${test_args[@]}" --nocapture > "$tmp/rust.log" 2>&1 || { tail -30 "$tmp/rust.log" >&2; exit 1; }
  if [[ $1 == --bloodletter-bench || $1 == --entry-mana-bench || $1 == --activation-copy-bench || $1 == --activation-cost-bench || $1 == --scepter-bench || $1 == --knowledge-pool-bench || $1 == --opposition-bench || $1 == --metalworker-staff-bench || $1 == --ironworks-bench || $1 == --architect-pili-bench || $1 == --urza-thopter-bench || $1 == --splinter-twin-bench || $1 == --ascendancy-bench || $1 == --worldgorger-bench || $1 == --marvel-bench || $1 == --drana-bench || $1 == --mindslaver-bench || $1 == --artifact-mana-bench ]]; then
    workload="100 life-loss events"
    if [[ $1 == --entry-mana-bench ]]; then workload="100 Sliver Queen and Mana Echoes sequences"; fi
    if [[ $1 == --activation-copy-bench ]]; then workload="100 Basalt Monolith and Rings of Brighthearth cycles"; fi
    if [[ $1 == --activation-cost-bench ]]; then workload="100 Grim Monolith and Power Artifact cycles"; fi
    if [[ $1 == --scepter-bench ]]; then workload="100 Isochron Scepter and Dramatic Reversal cycles"; fi
    if [[ $1 == --knowledge-pool-bench ]]; then workload="100 spells exiled under Teferi and Knowledge Pool"; fi
    if [[ $1 == --opposition-bench ]]; then workload="100 Maralen searches controlled by Opposition Agent"; fi
    if [[ $1 == --metalworker-staff-bench ]]; then workload="100 Metalworker and Staff of Domination cycles"; fi
    if [[ $1 == --ironworks-bench ]]; then workload="100 Ironworks, Scrap Trawler and Myr Retriever cycles"; fi
    if [[ $1 == --architect-pili-bench ]]; then workload="100 Grand Architect and Pili-Pala cycles followed by Lightning Bolt"; fi
    if [[ $1 == --urza-thopter-bench ]]; then workload="100 Urza and Thopter Foundry cycles returning Sword of the Meek"; fi
    if [[ $1 == --splinter-twin-bench ]]; then workload="100 Splinter Twin and Deceiver Exarch cycles"; fi
    if [[ $1 == --artifact-mana-bench ]]; then workload="100 two-spell sequences paid for by Mox Opal and Spire of Industry"; fi
    if [[ $1 == --mindslaver-bench ]]; then workload="100 Mindslaver activations and controlled turn transitions"; fi
    if [[ $1 == --drana-bench ]]; then workload="100 Urborg entry and removal cycles under Drana and Kormus Bell"; fi
    if [[ $1 == --marvel-bench ]]; then workload="100 Aetherworks Marvel activations and free Dragon casts"; fi
    if [[ $1 == --worldgorger-bench ]]; then workload="25 Worldgorger Dragon and Animate Dead cycles"; fi
    if [[ $1 == --ascendancy-bench ]]; then workload="100 Jeskai Ascendancy artifact bounce-and-cast cycles"; fi
    for runtime in java rust; do
      sed -nE 's/^.*BENCH ([0-9]+)$/\1/p' "$tmp/$runtime.log" | sort -n > "$tmp/rounds"
      [[ $(wc -l < "$tmp/rounds") == 7 ]]
      awk -v runtime="$runtime" -v workload="$workload" 'NR==4 {printf "%s median for %s: %.3f ms\n", runtime, workload, $1 / 1000000}' "$tmp/rounds"
    done
    exit 0
  fi
  sed -n "s/^.*TRACE $marker|/TRACE $marker|/p" "$tmp/java.log" | LC_ALL=C sort > "$tmp/java.trace"
  sed -n "s/^.*TRACE $marker|/TRACE $marker|/p" "$tmp/rust.log" | LC_ALL=C sort > "$tmp/rust.trace"
  test -s "$tmp/java.trace"
  diff -u "$tmp/java.trace" "$tmp/rust.trace"
  if [[ $marker == channeler-price ]]; then
    test "$(sed -n 's/^.*DIVERGENCE channeler-price|lynx-leaves-true|//p' "$tmp/java.log")" = '19|18'
    test "$(sed -n 's/^.*DIVERGENCE channeler-price|lynx-leaves-true|//p' "$tmp/rust.log")" = '19|20'
    echo "Verified the Sunspine Lynx difference after it leaves the battlefield under rule 611.3b."
  fi
  if [[ $marker == counter-costs ]]; then
    test "$(sed -n 's/^.*DIVERGENCE counter-costs|knot-ai-delve|//p' "$tmp/java.log")" = '0|17|0'
    test "$(sed -n 's/^.*DIVERGENCE counter-costs|knot-ai-delve|//p' "$tmp/rust.log")" = '2|20|2'
    echo "Verified the Logic Knot AI difference. Rust includes delve when choosing X."
  fi
  if [[ $marker == dice ]]; then
    test "$(sed -n 's/^.*DIVERGENCE dice|third-kept|//p' "$tmp/java.log")" = 0
    test "$(sed -n 's/^.*DIVERGENCE dice|third-kept|//p' "$tmp/rust.log")" = 1
    echo "Verified Resolute Veggiesaur's third kept die under rule 706.6."
    test "$(sed -n 's/^.*DIVERGENCE dice|lifetime-decline|//p' "$tmp/java.log")" = true
    test "$(sed -n 's/^.*DIVERGENCE dice|lifetime-decline|//p' "$tmp/rust.log")" = false
    echo "Verified the printed option to decline Lifetime Pass Holder's return."
  fi
  if [[ $marker == worldgorger ]]; then
    test "$(sed -n 's/^.*DIVERGENCE worldgorger|forced-loop|//p' "$tmp/java.log")" = continues
    test "$(sed -n 's/^.*DIVERGENCE worldgorger|forced-loop|//p' "$tmp/rust.log")" = draw
    echo "Verified the published draw for Worldgorger's forced loop. Java continues to resolve it."
  fi
  if [[ $marker == single-draw ]]; then
    test "$(sed -n 's/^.*DIVERGENCE single-draw|ormos-doubling|//p' "$tmp/java.log")" = 10
    test "$(sed -n 's/^.*DIVERGENCE single-draw|ormos-doubling|//p' "$tmp/rust.log")" = 20
    echo "Verified Ormos and Doubling Season with no draw cause: Java adds 10 counters, Rust adds 20 under rule 614.16."
  fi
  if [[ $marker == escape ]]; then
    test "$(sed -n 's/^.*DIVERGENCE escape|welder-cage|//p' "$tmp/java.log")" = 'true|false'
    test "$(sed -n 's/^.*DIVERGENCE escape|welder-cage|//p' "$tmp/rust.log")" = 'true|true'
    echo "Verified the Goblin Welder difference. Rust applies the sacrifice and return simultaneously."
  fi
  if [[ $marker == delve ]]; then
    test "$(sed -n 's/^.*DIVERGENCE delve|automatic-escape|//p' "$tmp/java.log")" = '1|4|7|3'
    echo "Verified the automatic escape difference. Rust reserves separate cards for the two costs."
  fi
  if [[ $marker == hogaak ]]; then
    test "$(sed -n 's/^.*DIVERGENCE hogaak|default-mana-creatures|//p' "$tmp/java.log")" = false
    echo "Verified the Java AI's mana-creature convoke preference and a legal explicit payment."
  fi
  if [[ $marker == sticker-grant ]]; then
    for branch in source-left protection; do
      test "$(sed -n "s/^.*DIVERGENCE sticker-grant|voyage-$branch|//p" "$tmp/java.log")" = '0|0|0'
      test "$(sed -n "s/^.*DIVERGENCE sticker-grant|voyage-$branch|//p" "$tmp/rust.log")" = '0|1|0'
    done
    test "$(sed -n 's/^.*DIVERGENCE sticker-grant|voyage-protection-before-sacrifice|//p' "$tmp/java.log")" = '1|1'
    echo "Verified two Last Voyage differences. Rust follows the Unfinity rulings for a departed source and protection from black."
  fi
  echo "Verified $(wc -l < "$tmp/rust.trace") $marker checkpoints against Java."
  if [[ $marker == draw-exile ]]; then
    sed -n '/^Shared Fate Java owner visibility/p' "$tmp/java.log"
  elif [[ $marker == life-gain ]]; then
    sed -n '/^Nefarious Lich replay with Lifelink attached/p' "$tmp/java.log"
  elif [[ $marker == drana ]]; then
    sed -n '/^Java passed the original Drana and Linvala combo assembly scenario/p' "$tmp/java.log"
  elif [[ $marker == marvel ]]; then
    sed -n '/^Java passed the original Aetherworks Marvel and Woodweaver/p' "$tmp/java.log"
  elif [[ $marker == worldgorger ]]; then
    sed -n '/^Java passed the original Worldgorger Dragon and Animate Dead combo assembly scenario/p' "$tmp/java.log"
  elif [[ $marker == ascendancy ]]; then
    sed -n '/^Java passed the original Jeskai Ascendancy and Retraction Helix combo assembly scenario/p' "$tmp/java.log"
  elif [[ $marker == splinter-twin ]]; then
    sed -n '/^Java passed the original Splinter Twin combo assembly scenario/p' "$tmp/java.log"
  elif [[ $marker == urza-thopter ]]; then
    sed -n '/^Java passed the original Urza, Thopter Foundry and Sword of the Meek combo assembly scenario/p' "$tmp/java.log"
  elif [[ $marker == architect-pili ]]; then
    sed -n '/^Java passed the original Pili-Pala and Grand Architect combo assembly scenario/p' "$tmp/java.log"
  elif [[ $marker == ironworks ]]; then
    sed -n '/^Java passed the original Ironworks, Scrap Trawler and Myr Retriever combo assembly scenario/p' "$tmp/java.log"
  elif [[ $marker == metalworker-staff ]]; then
    sed -n '/^Java passed the original Metalworker and Staff of Domination combo assembly scenario/p' "$tmp/java.log"
  elif [[ $marker == karn-artifacts ]]; then
    sed -n '/^Java passed the original Karn and Mycosynth Lattice combo assembly scenario/p' "$tmp/java.log"
  fi
  exit 0
fi
if [[ ${1:-} == --land-plays ]]; then
  shift
  javac -encoding UTF-8 -cp "$cp" -sourcepath "$source_dir/forge-gui-desktop/src/test/java" -d "$tmp/classes" "$root/tools/LandPlayReference.java"
  (
    cd "$app"
    XDG_CONFIG_HOME="$tmp/profile/config" XDG_CACHE_HOME="$tmp/profile/cache" \
      java -Duser.home="$tmp/profile" -Djava.awt.headless=true -XX:ActiveProcessorCount=2 -Xmx1400m -cp "$tmp/classes:$cp" forge.ai.simulation.LandPlayReference
  ) > "$tmp/land-plays.log" 2>&1 || { tail -25 "$tmp/land-plays.log" >&2; exit 1; }
  cargo run --manifest-path "$root/Cargo.toml" --release --locked --quiet --example land_play_coverage -- "$tmp/land-plays.log" "$@"
  exit 0
fi
if [[ ${1:-} == --mana-trace ]]; then
  symbols=(X 0 1 12 21 W U B R G C S W/U WB UB U/R BR B/G RW RG G/W GU C/W CU C/B CR C/G 2W 2/U 2B 2/R 2G WP U/P BP R/P GP BGP B/R/P GUP G/W/P RGP R/W/P UBP U/R/P WBP W/U/P)
  java -cp "$jar" "$root/tools/ManaTrace.java" "${symbols[@]}" > "$tmp/java.trace"
  cargo run --manifest-path "$root/Cargo.toml" --release --locked --quiet --example mana_trace -- "${symbols[@]}" > "$tmp/rust.trace"
  diff -q "$tmp/java.trace" "$tmp/rust.trace" || { diff -u "$tmp/java.trace" "$tmp/rust.trace" | head -30; exit 1; }
  echo "Verified $(wc -l < "$tmp/rust.trace") two-payment mana traces against Java."
  exit 0
fi
if [[ ${1:-} == --token-trace || ${1:-} == --printing-trace || ${1:-} == --lookup-trace || ${1:-} == --hints-trace || ${1:-} == --translation-trace || ${1:-} == --lazy-trace ]]; then
  class=forge.card.PrintingTrace
  example=printing_trace
  modes=(standard include-nonlegal art lookup)
  if [[ $1 == --lookup-trace ]]; then
    modes=(lookup)
    export FORGE_TRACE_IMAGES="$tmp/lookup-pictures"
    mkdir -p "$FORGE_TRACE_IMAGES/FE"
    touch "$FORGE_TRACE_IMAGES/FE/Hymn to Tourach2.fullborder.jpg" "$FORGE_TRACE_IMAGES/FE/Hymn to Tourach1.full.webp"
  fi
  if [[ $1 == --token-trace ]]; then
    class=forge.ai.TokenTrace
    example=token_trace
    modes=(tokens)
  fi
  if [[ $1 == --hints-trace ]]; then
    class=forge.ai.DeckHintsTrace
    example=deck_hints_trace
    modes=(hints)
  fi
  if [[ $1 == --lazy-trace ]]; then
    class=forge.card.LazyPrintTrace
    example=lazy_print_trace
    modes=(lazy)
  fi
  if [[ $1 == --translation-trace ]]; then
    class=forge.ai.TranslationTrace
    example=translation_trace
    modes=(translation)
  fi
  javac -encoding UTF-8 -cp "$cp" -sourcepath "$source_dir/forge-gui-desktop/src/test/java" -d "$tmp/classes" "$root/tools/${class##*.}.java"
  for mode in "${modes[@]}"; do
    flags=()
    case "$mode" in
      lazy) flags+=("$root/fixtures/lazy-printings.txt") ;;
      hints) flags+=("$root/fixtures/deck-hints.txt") ;;
      standard|tokens|translation) ;;
      *) flags+=("--$mode") ;;
    esac
    (
      cd "$app"
      XDG_CONFIG_HOME="$tmp/profile/config" XDG_CACHE_HOME="$tmp/profile/cache" \
        java -Duser.home="$tmp/profile" -Djava.awt.headless=true -XX:ActiveProcessorCount=2 -Xmx1600m \
        -cp "$tmp/classes:$cp" "$class" "${flags[@]}" > "$tmp/java.log" 2>&1
    ) || { tail -30 "$tmp/java.log" >&2; exit 1; }
    rg '^(ART|PRINT|RULE|TOKEN|INVALID|FALLBACK|LOOKUP|HINT|TEXT|LAZY)[[:space:]]' "$tmp/java.log" | LC_ALL=C sort > "$tmp/java.trace"
    cargo run --manifest-path "$root/Cargo.toml" --release --locked --quiet --example "$example" -- "${flags[@]}" | LC_ALL=C sort > "$tmp/rust.trace"
    if ! cmp -s "$tmp/java.trace" "$tmp/rust.trace"; then
      diff -u "$tmp/java.trace" "$tmp/rust.trace" | head -80
      exit 1
    fi
    test -s "$tmp/java.trace"
    label=printings
    if [[ $mode == tokens ]]; then label="token rules, printings, and fallback selections"; fi
    if [[ $mode == hints ]]; then label="deck hint candidate lists"; fi
    if [[ $mode == lazy ]]; then label="lazy printing operations"; fi
    if [[ $mode == translation ]]; then label="localized activated abilities"; fi
    if [[ $mode == art ]]; then label="art selections"; fi
    if [[ $mode == lookup ]]; then label="printing requests and set filters"; fi
    echo "Verified $(wc -l < "$tmp/java.trace") $label against Java ($mode)."
  done
  exit 0
fi
benchmark=
case ${1:-} in
  --creature-choice-bench|--spark-double-bench|--land-plan-bench|--goyf-bench|--undo-bench|--token-bench|--altar-bench|--filter-bench|--dredge-bench|--oracle-bench|--spy-bench|--stiflenought-bench|--vial-bench|--selection-bench|--target-choices-bench|--morph-bench|--station-bench|--redirection-bench|--flanking-bench|--ninjutsu-bench|--graveyard-bench|--heist-bench|--beam-bench|--loyalty-bench|--blink-bench|--creature-layers-bench|--heliod-bench|--donate-bench|--atog-bench|--persist-bench|--karn-restart-bench|--tide-bench)
    benchmark=${1#--}
    benchmark=${benchmark%-bench}
    ;;
esac
if [[ ${1:-} == --trace || ${1:-} == --color-layer-trace || ${1:-} == --restricted-mana-trace || -n $benchmark ]]; then
  javac -encoding UTF-8 -cp "$cp" -sourcepath "$source_dir/forge-gui-desktop/src/test/java" -d "$tmp/classes" "$root"/tools/*Trace.java
  (
    cd "$app"
    XDG_CONFIG_HOME="$tmp/profile/config" XDG_CACHE_HOME="$tmp/profile/cache" \
      java -Duser.home="$tmp/profile" -Djava.awt.headless=true -XX:ActiveProcessorCount=2 -Xmx1600m \
      -cp "$tmp/classes:$cp" forge.ai.CastingTrace "$1" "$root/fixtures/hold-values.tsv" "$root/fixtures/strategic-values.tsv" "$root/fixtures/selection-policy.tsv" "$root/fixtures/deck-plans.tsv" > "$tmp/java.log" 2>&1
  ) || { tail -30 "$tmp/java.log" >&2; exit 1; }
  if [[ ${1:-} == --color-layer-trace || ${1:-} == --restricted-mana-trace ]]; then
    pattern='^TRACE color-layer-'
    if [[ $1 == --restricted-mana-trace ]]; then
      pattern='^TRACE (cavern|restricted)-'
    fi
    rg "$pattern" "$tmp/java.log" > "$tmp/java.trace"
    cargo run --manifest-path "$root/Cargo.toml" --release --locked --quiet --example casting_trace -- "$1" > "$tmp/rust.trace"
    diff -u "$tmp/java.trace" "$tmp/rust.trace"
    cat "$tmp/rust.trace"
    exit 0
  fi
  if [[ -n $benchmark ]]; then
    cargo run --manifest-path "$root/Cargo.toml" --release --locked --quiet --example casting_trace -- "$1" > "$tmp/rust.log"
    workload="100 $benchmark sequences"
    if [[ $benchmark == creature-layers ]]; then
      workload="100 Humility entries and removals with six creatures in play"
    fi
    if [[ $benchmark == creature-choice ]]; then
      hands=$(wc -l < "$root/fixtures/creature-spell-hands.tsv")
      positions=$((hands * 4 * 2))
      rg '^TRACE tutor-hand-' "$tmp/java.log" > "$tmp/java.choices"
      rg '^TRACE tutor-hand-' "$tmp/rust.log" > "$tmp/rust.choices"
      [[ $(wc -l < "$tmp/java.choices") == $((positions * 8)) ]]
      cmp "$tmp/java.choices" "$tmp/rust.choices"
      workload="$positions mixed-hand cast and payment decisions"
    fi
    for runtime in java rust; do
      rg '^BENCH [0-9]+$' "$tmp/$runtime.log" | cut -d' ' -f2 | sort -n > "$tmp/rounds"
      [[ $(wc -l < "$tmp/rounds") == 7 ]]
      awk -v runtime="$runtime" -v workload="$workload" 'NR==4 {printf "%s median for %s: %.3f ms\n", runtime, workload, $1 / 1000000}' "$tmp/rounds"
    done
    exit 0
  fi
  rg '^TRACE ' "$tmp/java.log" > "$tmp/java.trace"
  cargo run --manifest-path "$root/Cargo.toml" --release --locked --quiet --example casting_trace > "$tmp/rust.trace"
  diff -u "$tmp/java.trace" "$tmp/rust.trace"
  cat "$tmp/rust.trace"
  exit 0
fi
node "$root/tools/parity.mjs" --reference-list > "$tmp/all-ports"
# Optional fully qualified suite or method names select a targeted reference run.
node --input-type=module - "$tmp/all-ports" "$@" > "$tmp/ports" <<'JS'
import { readFileSync } from "node:fs";
const [file, ...suites] = process.argv.slice(2);
const wanted = new Set(suites);
const seen = new Set();
for (const row of readFileSync(file, "utf8").split("\n")) {
  if (!row.includes("\t")) continue;
  const method = row.split("\t")[0];
  const suite = method.split(".").slice(0, -1).join(".");
  if (wanted.size && !wanted.has(suite) && !wanted.has(method)) continue;
  seen.add(suite);
  seen.add(method);
  console.log(row);
}
for (const suite of wanted)
  if (!seen.has(suite)) throw new Error("No passing native ports for " + suite);
JS
sources="$source_dir/forge-game/src/test/java:$source_dir/forge-gui-desktop/src/test/java:$source_dir/forge-gui/src/test/java:$source_dir/forge-gui-mobile/test:$source_dir/forge-gui-mobile/src"
compile_ports="$tmp/ports"
# The integrity suite must inspect all registered suites even on a targeted run.
if rg -q '^forge\.TestSuiteIntegrityTest\.' "$tmp/ports"; then
  compile_ports="$tmp/all-ports"
fi
mapfile -t paths < <(awk -F '\t' 'NF==3 {print $2}' "$compile_ports" | sort -u)
files=()
for path in "${paths[@]}"; do files+=("$source_dir/$path"); done
if rg -q '^forge\.net\.NetworkPlayIntegrationTest\.(testConfigurable|run(Quick|Comprehensive)DeltaSyncTest)' "$tmp/ports"; then
  # MultiProcessGameExecutor loads this class by name in a child JVM.
  files+=("$source_dir/forge-gui-desktop/src/test/java/forge/net/ComprehensiveGameRunner.java")
fi
if rg -q '^forge\.deck\.generate\.Generate[235]ColorDeckTest\.' "$tmp/ports"; then
  files+=("$root/tools/DeckGenerationReference.java")
fi
javac -cp "$cp" -d "$tmp/classes" "$root/tools/VerifyReference.java" "$root/tools/DesktopTestNG.java" "$root/tools/PortedDisabledTests.java"
javac -encoding UTF-8 -cp "$cp" -sourcepath "$sources" -d "$tmp/classes" "${files[@]}"
# Use TestNG's own discovery, providers and fixtures. Record actual passes from its XML report.
node --input-type=module - "$tmp/ports" "$tmp" <<'JS'
import fs from 'node:fs';
const [ports,dest]=process.argv.slice(2);
const rows=fs.readFileSync(ports,'utf8').split('\n').filter(s=>s.includes('\t'));
const className=row=>row.split('\t')[0].split('.').slice(0,-1).join('.');
const suites=Map.groupBy(rows,row=>{
  const name=className(row);
  if(row.startsWith('forge.net.NetworkPlayIntegrationTest.testUnifiedHarnessLocalMode\t')) return name+'.local';
  if(row.startsWith('forge.net.NetworkPlayIntegrationTest.testConfigurableParallel\t')) return name+'.batch-parallel';
  if(row.startsWith('forge.net.NetworkPlayIntegrationTest.testConfigurableSequential\t')) return name+'.batch-sequential';
  if(row.startsWith('forge.net.NetworkPlayIntegrationTest.runQuickDeltaSyncTest\t')) return name+'.batch-quick';
  if(row.startsWith('forge.net.NetworkPlayIntegrationTest.runComprehensiveDeltaSyncTest\t')) return name+'.batch-comprehensive';
  return name;
});
for(const [suite,entries] of suites){
  const name=className(entries[0]);
  fs.writeFileSync(dest+'/'+suite+'.tsv',entries.join('\n')+'\n');
  const methods=entries.map(row=>row.split('\t')[0].split('.').at(-1));
  fs.writeFileSync(dest+'/'+suite+'.xml','<!DOCTYPE suite SYSTEM "https://testng.org/testng-1.0.dtd"><suite name="Forge reference"><test name="Rust ports"><classes><class name="'+name+'"><methods>'+
    methods.map(method=>'<include name="'+method+'"/>').join('')+'</methods></class></classes></test></suite>');
}
JS
cd "$app"
# Forge's test fixtures manipulate FModel, language bundles and Mockito static mocks.
# Give each upstream class the isolation it gets in a fresh reference process.
for suite in "$tmp"/forge.*.xml; do
  cls=$(basename "$suite" .xml)
  cd "$app"
  options=()
  listeners=org.testng.reporters.XMLReporter
  if awk -F '\t' '$3 == "disabled" { found = 1 } END { exit !found }' "$tmp/$cls.tsv"; then
    listeners+=,PortedDisabledTests
    options+=("-Dforge.ports.list=$tmp/$cls.tsv")
  fi
  runner=org.testng.TestNG
  # These upstream data tests walk individual .txt scripts; the release ships those in a ZIP.
  case "$cls" in
    forge.gui.download.ScryfallSetSyncTest) runner=DesktopTestNG ;;
    forge.deck.generate.Generate[235]ColorDeckTest) runner=DeckGenerationReference ;;
    forge.net.embedded.ProtocolGuiGameInProcessTest)
      # The original test checks whether specific transport classes were loaded.
      options+=(--add-opens=java.base/java.lang=ALL-UNNAMED)
      ;;
    forge.net.NetworkPlayIntegrationTest.local|forge.net.NetworkPlayIntegrationTest.batch-*)
      # Use the same complete decks as the native scenarios. The original tests
      # start their lobbies and select their precons through TestDeckLoader.
      harness="$tmp/harness-$cls"
      mkdir -p "$harness/res/quest/precons" "$harness/res/quest/commanderprecons"
      for resource in "$app"/res/*; do
        [[ ${resource##*/} == quest ]] || ln -s "$resource" "$harness/res/"
      done
      for resource in "$app"/res/quest/*; do
        case ${resource##*/} in
          precons|commanderprecons) ;;
          *) ln -s "$resource" "$harness/res/quest/" ;;
        esac
      done
      ln -s "$root/fixtures/decks/goblin_burn.dck" "$harness/res/quest/precons/Goblin Burn.dck"
      ln -s "$root/fixtures/decks/najeela_warriors.dck" "$harness/res/quest/commanderprecons/Najeela Warriors.dck"
      options+=(-Drun.stress.tests=true)
      case "$cls" in
        *.batch-parallel|*.batch-sequential) options+=(-Dtest.batchSize=2) ;;
      esac
      cd "$harness"
      ;;
    forge.net.NetworkPlayIntegrationTest)
      if rg -q '^forge\.net\.NetworkPlayIntegrationTest\.analyzeLog\s' "$tmp/$cls.tsv"; then
        options+=(-Drun.stress.tests=true "-Dlog.input=$root/fixtures/netplay/network-logs" "-Dlog.output=$tmp/forge-network-report.md")
      fi
      ;;
    forge.ai.FlatMonteCarloScenarioTest|forge.ai.simulation.FlatMonteCarloEnhancementTest)
      # The difficulty-profile scenario locates its input relative to the desktop module.
      modules="$tmp/modules/$cls"
      mkdir -p "$modules/forge-gui" "$modules/forge-gui-desktop"
      ln -s "$app/res" "$modules/forge-gui/res"
      ln -s "$app/res" "$modules/forge-gui-desktop/res"
      cd "$modules/forge-gui-desktop"
      games=${FORGE_MC_BENCHMARK_GAMES:-2}
      [[ $games =~ ^[1-9][0-9]*$ ]]
      options+=("-Dforge.mcBenchmark=$games")
      ;;
    forge.CardRankerTest|forge.deck.CommanderBracketDataTest|forge.ai.simulation.AiCardListsDataTest|forge.ai.simulation.AiCombosDataTest|forge.item.DeckHintsTest)
      expanded="$tmp/expanded/res"
      if [[ ! -d "$expanded" ]]; then
        mkdir -p "$expanded/cardsfolder"
        for item in "$app"/res/*; do
          [[ ${item##*/} == cardsfolder ]] || ln -s "$item" "$expanded/"
        done
        unzip -q "$app/res/cardsfolder/cardsfolder.zip" -d "$expanded/cardsfolder"
      fi
      cd "$tmp/expanded"
      ;;
  esac
  profile="$tmp/profile/$cls"
  mkdir -p "$profile"
  java_child_env=()
  if [[ $cls == forge.net.NetworkPlayIntegrationTest.batch-* ]]; then
    # The original parallel runner only forwards selected JVM properties explicitly.
    java_child_options=${JAVA_TOOL_OPTIONS:-}
    java_child_options+=' -XX:ActiveProcessorCount=2 -Djava.awt.headless=true'
    java_child_options+=" -Duser.home=\"$profile\""
    java_child_env+=("JAVA_TOOL_OPTIONS=$java_child_options")
  fi
  java_status=0
  env "${java_child_env[@]}" XDG_CONFIG_HOME="$profile/config" XDG_CACHE_HOME="$profile/cache" \
    java -Duser.home="$profile" -Djava.awt.headless=true -XX:ActiveProcessorCount=2 -Xmx1600m "${options[@]}" \
    -cp "$tmp/classes:$cp" "$runner" -verbose 2 -usedefaultlisteners false \
    -listener "$listeners" -d "$tmp/$cls-report" "$suite" >"$tmp/java.log" 2>&1 || java_status=$?
  if (( java_status != 0 )) && { (( java_status != 1 )) ||
      [[ $cls != forge.gamesimulationtests.comprehensiverules.ComprehensiveRulesSection104 ||
         ! -f "$tmp/$cls-report/testng-results.xml" ]]; }; then
      echo "Reference failed for $cls" >&2
      rg -m 12 "Exception|Caused by|Error:|FAILED CONFIGURATION|Configuration Failures" "$tmp/java.log" >&2 || true
      if [[ -f "$tmp/$cls-report/testng-results.xml" ]]; then
        rg -m 6 'exception class=|Caused by:' "$tmp/$cls-report/testng-results.xml" >&2 || true
      fi
      tail -7 "$tmp/java.log"; exit 1;
  fi
  if [[ $listeners == *,PortedDisabledTests ]]; then
    rg '^Explicitly enabled original disabled test ' "$tmp/java.log"
  fi
  if [[ $cls == forge.card.CardDbPerformanceTests ]]; then
    rg '^\[(LEGACY|NEW)\]' "$tmp/java.log" || true
  fi
  java -cp "$tmp/classes" VerifyReference "$tmp/$cls.tsv" "$tmp/$cls-report/testng-results.xml" "$java_status"
  if [[ $cls == forge.net.NetworkPlayIntegrationTest ]] && rg -q '^forge\.net\.NetworkPlayIntegrationTest\.analyzeLog\s' "$tmp/$cls.tsv"; then
    rg -Fx '| 2 | 1 | 1 | 0 |' "$tmp/forge-network-report.md"
    rg -Fx '| 1 | 1 | 1 | 1 |' "$tmp/forge-network-report.md"
    rg -Fx '**Savings (overall):** 91.7% | **State only:** 91.6%' "$tmp/forge-network-report.md"
  fi
  if [[ $cls == forge.card.CardDbWithNoImageCardDbMockTestCase ]]; then
    # The subclass explicitly requires the parent lookup scenarios to run against its isolated empty image cache.
    awk -F '\t' -v child="$cls" '$1 ~ /^forge\.card\.CardDbCardMockTestCase\./ {sub(/^forge\.card\.CardDbCardMockTestCase/,child); print}' "$tmp/all-ports" > "$tmp/inherited.tsv"
    cat "$tmp/$cls.tsv" >> "$tmp/inherited.tsv"
    XDG_CONFIG_HOME="$profile/config" XDG_CACHE_HOME="$profile/cache" \
      java -Duser.home="$profile" -Djava.awt.headless=true -XX:ActiveProcessorCount=2 -Xmx1600m \
        -cp "$tmp/classes:$cp" org.testng.TestNG -usedefaultlisteners false -listener org.testng.reporters.XMLReporter \
        -d "$tmp/no-image-report" -testclass "$cls" > "$tmp/no-image.log" 2>&1 || { tail -20 "$tmp/no-image.log"; exit 1; }
    java -cp "$tmp/classes" VerifyReference "$tmp/inherited.tsv" "$tmp/no-image-report/testng-results.xml" | sed 's/^Verified/Including inherited cases, verified/'
  fi
done
