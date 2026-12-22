import { describe, expect, it } from "vitest";

import { addKey, emptyContent, isEmptyKnown, pasteHint } from "./empty";

const firstRun = { hasPaused: false, hasHadJobs: false };
const cleared = { hasPaused: false, hasHadJobs: true };

describe("emptyContent", () => {
  it("greets a first run with Add download and the paste hint", () => {
    expect(emptyContent({ kind: "all" }, firstRun)).toEqual({ message: "No downloads yet", actions: ["add"], hasPasteHint: true });
  });

  it("says only No downloads once the history was cleared", () => {
    expect(emptyContent({ kind: "all" }, cleared)).toEqual({ message: "No downloads", actions: ["add"], hasPasteHint: false });
  });

  it("offers to add into an empty queue", () => {
    expect(emptyContent({ kind: "queue", id: "q2" }, cleared)).toEqual({ message: "No downloads in this queue", actions: ["addToQueue"], hasPasteHint: false });
  });

  it("says an empty category has no downloads, with nothing to offer", () => {
    expect(emptyContent({ kind: "category", id: "audio" }, cleared)).toEqual({ message: "No downloads in this category", actions: [], hasPasteHint: false });
  });

  it("offers Resume all in Downloading only while paused jobs exist", () => {
    const downloading = { kind: "state", state: "downloading" } as const;

    expect(emptyContent(downloading, { hasPaused: true, hasHadJobs: true }).actions).toEqual(["resumeAll"]);
    expect(emptyContent(downloading, cleared).actions).toEqual([]);
    expect(emptyContent({ kind: "state", state: "paused" }, { hasPaused: true, hasHadJobs: true }).actions).toEqual([]);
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
