import { createRoot } from "solid-js";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { RETRY_FIRST_MS } from "../detail/retry";

import { EngineApi, type SettingsView } from "../engine/rpc.gen";
import { type EngineChange, type EngineInfo, type EngineNotification, type EngineTransport, resyncOnReconnect } from "../engine/transport";
import { DEFAULT_BUILTIN } from "./list";
import { createLiveCategories } from "./live";

type Answer = { succeed: (settings: SettingsView) => void; fail: (error: unknown) => void };

/** An engine whose `settings.get` waits: each read is answered when the test says so. */
function stubEngine() {
  const answers: Answer[] = [];
  const listeners = new Set<(notification: EngineNotification) => void>();
  const api = new EngineApi({
    call: () =>
      new Promise<SettingsView>((resolve, reject) => {
        answers.push({ succeed: resolve, fail: reject });
      }),
  });
  const transport = { listen: (listener: (notification: EngineNotification) => void) => (listeners.add(listener), () => void listeners.delete(listener)) } as EngineTransport;
  const send = (method: string, params: unknown) => listeners.forEach((listener) => listener({ method, params }));
  return { api, transport, answers, send };
}

const settings = (userNames: string[], builtinName = "Documents"): SettingsView =>
  ({
    "categories.builtin": DEFAULT_BUILTIN.map((category) => (category.id === "documents" ? { ...category, name: builtinName } : category)),
    "categories.user": userNames.map((name) => ({ id: name.toLowerCase(), name, extensions: [] })),
    "storage.sort_by_category": false,
    "storage.default_dir": "/Downloads",
  }) as unknown as SettingsView;

/** Lets the promise chains of an answered read run; they need microtasks only. */
async function flush(): Promise<void> {
  for (let turn = 0; turn < 10; turn += 1) {
    await Promise.resolve();
  }
}

function open() {
  const fake = stubEngine();
  const failures: unknown[] = [];
  const dispose = { run: () => undefined as void };
  const categories = createRoot((stop) => {
    dispose.run = stop;
    return createLiveCategories(fake.api, fake.transport, { failed: (error) => failures.push(error), recovered: () => undefined }).categories;
  });
  const names = () => categories().items.map((item) => item.name);
  return { ...fake, categories, names, failures, dispose: dispose.run };
}

describe("the live category list", () => {
  it("shows the built-in categories with Bitwire's wording until the first read, then the settings' names and order", async () => {
    const live = open();
    expect(live.categories().isLoaded).toBe(false);
    expect(live.names()).toEqual(["Documents", "Archives", "Audio", "Video", "Images", "Programs", "Disk images", "Other"]);

    live.answers[0]?.succeed(settings(["Work"], "Papers"));
    await flush();

    expect(live.categories().isLoaded).toBe(true);
    expect(live.names()).toEqual(["Papers", "Archives", "Audio", "Video", "Images", "Programs", "Disk images", "Other", "Work"]);
  });

  it("does not let a read that began before a change overwrite it", async () => {
    const live = open();
    live.answers[0]?.succeed(settings([]));
    await flush();
    live.send("events.resync", { seq: 5 });

    live.send("settings.changed", { seq: 6, settings: settings(["New"]) });
    live.answers[1]?.succeed(settings(["Old"]));
    await flush();

    expect(live.names().slice(8)).toEqual(["New"]);
  });

  it("ignores a change that is not newer than the last one seen", async () => {
    const live = open();
    live.send("settings.changed", { seq: 9, settings: settings(["Newer"]) });

    live.send("settings.changed", { seq: 8, settings: settings(["Older"]) });
    live.send("settings.changed", { seq: 9, settings: settings(["Same"]) });

    expect(live.names().slice(8)).toEqual(["Newer"]);
  });

  it("takes a resync's number as the new baseline, as the engine's numbers start again after it restarts", async () => {
    const live = open();
    live.send("settings.changed", { seq: 900, settings: settings(["Before"]) });
    live.send("events.resync", { seq: 3 });
    live.answers[1]?.succeed(settings(["Read"]));
    await flush();

    live.send("settings.changed", { seq: 4, settings: settings(["After"]) });

    expect(live.names().slice(8)).toEqual(["After"]);
  });

  it("applies the first change after the shell reopened its events stream, which counts from 1 again", async () => {
    const live = open();
    live.send("settings.changed", { seq: 5, settings: settings(["Before"]) });
    // As the shell sends it once the stream is open again (`session/events.rs`).
    live.send("events.resync", { seq: 0 });
    live.answers[1]?.succeed(settings(["Read"]));
    await flush();

    live.send("settings.changed", { seq: 1, settings: settings(["After"]) });

    expect(live.names().slice(8)).toEqual(["After"]);
  });

  it("hears a change after the window reconnects, from the resync its transport makes up (#437)", async () => {
    const fake = stubEngine();
    const watchers = new Set<(change: EngineChange) => void>();
    const watch = (listener: (change: EngineChange) => void) => (watchers.add(listener), () => void watchers.delete(listener));
    const transport = {
      listen: (listener: (notification: EngineNotification) => void) => {
        const stops = [fake.transport.listen(listener), resyncOnReconnect(watch, listener)];
        return () => stops.forEach((stop) => stop());
      },
    } as EngineTransport;
    const categories = createRoot(() => createLiveCategories(fake.api, transport).categories);
    fake.answers[0]?.succeed(settings(["Before"]));
    await flush();

    watchers.forEach((listener) => listener({ kind: "connected", info: {} as EngineInfo }));
    fake.send("settings.changed", { seq: 10, settings: settings(["After"]) });

    expect(categories().items.map((item) => item.name).slice(8)).toEqual(["After"]);
  });

  it("takes a resync that gives no number as one that starts from 0", async () => {
    const live = open();
    live.send("settings.changed", { seq: 5, settings: settings(["Before"]) });
    live.send("events.resync", {});
    await flush();

    live.send("settings.changed", { seq: 1, settings: settings(["After"]) });

    expect(live.names().slice(8)).toEqual(["After"]);
  });
});

describe("the live category list as one list for every window part", () => {
  it("carries whether downloads are sorted, the download folder, and a category's own folder", async () => {
    const live = open();
    const sorted = { ...settings(["Anime"]), "storage.sort_by_category": true, "storage.default_dir": "/Media" } as unknown as SettingsView;
    sorted["categories.user"] = [{ id: "anime", name: "Anime", extensions: ["mkv"], folder: "/Media/Anime" }];

    live.answers[0]?.succeed(sorted);
    await flush();

    const read = live.categories();
    expect([read.isSorting, read.downloadFolder, read.items.at(-1)?.folder]).toEqual([true, "/Media", "/Media/Anime"]);
  });

  it("takes the first change of a window made after the engine restarted, whose numbers start again", async () => {
    const before = open();
    before.send("settings.changed", { seq: 900, settings: settings(["Before"]) });
    before.dispose();

    const after = open();
    after.send("settings.changed", { seq: 1, settings: settings(["After"]) });

    expect(after.names().slice(8)).toEqual(["After"]);
  });

  it("does not let a read that failed after a change replace the change with an error", async () => {
    const live = open();
    live.send("settings.changed", { seq: 1, settings: settings(["Changed"]) });

    live.answers[0]?.fail(new Error("not connected"));
    await flush();

    expect(live.names().slice(8)).toEqual(["Changed"]);
    expect(live.categories().failure).toBeUndefined();
    expect(live.failures).toHaveLength(0);
  });

  it("keeps the settings it has when a later read fails, and reports no failure of the list", async () => {
    const live = open();
    live.answers[0]?.succeed(settings(["Work"]));
    await flush();
    live.send("events.resync", { seq: 1 });

    live.answers[1]?.fail(new Error("not connected"));
    await flush();

    expect(live.names().slice(8)).toEqual(["Work"]);
    expect(live.categories().failure).toBeUndefined();
  });
});

describe("the live category list after a failed read", () => {
  beforeEach(() => void vi.useFakeTimers());
  afterEach(() => void vi.useRealTimers());

  it("reads again after the first delay and then twice that, until a read answers", async () => {
    const live = open();
    live.answers[0]?.fail(new Error("not connected"));
    await flush();
    expect(live.failures).toHaveLength(1);
    expect(live.categories().isLoaded).toBe(false);
    expect(live.categories().failure).toBe("not connected");

    vi.advanceTimersByTime(RETRY_FIRST_MS - 1);
    expect(live.answers).toHaveLength(1);
    vi.advanceTimersByTime(1);
    expect(live.answers).toHaveLength(2);
    live.answers[1]?.fail(new Error("not connected"));
    await flush();
    vi.advanceTimersByTime(2 * RETRY_FIRST_MS);
    expect(live.answers).toHaveLength(3);
    live.answers[2]?.succeed(settings(["Work"]));
    await flush();

    expect(live.names().slice(8)).toEqual(["Work"]);
    expect(live.categories().failure).toBeUndefined();
    vi.advanceTimersByTime(60_000);
    expect(live.answers).toHaveLength(3);
  });

  it("reads at once when the engine comes back, without waiting for the delay", async () => {
    const live = open();
    live.answers[0]?.fail(new Error("not connected"));
    await flush();

    live.send("events.resync", { seq: 1 });
    live.answers[1]?.succeed(settings(["Work"]));
    await flush();

    expect(live.names().slice(8)).toEqual(["Work"]);
    vi.advanceTimersByTime(60_000);
    expect(live.answers).toHaveLength(2);
  });

  it("stops trying once its window is gone", async () => {
    const live = open();
    live.answers[0]?.fail(new Error("not connected"));
    await flush();

    live.dispose();
    vi.advanceTimersByTime(60_000);

    expect(live.answers).toHaveLength(1);
  });
});
