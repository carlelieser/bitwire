import { afterEach, describe, expect, it, vi } from "vitest";

import { EngineError } from "../engine/errors";
import type { EngineNotification } from "../engine/transport";
import { engineGateway } from "./engineGateway";
import { settleReads } from "../testing/user";

afterEach(() => vi.restoreAllMocks());

/** What main's engine lists for plugins, and what it will list with the rest built: written out here, apart from the preview's lists. */
const MAIN_PLUGIN_METHODS = ["plugin.disable", "plugin.enable", "plugin.grant", "plugin.inspect", "plugin.install", "plugin.list", "plugin.logs", "plugin.revoke", "plugin.uninstall"];
const FULL_PLUGIN_METHODS = [...MAIN_PLUGIN_METHODS, "plugin.getSettings", "plugin.invoke", "plugin.options", "plugin.run", "plugin.setSettings", "plugin.ui", "plugin.update"];

const notFound = (method: string) => new EngineError({ code: -32601, message: `unknown method ${method}`, data: { kind: "method_not_found" } });

function link(answer: (method: string) => Promise<unknown>) {
  const calls: string[] = [];
  const listeners = new Set<(notification: EngineNotification) => void>();
  return {
    calls,
    heard: (notification: EngineNotification) => listeners.forEach((each) => each(notification)),
    call: (method: string) => (calls.push(method), answer(method)),
    listen: (listener: (notification: EngineNotification) => void) => (listeners.add(listener), () => void listeners.delete(listener)),
  };
}

describe("the parts the engine serves", () => {
  it("has no Settings tab, Update, or Run without their methods, and the list still works", async () => {
    const engine = link(async () => ({ plugins: [], canSideload: true }));
    const gateway = engineGateway(engine, MAIN_PLUGIN_METHODS);

    expect(gateway.isAvailable).toBe(true);
    expect(gateway.has("settingsTab")).toBe(false);
    expect(gateway.has("update")).toBe(false);
    expect(gateway.has("run")).toBe(false);
    expect(gateway.has("toggle") && gateway.has("install") && gateway.has("activity")).toBe(true);
    expect(await gateway.list()).toEqual({ plugins: [], canSideload: true });
  });

  it("has every part when the engine lists every plugin method", () => {
    const gateway = engineGateway(link(async () => ({})), FULL_PLUGIN_METHODS);

    expect(["settingsTab", "update", "run", "description"].every((part) => gateway.has(part as never))).toBe(true);
  });

  it("is not available without plugin.list", () => {
    const gateway = engineGateway(link(async () => ({})), ["plugin.enable"]);

    expect(gateway.isAvailable).toBe(false);
  });

  it("needs all three methods of the Settings tab", () => {
    const without = FULL_PLUGIN_METHODS.filter((method) => method !== "plugin.setSettings");

    expect(engineGateway(link(async () => ({})), without).has("settingsTab")).toBe(false);
  });
});

describe("a late method_not_found", () => {
  it("hides the parts that call the method and says so once on the console", async () => {
    const warn = vi.spyOn(console, "warn").mockImplementation(() => undefined);
    const gateway = engineGateway(link(async (method) => Promise.reject(notFound(method))), FULL_PLUGIN_METHODS);
    expect(gateway.has("activity")).toBe(true);

    void gateway.logs("ntfy");
    void gateway.logs("ntfy");
    await settleReads();

    expect(gateway.has("activity")).toBe(false);
    expect(gateway.has("toggle")).toBe(true);
    expect(warn).toHaveBeenCalledTimes(1);
  });

  it("passes any other refusal on", async () => {
    const refused = new EngineError({ code: 1401, message: "it faulted", data: { kind: "plugin" } });
    const gateway = engineGateway(link(() => Promise.reject(refused)), FULL_PLUGIN_METHODS);

    await expect(gateway.enable("ntfy")).rejects.toBe(refused);
    expect(gateway.has("toggle")).toBe(true);
  });
});

describe("plugin.changed", () => {
  it("is delivered to the listener and nothing else is", () => {
    const engine = link(async () => ({}));
    const heard: unknown[] = [];
    engineGateway(engine, MAIN_PLUGIN_METHODS).listen((event) => heard.push(event));

    engine.heard({ method: "job.added", params: {} });
    engine.heard({ method: "plugin.changed", params: { change: "enabled", id: "ntfy", seq: 3 } });

    expect(heard).toEqual([{ change: "enabled", id: "ntfy", seq: 3 }]);
  });
});
