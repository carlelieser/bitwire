import { execFileSync } from "node:child_process";
import { mkdir, readFile, writeFile } from "node:fs/promises";
import { join } from "node:path";
import { parseArgs } from "node:util";
import { loadConfig } from "./config.ts";
import { FIXTURES } from "./fixtures/catalog.ts";
import { fixtureDigest } from "./fixtures/content.ts";
import { FixtureServer } from "./fixtures/server.ts";
import { LoadGate } from "./hypervisor/load.ts";
import type { Hypervisor } from "./hypervisor/hypervisor.ts";
import { QemuHypervisor } from "./hypervisor/qemu.ts";
import { TartHypervisor } from "./hypervisor/tart.ts";
import { SharedGuests } from "./run/guests.ts";
import { renderReport, type RunIdentity } from "./run/report.ts";
import type { ScenarioResult } from "./run/result.ts";
import { runScenario } from "./run/runner.ts";
import { SCENARIOS } from "./scenarios/index.ts";
import { runLongSoak } from "./soak/long.ts";
import { runShortSoak } from "./soak/run.ts";

const { values } = parseArgs({
  options: {
    config: { type: "string" },
    build: { type: "string" },
    os: { type: "string", default: "unknown" },
    only: { type: "string", multiple: true },
    soak: { type: "string" },
    sessions: { type: "string", default: "1000" },
    hours: { type: "string", default: "24" },
    tier: { type: "string", default: "v0.1" },
  },
});

if (!values.config || !values.build) throw new Error("usage: qa --config <file> --build <dir> [--os <version>] [--only <id>]… | --soak short|long [--sessions N] [--hours H] [--tier v0.1|v1.0]");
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

// A-107 suspends A-99's second guest: every run takes vm.lock and waits up to 2 h for any other guest to end.
const guests = SharedGuests.forVm(config.vm.dir);
const isAlone = true;
await (isAlone ? guests.enterAlone(runDir, 2 * 60 * 60_000) : guests.enter(runDir));
await guests.observe();
const fixtures = new FixtureServer(join(runDir, "fixture-requests.jsonl"));
await fixtures.listen(config.fixturePort);
const load = new LoadGate(join(runDir, "host-load.log"));
// macOS guests run under tart (A-134); Linux, and Windows when it has a guest, under QEMU.
const hypervisor: Hypervisor = config.vm.platform === "macos" ? new TartHypervisor(config.vm, load) : new QemuHypervisor(config.vm, config.fixturePort, load);
if (values.soak) {
  const setup = { config, hypervisor, fixtures, runDir, buildDir: values.build };
  const tier = values.tier === "v1.0" ? "v1.0" : "v0.1";
  const summary = values.soak === "long"
    ? await runLongSoak(setup, { hours: Number(values.hours), tier })
    : await runShortSoak(setup, { sessions: Number(values.sessions), tier });
  await fixtures.close();
  await guests.observe();
  await guests.leave(isAlone);
  console.log(`${summary}\nRan beside: ${guests.beside()}`);
  process.exit(0);
}
const chosen = SCENARIOS.filter((scenario) => !values.only || values.only.includes(scenario.id));
const results: ScenarioResult[] = [];
for (const scenario of chosen) {
  console.log(`running ${scenario.id}`);
  results.push(await runScenario({ config, hypervisor, fixtures, runDir, buildDir: values.build }, scenario));
  await writeFile(join(runDir, "results.json"), JSON.stringify(results, null, 2));
  await guests.observe();
}
await fixtures.close();
await guests.leave(isAlone);

const identity: RunIdentity = {
  mainCommit: config.mainCommit,
  platform: `${config.vm.platform} arm64`,
  osVersion: values.os,
  snapshot: config.vm.snapshot,
  harnessCommit: execFileSync("git", ["rev-parse", "--short=8", "HEAD"]).toString().trim(),
  build: values.build,
  ...(config.olderBuildDir ? { olderBuild: config.olderBuildDir } : {}),
  startedAt,
  beside: guests.beside(),
};
await writeFile(join(runDir, "report.md"), renderReport(identity, results));
console.log(`report: ${join(runDir, "report.md")}`);
