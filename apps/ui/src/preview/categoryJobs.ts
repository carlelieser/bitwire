// The downloads of the categories scenario: every built-in category has some,
// and so have two of the person's (Fonts, and Audio, which takes the name the
// built-in Audio category had before it was renamed Sounds), each in a state of
// its own.

import type { CategorySetting, SettingsView } from "../engine/rpc.gen";
import { build, type SampleJobs, type Seed } from "./jobs";
import { QUEUE_WORK } from "./queues";
import { sampleSettings } from "./settings";

const MB = 1_000_000;
const GB = 1_000 * MB;

/** The person's own category the scenario holds, matched before the built-in ones. */
export const FONTS: CategorySetting = { id: "fonts", name: "Fonts", extensions: ["ttf", "otf", "woff2"] };

/** The person's category that takes the name the built-in Audio category had. */
export const AUDIOBOOKS: CategorySetting = { id: "audiobooks", name: "Audio", extensions: ["m4b"] };

const running = { totalBytes: GB, completedBytes: 300 * MB, startedAt: 1 };

function seeds(): Seed[] {
  return [
    { name: "report-q3.pdf", state: "complete", totalBytes: 4 * MB, completedBytes: 4 * MB },
    { name: "thesis-draft.docx", state: "active", ...running },
    { name: "backup-2026.tar.gz", state: "active", ...running },
    { name: "photos.zip", state: "queued", queue: QUEUE_WORK, totalBytes: 300 * MB },
    { name: "podcast-episode-12.mp3", state: "paused", pausedReason: "user", totalBytes: 60 * MB, completedBytes: 10 * MB },
    { name: "album.flac", state: "failed", error: { kind: "network", message: "Connection reset by peer" }, totalBytes: 300 * MB },
    { name: "film.mkv", state: "active", ...running },
    { name: "clip.mp4", state: "queued", totalBytes: 40 * MB },
    { name: "wallpaper.png", state: "complete", totalBytes: 8 * MB, completedBytes: 8 * MB },
    { name: "icon-pack.svg", state: "queued", totalBytes: MB },
    { name: "setup.exe", state: "active", ...running },
    { name: "tool.apk", state: "failed", error: { kind: "http_status", message: "HTTP 503 Service Unavailable" }, totalBytes: 30 * MB },
    { name: "ubuntu-26.04.iso", state: "active", ...running },
    { name: "README", state: "queued" },
    { name: "Inter.ttf", category: FONTS.id, state: "complete", totalBytes: 2 * MB, completedBytes: 2 * MB },
    { name: "novel.m4b", category: AUDIOBOOKS.id, state: "queued", totalBytes: 200 * MB },
    { name: "Mono.otf", category: FONTS.id, state: "paused", pausedReason: "user", totalBytes: 2 * MB, completedBytes: MB },
  ];
}

export function categoryJobs(now: number): SampleJobs {
  return { jobs: build(seeds(), now), retrying: [], held: [] };
}

/** The built-in Audio category, renamed. */
export const SOUNDS = "Sounds";

/** The sample settings with the built-in Audio category renamed, and the person's Fonts and Audio categories. */
export function withFonts(): SettingsView {
  const settings = sampleSettings();
  const builtin = settings["categories.builtin"].map((category) => (category.id === "audio" ? { ...category, name: SOUNDS } : category));
  const sources = { ...settings.sources, "categories.builtin": { layer: "stored" as const }, "categories.user": { layer: "stored" as const } };
  return { ...settings, "categories.builtin": builtin, "categories.user": [FONTS, AUDIOBOOKS], sources };
}
