import { createRoot } from "solid-js";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { heldEngine, SETTINGS } from "../testing/heldEngine";
import { ManualScheduler } from "../testing/manualScheduler";
import { createSidebarState } from "../sidebar/state";
import { createJobsData } from "./data";

type Engine = ReturnType<typeof heldEngine>;

/** How the window reads one thing again: after a failed read, and as the engine's events ask. */
interface Kind {
  name: string;
  method: string;
  what: string;
  retry: (engine: Engine) => Promise<void>;
  refresh?: (engine: Engine) => Promise<void>;
}

const afterBackoff = async () => void (await vi.advanceTimersByTimeAsync(30_000));
const resync = (engine: Engine) => engine.send("events.resync", { seq: 1 });
const queueChanged = (engine: Engine) => engine.send("queue.changed", { seq: 1 });

const KINDS: Kind[] = [
  { name: "downloads", method: "job.list", what: "downloads", retry: afterBackoff, refresh: resync },
  { name: "queues", method: "queue.list", what: "queues", retry: afterBackoff, refresh: queueChanged },
  { name: "categories", method: "settings.get", what: "categories", retry: afterBackoff, refresh: resync },
  { name: "history", method: "engine.status", what: "download history", retry: afterBackoff },
];

const OTHER_METHODS = ["job.list", "queue.list", "settings.get", "engine.status", "job.counts"];

function open() {
  const engine = heldEngine();
  const storage = { getItem: () => null, setItem: () => undefined };
  const link = { isConnected: () => true, scheduler: new ManualScheduler() };
  const data = createRoot(() => createJobsData(engine.transport, createSidebarState(storage), link));
  return { engine, data, link, banner: () => data.failure() };
}

beforeEach(() => void vi.useFakeTimers());
afterEach(() => void vi.useRealTimers());

describe.each(KINDS)("the banner for the $name", (kind) => {
  const words = (reason: string) => `Bitwire couldn't load your ${kind.what}: ${reason}`;

  it("shows when a read fails", async () => {
    const { engine, banner } = open();

    await engine.fail(kind.method, "gone");

    expect(banner()).toBe(words("gone"));
  });

  it("goes when the next read of the same thing answers", async () => {
    const { engine, banner } = open();
    await engine.fail(kind.method, "gone");

    await kind.retry(engine);
    await engine.answer(kind.method, 1);

    expect(banner()).toBeNull();
  });

  it("stays while a read of something else answers", async () => {
    const { engine, banner } = open();
    await engine.fail(kind.method, "gone");

    for (const other of OTHER_METHODS.filter((method) => method !== kind.method)) {
      await engine.answer(other);
    }

    expect(banner()).toBe(words("gone"));
  });

});

describe.each(KINDS.filter((kind) => kind.refresh !== undefined))("the banner for the $name, read again", (kind) => {
  it("returns when a later read fails", async () => {
    const { engine, banner } = open();
    await engine.fail(kind.method, "gone");
    await kind.retry(engine);
    await engine.answer(kind.method, 1);

    await kind.refresh?.(engine);
    await engine.fail(kind.method, "gone again", 2);

    expect(banner()).toBe(`Bitwire couldn't load your ${kind.what}: gone again`);
  });
});

describe("the history", () => {
  it("is read until it answers, and not again", async () => {
    const { engine } = open();
    await engine.fail("engine.status", "gone");
    await afterBackoff();
    await engine.answer("engine.status", 1);

    await afterBackoff();

    expect(engine.reads("engine.status")).toBe(2);
  });
});

describe("when several loads fail", () => {
  const reason = "gone";
  const said = (what: string) => `Bitwire couldn't load your ${what}: ${reason}`;

  it("shows one banner at a time, in the order downloads, queues, categories, history, counts, and the next when each goes", async () => {
    const { engine, link, banner } = open();
    for (const method of OTHER_METHODS) {
      await engine.fail(method, reason);
    }
    expect(banner()).toBe(said("downloads"));

    await afterBackoff();
    link.scheduler.advance(30_000);
    await engine.answer("job.list", 1);
    expect(banner()).toBe(said("queues"));
    await engine.answer("queue.list", 1);
    expect(banner()).toBe(said("categories"));
    await engine.answer("settings.get", 1);
    expect(banner()).toBe(said("download history"));
    await engine.answer("engine.status", 1);
    expect(banner()).toBe(`${said("download counts")}.`);
    await engine.answer("job.counts", 1);

    expect(banner()).toBeNull();
  });
});

describe("the categories banner", () => {
  it("stays when the engine sends settings that are not newer than the last it saw", async () => {
    const { engine, banner } = open();
    await resync(engine);
    await engine.fail("settings.get", "gone", 0);
    await engine.fail("settings.get", "gone", 1);

    await engine.send("settings.changed", { seq: 1, settings: SETTINGS });

    expect(banner()).toBe("Bitwire couldn't load your categories: gone");
  });

  it("goes when the engine sends the settings, which a read of them still to come would only repeat", async () => {
    const { engine, banner } = open();
    await engine.fail("settings.get", "gone");

    await engine.send("settings.changed", { seq: 1, settings: SETTINGS });

    expect(banner()).toBeNull();
  });
});

describe("a reply that arrives out of order", () => {
  it("keeps the queues of the newer read when an older read answers after it", async () => {
    const { engine, data } = open();
    await queueChanged(engine);
    await engine.answer("queue.list", 1, { queues: [{ id: "new", name: "Newer" }] });

    await engine.answer("queue.list", 0, { queues: [{ id: "old", name: "Older" }] });

    expect([...data.queueNames().values()]).toEqual(["Newer"]);
  });

  it("does not bring the queues banner back when an older failed read comes after a newer answered one", async () => {
    const { engine, banner } = open();
    await queueChanged(engine);
    await engine.answer("queue.list", 1);

    await engine.fail("queue.list", "too late", 0);

    expect(banner()).toBeNull();
  });

  it("does not bring the categories banner back when an older failed read comes after a newer answered one", async () => {
    const { engine, banner } = open();
    await resync(engine);
    await engine.answer("settings.get", 1);

    await engine.fail("settings.get", "too late", 0);

    expect(banner()).toBeNull();
  });
});
