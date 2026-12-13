// Run the named Rust ports and reconcile actual passing tests with upstream declarations.
import { readFileSync } from "node:fs";
import { spawnSync } from "node:child_process";
const root = new URL("../", import.meta.url);
const cases = readFileSync(new URL("upstream-tests.tsv", root), "utf8")
  .trim()
  .split(/\r?\n/)
  .map((line) => {
    const [id, status, path] = line.split("\t");
    return { id, status, path, rust: id.split(".").slice(-2).join("::") };
  });
const byName = Map.groupBy(cases, (c) => c.rust);
const registered = readFileSync(new URL("registered-ports.txt", root), "utf8")
  .trim()
  .split(/\r?\n/);
const run = spawnSync(
  "cargo",
  [
    "test",
    "--locked",
    "--release",
    "--test",
    "upstream",
    "--",
    "--include-ignored",
    "--format",
    "pretty",
    "--color",
    "never",
  ],
  { cwd: root, encoding: "utf8", maxBuffer: 8 * 1024 * 1024 },
);
if (run.error) throw run.error;
if (run.status !== 0) throw new Error(run.stderr + run.stdout);
const passed = new Set();
for (const match of run.stdout.matchAll(/^test (\S+) \.\.\. ok$/gm)) {
  const entries = byName.get(match[1]);
  if (entries?.length !== 1)
    throw new Error("Unmapped or ambiguous test: " + match[1]);
  if (passed.has(entries[0].id)) throw new Error("Repeated pass: " + match[1]);
  passed.add(entries[0].id);
}
const missing = registered.filter((id) => !passed.has(id));
if (missing.length) {
  throw new Error("Previously registered ports stopped passing:\n" + missing.join("\n"));
}
if (passed.size === 0) throw new Error("No Rust ports ran");
const pending = cases.filter((c) => !passed.has(c.id));
if (process.argv.includes("--list"))
  for (const c of pending) console.log(c.status, c.id);
console.log(
  `${passed.size} of ${cases.length} upstream declarations passed in Rust. ${pending.length} outstanding (${pending.filter((c) => c.status === "disabled").length} disabled upstream).`,
);
if (pending.length && process.argv.includes("--require-complete"))
  process.exitCode = 1;
if (process.argv.includes("--reference-list")) {
  for (const c of cases.filter((c) => passed.has(c.id)))
    console.log([c.id, c.path, c.status].join("\t"));
}
