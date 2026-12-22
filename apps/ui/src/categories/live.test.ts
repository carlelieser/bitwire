import { createRoot } from "solid-js";
import { describe, expect, it } from "vitest";

import { EngineApi, type SettingsView } from "../engine/rpc.gen";
import type { EngineNotification, EngineTransport } from "../engine/transport";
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
    return createLiveCategories(fake.api, fake.transport, (error) => failures.push(error));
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
});
