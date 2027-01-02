import { describe, expect, it } from "vitest";

import { addKey, emptyContent, isEmptyKnown, pasteHint } from "./empty";

const firstRun = { hasPaused: false, hasHadJobs: false, retention: undefined };
const cleared = { hasPaused: false, hasHadJobs: true, retention: undefined };

describe("emptyContent", () => {
  it("greets a first run with Add download and the paste hint", () => {
    expect(emptyContent({ kind: "all" }, firstRun)).toEqual({ message: "No downloads yet", actions: ["add"], hasPasteHint: true, retentionNote: undefined });
  });

  it("says only No downloads once the history was cleared", () => {
    expect(emptyContent({ kind: "all" }, cleared)).toEqual({ message: "No downloads", actions: ["add"], hasPasteHint: false, retentionNote: undefined });
  });

  it("offers to add into an empty queue", () => {
    expect(emptyContent({ kind: "queue", id: "q2" }, cleared)).toEqual({ message: "No downloads in this queue", actions: ["addToQueue"], hasPasteHint: false, retentionNote: undefined });
  });

  it("says an empty category has no downloads, with nothing to offer", () => {
    expect(emptyContent({ kind: "category", id: "audio" }, cleared)).toEqual({ message: "No downloads in this category", actions: [], hasPasteHint: false, retentionNote: undefined });
  });

  it("offers Resume all in Downloading only while paused jobs exist", () => {
    const downloading = { kind: "state", state: "downloading" } as const;

    expect(emptyContent(downloading, { hasPaused: true, hasHadJobs: true, retention: undefined }).actions).toEqual(["resumeAll"]);
    expect(emptyContent(downloading, cleared).actions).toEqual([]);
    expect(emptyContent({ kind: "state", state: "paused" }, { hasPaused: true, hasHadJobs: true, retention: undefined }).actions).toEqual([]);
  });

  it("shows a retention note on Completed only when a policy is set", () => {
    const completed = { kind: "state", state: "completed" } as const;
    expect(emptyContent(completed, { ...cleared, retention: "30d" }).retentionNote).toBe("Completed downloads are removed automatically after 30 days.");
    expect(emptyContent(completed, { ...cleared, retention: "1d" }).retentionNote).toBe("Completed downloads are removed automatically after 1 day.");
    expect(emptyContent(completed, { ...cleared, retention: "500 items" }).retentionNote).toBe("Completed downloads are removed automatically once the number of completed downloads kept exceeds 500.");
    expect(emptyContent(completed, { ...cleared, retention: "1 item" }).retentionNote).toBe("Completed downloads are removed automatically once the number of completed downloads kept exceeds 1.");
    expect(emptyContent(completed, { ...cleared, retention: "forever" }).retentionNote).toBeUndefined();
    expect(emptyContent(completed, cleared).retentionNote).toBeUndefined();
    expect(emptyContent({ kind: "state", state: "failed" }, { ...cleared, retention: "30d" }).retentionNote).toBeUndefined();
  });

  it("names each state view's emptiness", () => {
    expect(emptyContent({ kind: "state", state: "failed" }, cleared).message).toBe("No failed downloads");
    expect(emptyContent({ kind: "state", state: "queued" }, cleared).message).toBe("Queue is empty");
  });
});

describe("shortcut text", () => {
  it("follows the platform", () => {
    expect(pasteHint(true)).toBe("Or paste a URL anywhere with ⌘V.");
    expect(pasteHint(false)).toBe("Or paste a URL anywhere with Ctrl+V.");
    expect(addKey(true)).toBe("⌘N");
    expect(addKey(false)).toBe("Ctrl+N");
  });
});

describe("isEmptyKnown", () => {
  it("holds All back until the history is known, and no other view", () => {
    expect(isEmptyKnown({ kind: "all" }, undefined)).toBe(false);
    expect(isEmptyKnown({ kind: "all" }, false)).toBe(true);
    expect(isEmptyKnown({ kind: "queue", id: "q" }, undefined)).toBe(true);
  });
});
