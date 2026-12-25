// The scenario of a failure by HTTP status through a manual proxy (P-107):
// the alert of a 403 on an `http` link adds the proxy's sentence.

import type { JobErrorView, SettingsView } from "../engine/rpc.gen";
import { build, type SampleJobs, type Seed } from "./jobs";
import type { Scenario } from "./scenario";
import { sampleSettings } from "./settings";

const GB = 1_000_000_000;

export const PROXY_REFUSAL_NAMES = { http403: "refused-403-http.iso", https403: "refused-403-https.iso", http410: "gone-410-http.iso" } as const;

const answered = (status: string): JobErrorView => ({ kind: "link_expired", message: `downloads.example.com answered ${status}` });

function seeds(): Seed[] {
  const failed = (name: string, scheme: string, error: JobErrorView): Seed => ({ name, input: `${scheme}://downloads.example.com/${name}`, state: "failed", totalBytes: GB, completedBytes: 0, error });
  return [
    failed(PROXY_REFUSAL_NAMES.http403, "http", answered("403 Forbidden")),
    failed(PROXY_REFUSAL_NAMES.https403, "https", answered("403 Forbidden")),
    failed(PROXY_REFUSAL_NAMES.http410, "http", answered("410 Gone")),
  ];
}

function proxyRefusalJobs(now: number): SampleJobs {
  return { jobs: build(seeds(), now), retrying: [], held: [] };
}

/** The sample settings with a manual HTTP proxy set in the window. */
function manualProxy(): SettingsView {
  const settings = sampleSettings();
  return { ...settings, "proxy.mode": "manual", "proxy.manual.type": "http", "proxy.manual.host": "proxy.example.com", "proxy.manual.port": 8080 };
}

/** The scenarios built on `base`, a scenario with everything in it. */
export function proxyRefusalScenarios(base: Scenario) {
  return {
    "proxy-refusal": {
      ...base,
      description: `A manual HTTP proxy is set in the window: \`${PROXY_REFUSAL_NAMES.http403}\` failed with a 403 on an \`http\` link and its alert adds "Your proxy may be the one refusing."; \`${PROXY_REFUSAL_NAMES.https403}\` (an \`https\` link) and \`${PROXY_REFUSAL_NAMES.http410}\` (a 410) do not. Settings → Proxies sets the mode to System or None, and the sentence goes at once.`,
      jobs: proxyRefusalJobs,
      settings: manualProxy,
    },
  } satisfies Record<string, Scenario>;
}
