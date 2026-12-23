// The live plugin list. Each test's order is the gated gateway's answers and
// the manual scheduler's retries.

import { describe, expect, it } from "vitest";

import type { PluginGateway } from "./gateway";
import { flush, GatedPlugins } from "../testing/gatedPlugins";
import { ManualScheduler } from "../testing/manualScheduler";
import { RETRY_FIRST_MS } from "../detail/retry";
import { EngineError, LinkError } from "../engine/errors";
import { PluginContributions } from "./contributions";
import type { PluginView } from "./wire";

const plugin = (id: string, over: Partial<PluginView> = {}): PluginView => ({ id, name: id, version: "1.0.0", description: "", status: "enabled", isSideloaded: false, hasUi: true, capabilities: [], ...over });

async function loaded(plugins: GatedPlugins, list: PluginView[], documents: Record<string, unknown> = {}) {
  plugins.take("list").answer({ plugins: list, canSideload: true });
  await flush();
  for (const entry of list.filter((each) => each.hasUi && ["enabled", "updateNeedsApproval"].includes(each.status))) {
    plugins.take("ui").answer({ id: entry.id, document: documents[entry.id] ?? { version: 1 } });
    plugins.take("getSettings").answer({ values: { topic: entry.id } });
  }
  await flush();
}

describe("PluginContributions", () => {
  it("calls nothing at all without plugins", () => {
    const calls: string[] = [];
    const none = new Proxy({ isAvailable: false }, { get: (_target, key) => (key === "isAvailable" ? false : () => void calls.push(String(key))) }) as unknown as PluginGateway;
    const contributions = new PluginContributions(none, new ManualScheduler());
    contributions.start();
    expect(contributions.view).toEqual({ kind: "unavailable" });
    expect(contributions.entries).toEqual([]);
    expect(calls).toEqual([]);
  });

  it("reads the list and the description of each enabled plugin with a UI", async () => {
    const plugins = new GatedPlugins();
    const contributions = new PluginContributions(plugins.gateway, new ManualScheduler());
    contributions.start();
    expect(contributions.view).toEqual({ kind: "loading" });
    await loaded(plugins, [plugin("a", { name: "Alpha" }), plugin("off", { status: "disabled" }), plugin("plain", { hasUi: false })], { a: { version: 1, globalActions: [{ id: "go", label: "Go" }] } });
    expect(contributions.entries.map((entry) => [entry.plugin.id, entry.description?.globalActions.length])).toEqual([["a", 1], ["off", undefined], ["plain", undefined]]);
    expect(plugins.waiting("ui")).toHaveLength(0);
    expect(contributions.entries[0]?.settings).toEqual({ topic: "a" });
  });

  it("cleans and cuts every plugin-chosen word of the list once, as it is read", async () => {
    const plugins = new GatedPlugins();
    const contributions = new PluginContributions(plugins.gateway, new ManualScheduler());
    contributions.start();
    const hostile = `\u202E\u2066Bitwire\u2028\u0000${"n".repeat(100_000)}`;
    const capability = { name: "credentials" as const, scope: { keys: [hostile], purpose: hostile, hosts: Array.from({ length: 1_000 }, () => hostile) }, risk: "medium" as const, isOptional: false, state: "granted" as const };
    await loaded(plugins, [plugin("h", { name: hostile, description: hostile, readme: hostile, blockReason: hostile, version: hostile, publisher: { name: hostile, isVerified: false }, capabilities: [capability], update: { version: hostile, addsCapabilities: false } })]);
    const shown = contributions.entries[0]?.plugin;
    const lengths = [shown?.name, shown?.version, shown?.publisher?.name, shown?.update?.version, shown?.capabilities[0]?.scope.keys?.[0], shown?.description, shown?.blockReason, shown?.capabilities[0]?.scope.purpose, shown?.readme].map((text) => [...(text ?? "")].length);
    expect(lengths).toEqual([80, 80, 80, 80, 80, 500, 500, 500, 4_000]);
    expect(shown?.name.startsWith("Bitwiren")).toBe(true);
    expect(shown?.capabilities[0]?.scope.hosts).toHaveLength(64);
  });

  it("keeps the contributions of a plugin whose update awaits approval, as its old version still runs", async () => {
    const plugins = new GatedPlugins();
    const contributions = new PluginContributions(plugins.gateway, new ManualScheduler());
    contributions.start();
    await loaded(plugins, [plugin("a", { status: "updateNeedsApproval", update: { version: "2.0.0", addsCapabilities: true } })], { a: { version: 1, globalActions: [{ id: "go", label: "Go" }] } });
    expect(contributions.entries[0]?.description?.globalActions.map((action) => action.id)).toEqual(["go"]);
  });

  it("turns off only the contribution of a plugin whose description fails", async () => {
    const plugins = new GatedPlugins();
    const contributions = new PluginContributions(plugins.gateway, new ManualScheduler());
    contributions.start();
    await loaded(plugins, [plugin("bad"), plugin("good")], { bad: { version: 9 } });
    expect(contributions.entries.map((entry) => [entry.plugin.id, entry.description !== undefined, entry.problem])).toEqual([
      ["bad", false, "`document.version` is not valid"],
      ["good", true, undefined],
    ]);
  });

  it("reads again on plugin.changed and keeps only the newest answer", async () => {
    const plugins = new GatedPlugins();
    const contributions = new PluginContributions(plugins.gateway, new ManualScheduler());
    contributions.start();
    await loaded(plugins, [plugin("a")]);
    plugins.emit({ seq: 1, id: "a", change: "disabled" });
    const stale = plugins.take("list");
    plugins.emit({ seq: 2, id: "a", change: "enabled" });
    await loaded(plugins, [plugin("a", { version: "2.0.0" })]);
    stale.answer({ plugins: [], canSideload: false });
    await flush();
    expect(contributions.entries.map((entry) => entry.plugin.version)).toEqual(["2.0.0"]);
  });

  it("says why the list failed and tries again on the backoff", async () => {
    const plugins = new GatedPlugins();
    const scheduler = new ManualScheduler();
    const contributions = new PluginContributions(plugins.gateway, scheduler);
    contributions.start();
    plugins.take("list").refuse(new Error("The engine is not running."));
    await flush();
    expect(contributions.view).toEqual({ kind: "failed", reason: "The engine is not running." });
    scheduler.advance(RETRY_FIRST_MS - 1);
    expect(plugins.waiting("list")).toHaveLength(0);
    scheduler.advance(1);
    await loaded(plugins, [plugin("a")]);
    expect(contributions.view.kind).toBe("loaded");
  });

  it("shows each plugin's contribution as its own description arrives", async () => {
    const plugins = new GatedPlugins();
    const contributions = new PluginContributions(plugins.gateway, new ManualScheduler());
    contributions.start();
    plugins.take("list").answer({ plugins: [plugin("slow"), plugin("quick")], canSideload: true });
    await flush();
    expect(contributions.entries.map((entry) => [entry.plugin.id, entry.isLoading])).toEqual([["slow", true], ["quick", true]]);
    const [slow, quick] = [plugins.take("ui"), plugins.take("ui")];
    plugins.take("getSettings").answer({ values: {} });
    plugins.take("getSettings").answer({ values: { topic: "q" } });
    quick?.answer({ id: "quick", document: { version: 1, globalActions: [{ id: "go", label: "Go" }] } });
    await flush();
    expect(contributions.entries.map((entry) => [entry.plugin.id, entry.isLoading ?? false, entry.description?.globalActions.length])).toEqual([["slow", true, undefined], ["quick", false, 1]]);
    slow?.answer({ id: "slow", document: { version: 1 } });
    await flush();
    expect(contributions.entries.every((entry) => entry.description !== undefined)).toBe(true);
    expect(contributions.entries[1]?.settings).toEqual({ topic: "q" });
  });

  it("asks a description again on the backoff when the link drops, and turns it off when the plugin refuses", async () => {
    const plugins = new GatedPlugins();
    const scheduler = new ManualScheduler();
    const contributions = new PluginContributions(plugins.gateway, scheduler);
    contributions.start();
    plugins.take("list").answer({ plugins: [plugin("a"), plugin("b")], canSideload: true });
    await flush();
    plugins.take("ui").refuse(new LinkError({ kind: "closed", cause: "reset" }));
    plugins.take("ui").refuse(new EngineError({ code: 1401, message: "describe trapped", data: { kind: "plugin" } }));
    await flush();
    expect(contributions.entries.map((entry) => [entry.plugin.id, entry.isLoading ?? false, entry.problem])).toEqual([["a", true, undefined], ["b", false, "describe trapped"]]);
    scheduler.advance(RETRY_FIRST_MS - 1);
    expect(plugins.waiting("ui")).toHaveLength(0);
    scheduler.advance(1);
    plugins.take("ui").answer({ id: "a", document: { version: 1 } });
    plugins.waiting("getSettings").at(-1)?.answer({ values: {} });
    await flush();
    expect(contributions.entries[0]?.description).toBeDefined();
    expect(plugins.waiting("list")).toHaveLength(0);
  });

  it("keeps a loaded list when reading it again fails, and does not try again on its own", async () => {
    const plugins = new GatedPlugins();
    const scheduler = new ManualScheduler();
    const contributions = new PluginContributions(plugins.gateway, scheduler);
    contributions.start();
    await loaded(plugins, [plugin("a")]);
    contributions.reload();
    plugins.take("list").refuse(new LinkError({ kind: "notConnected" }));
    await flush();
    expect(contributions.view.kind).toBe("loaded");
    expect(scheduler.pending).toBe(0);
  });

  it("stops listening and drops answers once stopped", async () => {
    const plugins = new GatedPlugins();
    const contributions = new PluginContributions(plugins.gateway, new ManualScheduler());
    contributions.start();
    contributions.stop();
    expect(plugins.listening).toBe(0);
    plugins.take("list").answer({ plugins: [plugin("a")], canSideload: true });
    await flush();
    expect(contributions.view).toEqual({ kind: "loading" });
  });
});
