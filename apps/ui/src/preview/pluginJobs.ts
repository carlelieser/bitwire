// The downloads of the `plugins` scenario: the sample downloads, with two
// release assets from GitHub that GitHub Releases added. Which plugin pauses
// and metadata each job carries is in `PLUGIN_JOB_FIELDS`.

import { build, type SampleJobs, sampleJobs } from "./jobs";

const MB = 1_000_000;
const RELEASE = "https://github.com/bitwire/bitwire/releases/download/v2.3.0";

export function pluginJobs(now: number): SampleJobs {
  const sample = sampleJobs(now);
  const releases = build(
    [
      { name: "bitwire-2.3.0-universal.dmg", state: "complete", input: `${RELEASE}/bitwire-2.3.0-universal.dmg`, totalBytes: 48 * MB, completedBytes: 48 * MB, directory: "/Users/preview/Downloads" },
      { name: "bitwire-2.3.0-x86_64.AppImage", state: "paused", pausedReason: "user", input: `${RELEASE}/bitwire-2.3.0-x86_64.AppImage`, totalBytes: 61 * MB, completedBytes: 20 * MB },
    ],
    now,
  ).map((entry, index) => ({ ...entry, id: `gh${index + 1}`, position: sample.jobs.length + index }));
  return { ...sample, jobs: [...sample.jobs, ...releases] };
}
