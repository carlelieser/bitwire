// The plugin list in every window the app opens (#627, #441): the main window
// and the add window read it through the engine's `plugin.*` calls, as Settings
// does, so a reconnect reads it again in each.

import { render } from "@solidjs/testing-library";
import { describe, expect, it, vi } from "vitest";

import { FakeEngine } from "../preview/engine";
import { SCENARIOS } from "../preview/scenario";
import { createFakeShell } from "../preview/shell";
import { FakeTransport } from "../preview/transport";
import { createClientSettingsFor } from "../settings/apply";
import { mountMainWindowWithEnginePlugins, redrawn } from "../testing/mainWindow";
import { settleReads } from "../testing/user";
import { windowFor } from "../windowFor";

const NOW = 1_800_000_000;
const SCENARIO = SCENARIOS["plugins-engine-main"];
const CHANNEL = { postMessage: () => undefined, addEventListener: () => undefined, removeEventListener: () => undefined };

/** The engine's `plugin.list` answers from now on, counted. */
function listReads(engine: FakeEngine) {
  const reads = { count: 0 };
  const list = engine.pluginList.bind(engine);
  Object.assign(engine, { pluginList: () => ((reads.count += 1), list()) });
  return reads;
}

/** A window the app opens for `label`, over the fake engine, with the text the shell holds for the add window. */
async function opened(label: "main" | "add" | "settings") {
  vi.stubGlobal("ResizeObserver", class { observe() {} unobserve() {} disconnect() {} });
  localStorage.clear();
  const engine = new FakeEngine(SCENARIO, NOW);
  const transport = new FakeTransport(engine, SCENARIO.connection);
  const { shell } = createFakeShell({ desktop: SCENARIO.desktop, leftOver: null, channel: CHANNEL, addText: "https://files.example/a.iso", updateResult: SCENARIO.updateResult, openSettings: () => undefined }, []);
  render(() => windowFor(label, { transport, shell, client: createClientSettingsFor(shell) }));
  await settleReads();
  await redrawn();
  return { engine, transport };
}

describe("the main window's plugins", () => {
  it("are read again from the engine after a reconnect", async () => {
    const { engine, reconnect } = await mountMainWindowWithEnginePlugins();
    const reads = listReads(engine);

    await reconnect();
    await settleReads();
    await redrawn();

    expect(reads.count).toBe(1);
  });
});

describe("the window the app opens for a label", () => {
  it.each(["main", "add", "settings"] as const)("reads the plugin list again for a reconnect in the %s window", async (label) => {
    const { engine, transport } = await opened(label);
    const reads = listReads(engine);

    await transport.restart();
    await settleReads();
    await redrawn();

    expect(reads.count).toBe(1);
  });
});
