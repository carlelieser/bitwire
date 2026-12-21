import { describe, expect, it } from "vitest";

import type { JobLogView, LogEntryView, LogLevel } from "../engine/rpc.gen";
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
    expect(mergeLog({ entries: [entry(1)], hasEarlier: false }, reply(2, 2, false)).hasEarlier).toBe(false);
  });

  it("keeps the newest entries within the limit and says earlier ones went", () => {
    const merged = mergeLog(mergeLog(EMPTY_LOG, reply(1, LOG_LIMIT)), reply(LOG_LIMIT + 1, LOG_LIMIT + 2));

    expect(merged.entries).toHaveLength(LOG_LIMIT);
    expect(merged.entries[0]?.seq).toBe(3);
    expect(merged.entries.at(-1)?.seq).toBe(LOG_LIMIT + 2);
    expect(merged.hasEarlier).toBe(true);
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

    expect(dayHeader(undefined, monday, "UTC")).toBe("Dec 21, 2026");
    expect(dayHeader(monday, later, "UTC")).toBeUndefined();
    expect(dayHeader(later, tuesday, "UTC")).toBe("Dec 22, 2026");
  });

  it("goes by the entries shown, so a hidden day's neighbor opens its own", () => {
    expect(dayHeader(entry(1, "info", NOON), entry(3, "info", NOON + 2 * DAY), "UTC")).toBe("Dec 23, 2026");
  });
});

describe("logText", () => {
  const entries: LogEntryView[] = [
    { seq: 1, at: NOON, level: "info", kind: "started" },
    { seq: 2, at: NOON + 5, level: "warning", kind: "connection_failed", error: "network", message: "cdn1 reset the connection" },
  ];

  it("writes a line for each entry shown", () => {
    expect(logText(entries, false, WORDING)).toBe("2026-12-21 12:00:00 info Started\n2026-12-21 12:00:05 warning A connection failed: cdn1 reset the connection. Retrying it.");
  });

  it("starts with the notice when earlier entries were removed", () => {
    expect(logText(entries.slice(0, 1), true, WORDING)).toBe("Earlier entries were removed.\n2026-12-21 12:00:00 info Started");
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
