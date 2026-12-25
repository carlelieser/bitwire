// The scenarios of a manual proxy with no host or port (P-130): a download
// that failed on it, and one still retrying.

import type { JobErrorView, SettingSource, SettingsView } from "../engine/rpc.gen";
import { build, type SampleJobs, type Seed } from "./jobs";
import type { Scenario } from "./scenario";
import { sampleSettings } from "./settings";

const GB = 1_000_000_000;
const MB = 1_000_000;

export const PROXY_NOT_SET_NAMES = { failed: "proxy-not-set.iso", waiting: "proxy-not-set-retrying.iso" } as const;

const NOT_SET: JobErrorView = { kind: "network", message: "request to downloads.example.com failed: the manual proxy has no host or port", detail: "proxy_not_set" };

function seeds(now: number): Seed[] {
  const source = (name: string) => `https://downloads.example.com/${name}`;
  return [
    { name: PROXY_NOT_SET_NAMES.failed, input: source(PROXY_NOT_SET_NAMES.failed), state: "failed", totalBytes: GB, completedBytes: 0, error: NOT_SET },
    { name: PROXY_NOT_SET_NAMES.waiting, input: source(PROXY_NOT_SET_NAMES.waiting), state: "waiting", totalBytes: GB, completedBytes: 300 * MB, retryAt: now + 95, lastError: NOT_SET },
  ];
}

function proxyNotSetJobs(now: number): SampleJobs {
  return { jobs: build(seeds(now), now), retrying: [], held: [] };
}

/** The sample settings in manual mode with no host or port, the mode set by `source`. */
function manualWithoutHost(source: SettingSource): () => SettingsView {
  return () => {
    const settings = sampleSettings();
    return { ...settings, "proxy.mode": "manual", sources: { ...settings.sources, "proxy.mode": source } };
  };
}

/** The scenarios built on `base`, a scenario with everything in it. */
export function proxyNotSetScenarios(base: Scenario) {
  return {
    "proxy-not-set": {
      ...base,
      description: "Manual proxy mode is on with no host or port, set in the window: `proxy-not-set.iso` failed on it, and `proxy-not-set-retrying.iso` waits to retry.",
      jobs: proxyNotSetJobs,
      settings: manualWithoutHost({ layer: "stored" }),
    },
    "proxy-not-set-policy": {
      ...base,
      description: "The managed policy turns on manual proxy mode with no host or port: `proxy-not-set.iso` failed on it, and its alert says the organization's settings turned it on.",
      jobs: proxyNotSetJobs,
      settings: manualWithoutHost({ layer: "policy", origin: "/etc/bitwire/policy.toml" }),
    },
  };
}
