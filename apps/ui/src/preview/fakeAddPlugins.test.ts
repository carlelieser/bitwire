// The preview engine's plugin answers for the add dialog: which running
// plugin's resolver takes a link, the steps its rules plan, and the values
// a `job.add` may send, checked as the client's model of the engine checks
// them and no other way.

import { describe, expect, it } from "vitest";

import { EngineError } from "../engine/errors";
import type { JobAddParams } from "../engine/rpc.gen";
import { probePluginFields } from "../plugins/addFields";
import { checkPluginValues, planRows, probePlugins } from "./fakeAddPlugins";
import { pluginViews } from "./pluginList";
import { BROKEN, GITHUB, HOSTILE, MEDIA, NTFY } from "./pluginDocs";

const RELEASE = "https://github.com/bitwire/bitwire/releases/download/v2.3.0/bitwire.dmg";
const UPDATED = "https://github.com/bitwire/bitwire/releases/download/v2.3.0/release-updated.dmg";
const PLAIN = "https://files.example/plain.zip";
const ANSWERS = `plugin:${GITHUB}/releases`;
const VERIFY = `plugin:${GITHUB}/verify-assets`;
const SUMMARY = `plugin:${NTFY}/summary`;

function refusal(params: unknown): unknown {
  try {
    checkPluginValues(params as JobAddParams, "q-default");
    return undefined;
  } catch (error) {
    return error instanceof EngineError ? ((error.data as { path?: string }).path ?? "refused, with no path") : error;
  }
}

describe("the preview engine's probe", () => {
  it("names a release page's resolver alone, and nothing for another link", () => {
    expect(probePlugins(RELEASE)).toEqual({ plugin: { id: GITHUB, extension: "releases" } });
    expect(probePlugins(PLAIN)).toEqual({});
  });

  it("names only plugins the engine runs, one of which the list read before still shows off", () => {
    const named = ["mediainfo", "refused-panel", "hostile", "/releases/"].map((word) => probePluginFields(probePlugins(`https://example.com${word}x.bin`)).plugin?.id);
    expect(named).toEqual([MEDIA, BROKEN, HOSTILE, GITHUB]);
    expect(pluginViews().find((view) => view.id === MEDIA)?.status).toBe("disabled");
  });
});

describe("the preview engine's rules", () => {
  it("plan a release's signature check, but not in Documents, and ntfy's summary for its batch", () => {
    expect(planRows({ inputs: [{ input: RELEASE }, { input: RELEASE, category: "documents" }, { input: PLAIN }] }).rows).toEqual([
      { steps: [{ pluginId: GITHUB, extension: "verify-assets", scope: "job" }, { pluginId: NTFY, extension: "summary", scope: "batch" }] },
      { steps: [{ pluginId: NTFY, extension: "summary", scope: "batch" }] },
      { steps: [] },
    ]);
  });
});

describe("the preview engine's check of an add", () => {
  it("takes the values its plugins describe, a batch step's in the call", () => {
    const params = { inputs: [{ input: RELEASE, answers: { [ANSWERS]: { platform: "linux" } }, stepOptions: { [VERIFY]: { requireSignature: true } } }, PLAIN], options: { stepOptions: { [SUMMARY]: { title: "Done" } } } };
    expect(refusal(params)).toBeUndefined();
  });

  it("checks the call's own step options first, refusing a job step's there", () => {
    const params = { inputs: [{ input: PLAIN, answers: { [ANSWERS]: { platform: "macos" } } }], options: { stepOptions: { [VERIFY]: { requireSignature: true } } } };
    expect(refusal(params)).toBe(`options.stepOptions["${VERIFY}"]`);
  });

  it("refuses a value the updated plugin no longer offers, at its path", () => {
    expect(refusal({ inputs: [PLAIN, { input: UPDATED, answers: { [ANSWERS]: { platform: "linux" } } }] })).toBe(`inputs[1].answers["${ANSWERS}"]["platform"]`);
  });

  it("refuses answers for a resolver that isn't the link's, and a batch step's values on an entry", () => {
    expect(refusal({ inputs: [{ input: PLAIN, answers: { [ANSWERS]: { platform: "macos" } } }] })).toBe(`inputs[0].answers["${ANSWERS}"]`);
    expect(refusal({ inputs: [{ input: RELEASE, stepOptions: { [SUMMARY]: { title: "A" } } }] })).toBe(`inputs[0].stepOptions["${SUMMARY}"]`);
  });

  it("is no stricter than the engine: entries of one call may send a job step's values that differ", () => {
    const entry = (level: boolean) => ({ input: RELEASE, stepOptions: { [VERIFY]: { requireSignature: level } } });
    expect(refusal({ inputs: [entry(true), entry(false)] })).toBeUndefined();
  });
});
