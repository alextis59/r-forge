import { execFileSync } from "node:child_process";
import { homedir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
const cwd = fileURLToPath(new URL("..", import.meta.url));
const forge =
  process.env.FORGE_HOME ||
  join(
    process.env.XDG_CACHE_HOME || join(homedir(), ".cache"),
    "magic-world/forge-2.0.16",
  );
const jar = join(forge, "forge-gui-desktop-2.0.16-jar-with-dependencies.jar");
const n = 100000;
execFileSync(
  "cargo",
  ["build", "--locked", "--release", "--example", "convoke_bench"],
  { cwd },
);
function measure(bin, args) {
  const rows = execFileSync(bin, args, { cwd, encoding: "utf8" })
    .trim()
    .split("\n")
    .filter((line) => /^\d+ \d+$/.test(line))
    .map((line) => line.split(" ").map(Number));
  if (rows.length !== 7) throw Error("Missing measured rounds");
  return rows;
}
const java = measure("java", [
  "-Xms256m",
  "-Xmx256m",
  "-cp",
  jar,
  "tools/ConvokeBench.java",
  String(n),
]);
const rust = measure("./target/release/examples/convoke_bench", [String(n)]);
const sums = new Set([...java, ...rust].map((row) => row[1]));
if (sums.size !== 1) throw Error("Different remaining-mana checksums");
function median(rows) {
  return rows.map((r) => r[0]).sort((a, b) => a - b)[3] / 1e6;
}
console.log(
  JSON.stringify(
    {
      costs: n,
      payments_per_cost: 4,
      warmup: 4,
      rounds: 7,
      checksum: java[0][1],
      java_ms: median(java),
      rust_ms: median(rust),
      speedup: median(java) / median(rust),
    },
    null,
    2,
  ),
);
