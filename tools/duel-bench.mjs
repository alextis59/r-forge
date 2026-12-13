// Time the bundled decks through both CLIs. Their AI and shuffle policies differ.
import { execFileSync, spawnSync } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync } from "node:fs";
import { tmpdir, homedir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
const root = fileURLToPath(new URL("..", import.meta.url));
const lists = join(root, "fixtures", "decks");
const forge =
  process.env.FORGE_HOME ||
  join(
    process.env.XDG_CACHE_HOME || join(homedir(), ".cache"),
    "magic-world/forge-2.0.16",
  );
const games = Number(process.argv[2] ?? 100);
if (!Number.isSafeInteger(games) || games < 1 || games > 10000)
  throw Error("Choose 1–10000 games");
const pairs = {
  "--voidwalker": ["dimir_voidwalker.dck", "graveyard_return.dck"],
  "--graveyard-exile": ["dimir_graveyard_exile.dck", "graveyard_return.dck"],
  "--eldrazi-disruption": ["eldrazi_disruption.dck", "goblin_burn.dck"],
  "--bowmasters": ["dimir_bowmasters.dck", "blue_control.dck"],
  "--company": ["selesnya_company.dck", "goblin_burn.dck"],
  "--initiative": ["azorius_initiative.dck", "goblin_burn.dck"],
  "--meld": ["mono_black_meld.dck", "goblin_burn.dck"],
  "--hanweir": ["hanweir_aggro.dck", "goblin_burn.dck"],
  "--urza-meld": ["azorius_urza_meld.dck", "goblin_burn.dck"],
  "--urza-thopter": ["urza_thopter.dck", "goblin_burn.dck"],
  "--titania-meld": ["mono_green_titania.dck", "goblin_burn.dck"],
  "--mutate": ["simic_mutate.dck", "goblin_burn.dck"],
  "--karn-tron": ["karn_tron.dck", "goblin_burn.dck"],
  "--modular": ["white_modular.dck", "goblin_burn.dck"],
  "--gustcloak": ["white_gustcloak.dck", "goblin_burn.dck"],
  "--harbinger": ["golgari_harbinger.dck", "goblin_burn.dck"],
  "--creature-tutors": ["green_creature_tutors.dck", "goblin_burn.dck"],
  "--spell-lands": ["gruul_spell_lands.dck", "goblin_burn.dck"],
  "--pathways": ["simic_pathways.dck", "goblin_burn.dck"],
  "--elementals": ["izzet_elementals.dck", "goblin_burn.dck"],
  "--needle": ["azorius_needle.dck", "goblin_bombardment.dck"],
  "--spark-double": ["bant_spark_double.dck", "goblin_burn.dck"],
  "--ratadrabik": ["esper_ratadrabik.dck", "goblin_burn.dck"],
  "--power-up": ["boros_power_up.dck", "goblin_burn.dck"],
  "--dimir-excruciator": ["dimir_excruciator.dck", "goblin_burn.dck"],
  "--prepared": ["simic_prepared.dck", "goblin_burn.dck"],
  "--bant-enchantments": ["bant_enchantments.dck", "goblin_burn.dck"],
  "--kaldra": ["kaldra_equipment.dck", "goblin_burn.dck"],
  "--random-discard": ["coffers_discard.dck", "goblin_burn.dck"],
  "--howlsquad": ["howlsquad_goblins.dck", "goblin_burn.dck"],
  "--dimir-charms": ["dimir_charms.dck", "goblin_burn.dck"],
  "--dimir-evidence": ["dimir_evidence.dck", "goblin_burn.dck"],
  "--omens": ["jeskai_omens.dck", "goblin_burn.dck"],
  "--led-dredge": ["led_dredge.dck", "goblin_burn.dck"],
  "--dominaria": ["azorius_planeswalkers.dck", "gruul_planeswalkers.dck"],
  "--karn": ["karn_artifacts.dck", "academy.dck"],
  "--chaos": ["rakdos_chaos.dck", "goblin_burn.dck"],
  "--goyfs": ["golgari_goyfs.dck", "graveyard_return.dck"],
  "--prowess": ["red_prowess.dck", "goblin_burn.dck"],
  "--atog": ["dimir_psychatog.dck", "goblin_burn.dck"],
  "--persist": ["golgari_persist.dck", "goblin_burn.dck"],
  "--donate": ["mono_blue_donate.dck", "goblin_burn.dck"],
  "--counterburn": ["izzet_counterburn.dck", "goblin_burn.dck"],
  "--delver": ["izzet_delver.dck", "goblin_burn.dck"],
  "--madness-tutors": ["sultai_madness.dck", "goblin_burn.dck"],
  "--channel-ramp": ["gruul_channel.dck", "goblin_burn.dck"],
  "--stickers": ["boros_stickers.dck", "goblin_burn.dck"],
  "--ambassador": ["simic_stickers.dck", "boros_stickers.dck"],
  "--name-stickers": ["boros_name_stickers.dck", "goblin_burn.dck"],
  "--rooms": ["azorius_rooms.dck", "goblin_burn.dck"],
  "--ball-lightning": ["ball_lightning_burn.dck", "izzet_counterburn.dck"],
  "--tide": ["high_tide.dck", "graveyard_return.dck"],
  "--academy": ["academy.dck", "graveyard_return.dck"],
  "--ballista": ["bant_ballista.dck", "graveyard_return.dck"],
  "--blink": ["jeskai_blink.dck", "graveyard_return.dck"],
  "--evasion": ["dimir_evasion.dck", "graveyard_return.dck"],
  "--salvagers": ["auriok_salvagers.dck", "graveyard_return.dck"],
  "--dreams": ["underworld_dreams.dck", "graveyard_return.dck"],
  "--affinity": ["blue_affinity.dck", "fable_goblins.dck"],
  "--shapeshifters": ["temur_shapeshifters.dck", "fable_goblins.dck"],
  "--fable": ["fable_goblins.dck", "jace_control.dck"],
  "--jace": ["jace_control.dck", "goblin_burn.dck"],
  "--daretti": ["daretti_artifacts.dck", "graveyard_return.dck"],
  "--activations": ["selesnya_counters.dck", "black_assassins.dck"],
  "--control": ["jeskai_control.dck", "graveyard_return.dck"],
  "--deathrite": ["golgari_deathrite.dck", "graveyard_return.dck"],
  "--white-walkers": ["white_planeswalkers.dck", "graveyard_return.dck"],
  "--walkers": ["gruul_planeswalkers.dck", "graveyard_return.dck"],
  "--dash": ["red_dash.dck", "graveyard_return.dck"],
  "--artillerist": ["izzet_artillerist.dck", "graveyard_return.dck"],
  "--riot": ["gruul_riot.dck", "graveyard_return.dck"],
  "--flanking": ["flanking_exalted.dck", "graveyard_return.dck"],
  "--redirection": ["boros_redirection.dck", "graveyard_return.dck"],
  "--kalitas": ["orzhov_kalitas.dck", "graveyard_return.dck"],
  "--lifelink": ["boros_lifelink.dck", "graveyard_return.dck"],
  "--manifest": ["selesnya_manifest.dck", "graveyard_return.dck"],
  "--saprolings": ["simic_saprolings.dck", "graveyard_return.dck"],
  "--wight": ["wight_depths.dck", "graveyard_return.dck"],
  "--canopy": ["canopy_reclamation.dck", "graveyard_return.dck"],
  "--foretold": ["grixis_foretold.dck", "graveyard_return.dck"],
  "--graveyard-spells": ["grixis_graveyard_spells.dck", "mossdog_dredge.dck"],
  "--law": ["azorius_rule_of_law.dck", "blue_selection.dck"],
  "--yuriko": ["yuriko.dck", "isamaru.dck"],
  "--najeela": ["najeela_warriors.dck", "yuriko.dck"],
  "--commander": ["isamaru.dck", "yargle.dck"],
  "--convoke": ["convoke.dck", "treasure.dck"],
  "--dredge": ["mossdog_dredge.dck", "graveyard_return.dck"],
  "--spy": ["landless_spy.dck", "graveyard_return.dck"],
  "--pacts": ["gruul_pacts.dck", "graveyard_return.dck"],
  "--selection": ["blue_selection.dck", "graveyard_return.dck"],
  "--living-end": ["living_end.dck", "graveyard_return.dck"],
  "--burn": ["goblin_burn.dck", "graveyard_return.dck"],
  "--burn-control": ["goblin_burn.dck", "blue_control.dck"],
  "--storm": ["tutor_storm.dck", "graveyard_return.dck"],
  "--depths": ["golgari_depths.dck", "graveyard_return.dck"],
  "--vehicles": ["orzhov_vehicles.dck", "blue_selection.dck"],
  "--vial": ["simic_vial.dck", "graveyard_return.dck"],
  "--stiflenought": ["azorius_stiflenought.dck", "graveyard_return.dck"],
  "--diamond": ["diamond_dredge.dck", "graveyard_return.dck"],
  "--counters": ["counter_growth.dck", "graveyard_return.dck"],
  "--altar": ["altar.dck", "treasure.dck"],
};
const selected = Object.keys(pairs).filter((flag) => process.argv.slice(3).includes(flag));
if (selected.length > 1) throw Error("Choose one deck pair");
const commander = ["--commander", "--yuriko", "--najeela"].includes(selected[0]);
const javaMonteCarlo = process.argv.includes("--java-mc") ? "on" : "off";
if (commander && javaMonteCarlo === "on")
  throw Error("--java-mc selects the two-player Forge sim policy");
const names = pairs[selected[0]] ?? ["meadow.dck", "woodland.dck"];
const nativeOnly = process.argv.slice(3).includes("--native-only");
const javaOnly = process.argv.includes("--java-only");
if (javaOnly && nativeOnly) throw Error("Choose one benchmark runtime");
if (!javaOnly) execFileSync("cargo", ["build", "--locked", "--release"], { cwd: root });
const policies = [["heuristic attacks", []], ["rollout attacks", ["--search-attacks"]]];
if (process.argv.includes("--spells")) policies.push(["rollout spells", ["--search-spells"]]);
for (const [policy, flags] of javaOnly ? [] : policies) {
  const samples = [];
  let result;
  for (let i = 0; i < 9; i++) {
    const start = process.hrtime.bigint();
    const out = execFileSync(
      join(root, "target/release/forge-native"),
      [
        ...names.map((name) => join(lists, name)),
        String(games),
        "42",
        ...flags,
      ],
      { encoding: "utf8" },
    ).trim();
    samples.push(Number(process.hrtime.bigint() - start) / 1e6);
    if (result && result !== out)
      throw Error("Native batch diverged on replay");
    result = out;
  }
  console.log(result, policy, "native median ms", samples.sort((a, b) => a - b)[4]);
}
if (nativeOnly) process.exit(0);
if (commander) {
  const { runForge } = await import("./reference/forge-runner.mjs");
  const decks = names.map((name) => {
    let section, commander;
    const library = {};
    const lines = readFileSync(join(lists, name), "utf8").split(/\r?\n/);
    for (const raw of lines) {
      const line = raw.trim();
      if (line.startsWith("[")) {
        section = line.toLowerCase();
        continue;
      }
      if (!line || !["[main]", "[commander]"].includes(section)) continue;
      const entry = /^(\d+) (.+)$/.exec(line);
      if (!entry) throw Error("Invalid deck entry in " + name);
      const [, quantity, card] = entry;
      if (section === "[main]") {
        library[card] = (library[card] ?? 0) + Number(quantity);
      } else {
        if (Number(quantity) !== 1 || commander)
          throw Error("Expected one commander in " + name);
        commander = card;
      }
    }
    const size = Object.values(library).reduce((sum, count) => sum + count, 0);
    if (!commander || size !== 99) throw Error("Invalid fixture " + name);
    return { commander, library };
  });
  const result = { wins: [0, 0], draws: 0, turns: 0, games: 0 };
  const start = performance.now();
  await runForge(
    { decks, games, seed: 42 },
    0,
    (record) => {
      if (record.status === "win") result.wins[record.winner]++;
      else if (record.status === "draw") result.draws++;
      else throw Error("Java game " + record.index + " ended with " + record.status);
      result.turns += record.turns;
      result.games++;
    },
    new AbortController().signal,
  );
  if (result.games !== games) throw Error("Incomplete Java Commander batch");
  console.log("Java Commander", result, "wall ms", performance.now() - start);
  process.exit(0);
}
const heapMb = Number(process.env.FORGE_BENCH_HEAP_MB ?? 1500);
const timeoutMs = Number(process.env.FORGE_BENCH_TIMEOUT_MS ?? 0);
if (!Number.isSafeInteger(heapMb) || heapMb <= 0 || !Number.isSafeInteger(timeoutMs) || timeoutMs < 0)
  throw Error("Expected a positive Java heap size in MB and a nonnegative timeout in ms");
const profile = mkdtempSync(join(tmpdir(), "forge-native-duel-"));
try {
  const start = process.hrtime.bigint();
  const run = spawnSync(
    "java",
    [
      "-Duser.home=" + profile,
      "-Djava.awt.headless=true",
      `-Xmx${heapMb}m`,
      "-XX:ActiveProcessorCount=2",
      "-jar",
      "forge-gui-desktop-2.0.16-jar-with-dependencies.jar",
      "sim",
      "-D",
      lists,
      "-d",
      ...names,
      "-n",
      String(games),
      "-s",
      "42",
      "-mc",
      javaMonteCarlo,
      "-q",
    ],
    {
      cwd: forge,
      env: {
        ...process.env,
        XDG_CONFIG_HOME: join(profile, "config"),
        XDG_CACHE_HOME: join(profile, "cache"),
      },
      encoding: "utf8",
      maxBuffer: 32 * 1024 * 1024,
      timeout: timeoutMs,
    },
  );
  const log = run.stdout ?? "";
  const results = [...log.matchAll(/^Game Result: Game (\d+) ended in .*$/gm)];
  const diagnostic = (run.stderr ?? "").match(/(?:java\.lang\.)?[\w.]*(?:Error|Exception):[^\r\n]+/)?.[0]
    ?? log.match(/Exception in thread[^\r\n]+/)?.[0];
  const slow = [...log.matchAll(/Stopping slow match as draw/g)].length;
  if (run.error || run.status !== 0 || diagnostic || slow || results.length !== games ||
      results.some((m, i) => Number(m[1]) !== i + 1)) {
    const reason = run.error?.code ?? diagnostic ?? (run.signal || `exit ${run.status}`);
    throw Error(`Forge benchmark incomplete. Recorded ${results.length}/${games} game results, ${slow} slow-match stops, ${heapMb} MB heap (${reason}).`);
  }
  const wins = [0, 0];
  let draws = 0;
  for (const [line] of results) {
    if (line.includes("ended in a Draw!")) {
      draws++;
      continue;
    }
    const winner = / ms\. Ai\(([12])\)-.+ has won!$/.exec(line);
    if (!winner) throw Error("Unrecognized Forge result: " + line);
    wins[Number(winner[1]) - 1]++;
  }
  console.log("Forge games", results.length, "Monte Carlo", javaMonteCarlo, "wins", wins, "draws", draws,
    "wall ms", Number(process.hrtime.bigint() - start) / 1e6);

} finally {
  rmSync(profile, { recursive: true, force: true });
}
