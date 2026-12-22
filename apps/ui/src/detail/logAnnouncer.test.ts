import { createRoot, createSignal } from "solid-js";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import type { LogEntryView, LogLevel } from "../engine/rpc.gen";
import { ANNOUNCE_MS, createAnnouncer } from "./logAnnouncer";

const WORDING = { sizeBase: 1000 as const, zone: "UTC", now: 1_800_000_000 };

function entry(seq: number, level: LogLevel = "info", kind = "resumed"): LogEntryView {
  return { seq, at: WORDING.now, level, kind } as LogEntryView;
}

function announcer() {
  return createRoot((dispose) => {
    const [added, setAdded] = createSignal<readonly LogEntryView[]>([]);
    const [shown, setShown] = createSignal<ReadonlySet<LogLevel>>(new Set<LogLevel>(["info", "warning", "error"]));
    const heard = createAnnouncer(added, shown, () => WORDING);
    return { ...heard, dispose, arrive: (...entries: LogEntryView[]) => setAdded(entries), setShown };
  });
}

describe("createAnnouncer", () => {
  beforeEach(() => void vi.useFakeTimers());
  afterEach(() => void vi.useRealTimers());

  it("says nothing before an entry arrives, and the first one at once", () => {
    const fake = announcer();
    expect(fake.text()).toBe("");

    fake.arrive(entry(1, "warning"));

    expect(fake.text()).toBe("Warning: Resumed");
    fake.dispose();
  });

  it("holds entries that arrive within the period and says their count and the latest when it ends", () => {
    const fake = announcer();
    fake.arrive(entry(1));
    fake.arrive(entry(2));
    vi.advanceTimersByTime(250);
    fake.arrive(entry(3), entry(4, "error"));

    expect(fake.text()).toBe("Info: Resumed");
    vi.advanceTimersByTime(ANNOUNCE_MS - 250 - 1);
    expect(fake.text()).toBe("Info: Resumed");
    vi.advanceTimersByTime(1);
    expect(fake.text()).toBe("3 new entries. Latest, Error: Resumed");
    fake.dispose();
  });

  it("announces at most once in the period however often entries arrive", () => {
    const fake = announcer();
    const said: string[] = [];
    for (let poll = 0; poll < 40; poll += 1) {
      fake.arrive({ seq: poll + 1, at: WORDING.now, level: "info", kind: "redirected", to: `https://mirror${poll}.example.net/a` });
      said.push(fake.text());
      vi.advanceTimersByTime(250);
    }

    expect(new Set(said).size).toBe(5);
    fake.dispose();
  });

  it("announces a later entry at once once the period has passed quietly", () => {
    const fake = announcer();
    fake.arrive(entry(1));
    vi.advanceTimersByTime(ANNOUNCE_MS * 2);

    fake.arrive(entry(2, "error"));

    expect(fake.text()).toBe("Error: Resumed");
    fake.dispose();
  });

  it("filters by the levels shown when entries arrive, and a toggle alone says nothing", () => {
    const fake = announcer();
    fake.setShown(new Set<LogLevel>(["error"]));
    fake.arrive(entry(1, "warning"));
    expect(fake.text()).toBe("");

    fake.setShown(new Set<LogLevel>(["warning"]));
    vi.advanceTimersByTime(ANNOUNCE_MS * 2);
    expect(fake.text()).toBe("");

    fake.arrive(entry(2, "warning"));
    expect(fake.text()).toBe("Warning: Resumed");
    fake.dispose();
  });

  it("does not announce an entry of a kind it does not know", () => {
    const fake = announcer();

    fake.arrive(entry(1, "info", "from_the_future"));

    expect(fake.text()).toBe("");
    fake.dispose();
  });

  it("forgets what waits when cleared, as when another job is selected", () => {
    const fake = announcer();
    fake.arrive(entry(1));
    fake.arrive(entry(2, "warning"));

    fake.clear();
    vi.advanceTimersByTime(ANNOUNCE_MS * 2);
    expect(fake.text()).toBe("");
    fake.arrive(entry(3, "error"));

    expect(fake.text()).toBe("Error: Resumed");
    fake.dispose();
  });
});
