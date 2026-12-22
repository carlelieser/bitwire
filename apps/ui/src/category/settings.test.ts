import { createRoot } from "solid-js";
import { describe, expect, it } from "vitest";

import { EngineApi, type SettingsView } from "../engine/rpc.gen";
import type { EngineNotification, EngineTransport } from "../engine/transport";
import { createCategorySettings } from "./settings";

const view = (name: string): SettingsView => ({ "categories.builtin": [{ id: "documents", name }], "categories.user": [], "storage.sort_by_category": false, "storage.default_dir": "/d" }) as unknown as SettingsView;

function setup() {
  const reads: ((view: SettingsView) => void)[] = [];
  const api = new EngineApi({ call: () => new Promise((resolve) => reads.push(resolve as never)) });
  let send: (notification: EngineNotification) => void = () => undefined;
  const transport = { listen: (listener: typeof send) => ((send = listener), () => undefined) } as unknown as EngineTransport;
  const state = createRoot(() => createCategorySettings(api, transport));
  const changed = (seq: number, name: string) => send({ method: "settings.changed", params: { seq, settings: view(name) } } as EngineNotification);
  const names = () => state.settings()?.lists.builtin.map((category) => category.name);
  return { reads, state, send: (notification: EngineNotification) => send(notification), changed, names };
}

describe("the live category settings", () => {
  it("takes a change newer than the last, and ignores an older or repeated one", () => {
    const { reads, changed, names } = setup();
    reads[0]?.(view("First"));
    changed(5, "Five");
    changed(4, "Four");
    changed(5, "Again");

    expect(names()).toEqual(["Five"]);
  });

  it("never lets a read that began before a change overwrite it", async () => {
    const { reads, changed, names, send } = setup();
    send({ method: "events.resync", params: { seq: 9 } } as EngineNotification);
    changed(10, "Changed");
    reads[1]?.(view("Stale"));
    await Promise.resolve();

    expect(names()).toEqual(["Changed"]);
  });

  it("reads again on a resync", async () => {
    const { reads, send, names } = setup();
    reads[0]?.(view("First"));
    await Promise.resolve();
    send({ method: "events.resync", params: { seq: 3 } } as EngineNotification);
    reads[1]?.(view("Second"));
    await Promise.resolve();

    expect(names()).toEqual(["Second"]);
  });
});
