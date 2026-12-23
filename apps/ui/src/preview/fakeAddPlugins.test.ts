// The preview engine's plugin answers for the add dialog: which plugin takes
// a link, and the values a `job.add` entry may send it.

import { describe, expect, it } from "vitest";

import { EngineError } from "../engine/errors";
import type { JobAddParams } from "../engine/rpc.gen";
import { probePluginFields } from "../plugins/addFields";
import { checkPluginValues, probePlugins } from "./fakeAddPlugins";
import { GITHUB, HOSTILE, NTFY } from "./pluginDocs";

const RELEASE = "https://github.com/bitwire/bitwire/releases/download/v2.3.0/bitwire.dmg";
const UPDATED = "https://github.com/bitwire/bitwire/releases/download/v2.3.0/release-updated.dmg";
const STEP = `plugin:${GITHUB}/verify-assets`;
const SUMMARY = `plugin:${NTFY}/summary`;

function refusal(params: JobAddParams): unknown {
  try {
    checkPluginValues(params);
    return undefined;
  } catch (error) {
    return error instanceof EngineError ? { code: error.code, data: error.data } : error;
  }
}

const adding = (...inputs: unknown[]) => ({ inputs }) as unknown as JobAddParams;

describe("the preview engine's plugins in the add dialog", () => {
  it("names a release page's resolver and the steps its job runs, and nothing for another link", () => {
    expect(probePluginFields(probePlugins(RELEASE))).toEqual({
      plugin: { id: GITHUB, extension: "releases" },
      steps: [
        { pluginId: GITHUB, extension: "verify-assets", scope: "job" },
        { pluginId: NTFY, extension: "summary", scope: "batch" },
      ],
    });
    expect(probePlugins("https://files.example/plain.zip")).toEqual({});
  });

  it("answers a hostile plugin's steps with ones the client leaves out", () => {
    const steps = probePluginFields(probePlugins("https://example.com/hostile.bin")).steps ?? [];
    expect(steps.every((step) => step.pluginId !== HOSTILE)).toBe(true);
    expect(steps.length).toBeLessThanOrEqual(16);
  });

  it("takes values its plugins describe, for the plugins the link runs", () => {
    const entry = { input: RELEASE, answers: { [GITHUB]: { platform: "linux", prerelease: true } }, stepOptions: { [STEP]: { requireSignature: true }, [SUMMARY]: { title: "Done" } } };
    expect(refusal(adding(entry, { input: RELEASE, stepOptions: { [SUMMARY]: { title: "Done" } } }))).toBeUndefined();
  });

  it("refuses a value the plugin no longer offers at its path", () => {
    const entry = { input: UPDATED, answers: { [GITHUB]: { platform: "linux" } } };
    expect(refusal(adding("https://files.example/plain.zip", entry))).toEqual({ code: 1104, data: { kind: "invalid_input", field: "answers", path: `inputs[1].answers["${GITHUB}"]["platform"]` } });
  });

  it("refuses values for a plugin the link doesn't run, and batch values that differ", () => {
    expect(refusal(adding({ input: "https://files.example/plain.zip", answers: { [GITHUB]: { platform: "macos" } } }))).toEqual({ code: 1104, data: { kind: "invalid_input", field: "answers", path: `inputs[0].answers["${GITHUB}"]` } });
    expect(refusal(adding({ input: "https://example.com/refused-panel.bin", answers: { [HOSTILE]: { pick: "a" } } }))).toEqual({ code: 1104, data: { kind: "invalid_input", field: "answers", path: `inputs[0].answers["${HOSTILE}"]` } });
    const differing = adding({ input: RELEASE, stepOptions: { [SUMMARY]: { title: "A" } } }, { input: RELEASE, stepOptions: { [SUMMARY]: { title: "B" } } });
    expect(refusal(differing)).toEqual({ code: 1104, data: { kind: "invalid_input", field: "stepOptions", path: `inputs[1].stepOptions["${SUMMARY}"]` } });
  });
});
