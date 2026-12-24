import { execFileSync } from "node:child_process";
import { mkdir, readFile, writeFile } from "node:fs/promises";
import { join } from "node:path";
import { parseArgs } from "node:util";
import { loadConfig } from "./config.ts";
import { FIXTURES } from "./fixtures/catalog.ts";
import { fixtureDigest } from "./fixtures/content.ts";
import { FixtureServer } from "./fixtures/server.ts";
import { QemuHypervisor } from "./hypervisor/qemu.ts";
import { renderReport, type RunIdentity } from "./run/report.ts";
import type { ScenarioResult } from "./run/result.ts";
import { runScenario } from "./run/runner.ts";
import { SCENARIOS } from "./scenarios/index.ts";

const { values } = parseArgs({
  options: {
    config: { type: "string" },
    build: { type: "string" },
    os: { type: "string", default: "unknown" },
    only: { type: "string", multiple: true },
  },
});

if (!values.config || !values.build) throw new Error("usage: qa --config <file> --build <dir> [--os <version>] [--only <id>]…");
const config = await loadConfig(values.config);
const startedAt = new Date().toISOString().slice(0, 16).replace(":", "");
const runDir = join(config.runsDir, `${startedAt}-${config.vm.platform}-${config.mainCommit}`);
await mkdir(runDir, { recursive: true });
const digests = FIXTURES.filter((fixture) => fixture.size > 0).map(
  (fixture) => `${fixtureDigest(fixture.seed, fixture.size)}  ${fixture.id} ${fixture.path}`,
);
const table = `${digests.join("\n")}\n`;
await writeFile(join(runDir, "fixtures.sha256"), table);
const committed = await readFile(new URL("../../fixtures/fixtures.sha256", import.meta.url), "utf8");
if (committed !== table) throw new Error("preflight: generated fixtures differ from qa/fixtures/fixtures.sha256");

const fixtures = new FixtureServer(join(runDir, "fixture-requests.jsonl"));
await fixtures.listen(config.fixturePort);
const hypervisor = new QemuHypervisor(config.vm, config.fixturePort);
const chosen = SCENARIOS.filter((scenario) => !values.only || values.only.includes(scenario.id));
const results: ScenarioResult[] = [];
for (const scenario of chosen) {
  console.log(`running ${scenario.id}`);
  results.push(await runScenario({ config, hypervisor, fixtures, runDir, buildDir: values.build }, scenario));
  await writeFile(join(runDir, "results.json"), JSON.stringify(results, null, 2));
}
await fixtures.close();

const identity: RunIdentity = {
  mainCommit: config.mainCommit,
  platform: `${config.vm.platform} arm64`,
  osVersion: values.os,
  snapshot: config.vm.snapshot,
  harnessCommit: execFileSync("git", ["rev-parse", "--short=8", "HEAD"]).toString().trim(),
  build: values.build,
  startedAt,
};
await writeFile(join(runDir, "report.md"), renderReport(identity, results));
console.log(`report: ${join(runDir, "report.md")}`);
