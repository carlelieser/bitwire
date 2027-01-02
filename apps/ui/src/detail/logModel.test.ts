import { describe, expect, it } from "vitest";

import type { JobErrorKind, JobLogView, LogEntryView, LogLevel } from "../engine/rpc.gen";
import { announcement, dayHeader, EMPTY_LOG, filterLevels, LOG_LIMIT, logText, mergeLog } from "./logModel";

const WORDING = { sizeBase: 1000 as const, zone: "UTC", now: Date.UTC(2026, 11, 21, 12, 0, 0) / 1000 };
const DAY = 86_400;
const NOON = Date.UTC(2026, 11, 21, 12, 0, 0) / 1000;

function entry(seq: number, level: LogLevel = "info", at = NOON + seq): LogEntryView {
  return { seq, at, level, kind: "resumed" };
}

function reply(first: number, last: number, hasEarlier = false): JobLogView {
  return { hasEarlier, entries: Array.from({ length: last - first + 1 }, (_, index) => entry(first + index)) };
}

describe("mergeLog", () => {
  it("pages without a duplicate or a gap, even when a read repeats entries", () => {
    const first = mergeLog(EMPTY_LOG, reply(1, 3));
    const second = mergeLog(first, reply(2, 5));
    const third = mergeLog(second, reply(6, 6));

    expect(third.entries.map((each) => each.seq)).toEqual([1, 2, 3, 4, 5, 6]);
  });

  it("takes the engine's word on earlier entries", () => {
    expect(mergeLog(EMPTY_LOG, reply(301, 303, true)).hasEarlier).toBe(true);
    expect(mergeLog({ entries: [entry(1)], hasEarlier: false, gaps: [] }, reply(2, 2, false)).hasEarlier).toBe(false);
  });

  it("keeps an empty log's word that earlier entries were removed", () => {
    expect(mergeLog(EMPTY_LOG, { entries: [], hasEarlier: true })).toEqual({ entries: [], hasEarlier: true, gaps: [] });
  });

  it("records a gap when a read reports dropped entries, and keeps it across later reads", () => {
    const held = mergeLog(EMPTY_LOG, reply(1, 3));
    const gapped = mergeLog(held, { hasEarlier: false, skippedCount: 2, entries: [entry(6)] });
    expect(gapped.gaps).toEqual([{ seq: 6, count: 2 }]);
    expect(mergeLog(gapped, reply(7, 7)).gaps).toEqual([{ seq: 6, count: 2 }]);
  });

  it("does not record a gap for a read with no dropped entries", () => {
    const held = mergeLog(EMPTY_LOG, reply(1, 3));
    expect(mergeLog(held, reply(4, 4)).gaps).toEqual([]);
    expect(mergeLog(held, { hasEarlier: false, skippedCount: 0, entries: [entry(4)] }).gaps).toEqual([]);
  });

  it("keeps the newest entries within the limit and says earlier ones went", () => {
    const merged = mergeLog(mergeLog(EMPTY_LOG, reply(1, LOG_LIMIT)), reply(LOG_LIMIT + 1, LOG_LIMIT + 2));

    expect(merged.entries).toHaveLength(LOG_LIMIT);
    expect(merged.entries[0]?.seq).toBe(3);
    expect(merged.entries.at(-1)?.seq).toBe(LOG_LIMIT + 2);
    expect(merged.hasEarlier).toBe(true);
  });
});

function failure(seq: number, count: number, error: JobErrorKind = "network"): LogEntryView {
  return { seq, at: NOON + seq, level: "warning", kind: "connection_failed", error, message: `failure ${seq}`, count, firstAt: NOON };
}

function replyOf(...entries: LogEntryView[]): JobLogView {
  return { hasEarlier: false, entries };
}

describe("mergeLog, merged connection failures", () => {
  it("replaces the newest entry with the merged one, which has a new seq", () => {
    const held = mergeLog(EMPTY_LOG, replyOf(entry(1), failure(2, 1)));
    const merged = mergeLog(held, replyOf(failure(5, 3)));

    expect(merged.entries.map((each) => each.seq)).toEqual([1, 5]);
    expect(merged.entries.at(-1)).toMatchObject({ count: 3, message: "failure 5" });
  });

  it("applies a reply's entries in seq order, whatever order they come in", () => {
    const merged = mergeLog(EMPTY_LOG, replyOf(failure(4, 2), entry(1), failure(2, 1)));

    expect(merged.entries.map((each) => each.seq)).toEqual([1, 4]);
  });

  it("pages on from the merged entry's seq without a duplicate or a stale row", () => {
    const held = mergeLog(EMPTY_LOG, replyOf(failure(2, 1)));
    const merged = mergeLog(held, replyOf(failure(5, 2)));
    const next = mergeLog(merged, replyOf(failure(5, 2), entry(6)));

    expect(next.entries.map((each) => each.seq)).toEqual([5, 6]);
  });

  it("replaces within one reply that carries a merged entry after the one it replaces", () => {
    const merged = mergeLog(EMPTY_LOG, replyOf(entry(1), failure(2, 1), failure(4, 2)));

    expect(merged.entries.map((each) => each.seq)).toEqual([1, 4]);
  });

  it("appends a merged entry when the newest held entry is another kind", () => {
    const held = mergeLog(EMPTY_LOG, replyOf(failure(2, 1), entry(3)));
    const merged = mergeLog(held, replyOf(failure(6, 2)));

    expect(merged.entries.map((each) => each.seq)).toEqual([2, 3, 6]);
  });

  it("appends a merged entry when the newest entry has its error but is another kind", () => {
    const retrying: LogEntryView = { seq: 2, at: NOON, level: "warning", kind: "retrying", error: "network", message: "again", retryAt: NOON + 9 };
    const merged = mergeLog(mergeLog(EMPTY_LOG, replyOf(retrying)), replyOf(failure(5, 2)));

    expect(merged.entries.map((each) => each.seq)).toEqual([2, 5]);
  });

  it("appends a merged entry when the newest failure has another error", () => {
    const held = mergeLog(EMPTY_LOG, replyOf(failure(2, 1, "tls")));
    const merged = mergeLog(held, replyOf(failure(5, 2, "network")));

    expect(merged.entries.map((each) => each.seq)).toEqual([2, 5]);
  });

  it("appends a failure with a count of one", () => {
    const merged = mergeLog(mergeLog(EMPTY_LOG, replyOf(failure(2, 1))), replyOf(failure(3, 1)));

    expect(merged.entries.map((each) => each.seq)).toEqual([2, 3]);
  });
});

describe("filterLevels", () => {
  const entries = [entry(1, "info"), entry(2, "warning"), entry(3, "error"), entry(4, "warning")];

  it("keeps the levels shown, in order", () => {
    expect(filterLevels(entries, new Set<LogLevel>(["warning", "error"])).map((each) => each.seq)).toEqual([2, 3, 4]);
    expect(filterLevels(entries, new Set<LogLevel>(["info"])).map((each) => each.seq)).toEqual([1]);
  });

  it("shows nothing when no level is shown", () => {
    expect(filterLevels(entries, new Set())).toEqual([]);
  });
});

describe("dayHeader", () => {
  it("opens the first entry and each new day, not the entries between", () => {
    const monday = entry(1, "info", NOON);
    const later = entry(2, "info", NOON + 60);
    const tuesday = entry(3, "info", NOON + DAY);

    expect(dayHeader(undefined, monday, { zone: "UTC" })).toBe("Dec 21, 2026");
    expect(dayHeader(monday, later, { zone: "UTC" })).toBeUndefined();
    expect(dayHeader(later, tuesday, { zone: "UTC" })).toBe("Dec 22, 2026");
  });

  it("goes by the entries shown, so a hidden day's neighbor opens its own", () => {
    expect(dayHeader(entry(1, "info", NOON), entry(3, "info", NOON + 2 * DAY), { zone: "UTC" })).toBe("Dec 23, 2026");
  });
});

describe("logText", () => {
  const entries: LogEntryView[] = [
    { seq: 1, at: NOON, level: "info", kind: "started" },
    { seq: 2, at: NOON + 5, level: "warning", kind: "connection_failed", error: "network", message: "cdn1 reset the connection", count: 1, firstAt: NOON + 5 },
  ];

  it("writes a line for each entry shown", () => {
    expect(logText(entries, false, [], WORDING)).toBe("2026-12-21 12:00:00 info Started\n2026-12-21 12:00:05 warning A connection failed: cdn1 reset the connection. Retrying it.");
  });

  it("starts with the notice when earlier entries were removed", () => {
    expect(logText(entries.slice(0, 1), true, [], WORDING)).toBe("Earlier entries were removed.\n2026-12-21 12:00:00 info Started");
  });

  it("inserts a dropped-entries line at the gap when copying", () => {
    expect(logText(entries, false, [{ seq: 2, count: 3 }], WORDING)).toContain("3 entries here weren't kept, because the log holds only its newest entries.");
    expect(logText(entries, false, [{ seq: 2, count: 1 }], WORDING)).toContain("1 entry here wasn't kept, because the log holds only its newest entries.");
  });
});

describe("announcement", () => {
  it("says nothing without new entries", () => {
    expect(announcement([], WORDING)).toBe("");
  });

  it("reads one new entry with its level", () => {
    expect(announcement([entry(1, "warning")], WORDING)).toBe("Warning: Resumed");
  });

  it("counts several and reads the latest", () => {
    expect(announcement([entry(1), entry(2, "error")], WORDING)).toBe("2 new entries. Latest, Error: Resumed");
  });
});
