// The real main window over the fake engine, for DOM tests that need the
// list, its header, and the detail pane together.

import { render } from "@solidjs/testing-library";
import { vi } from "vitest";

import { App } from "../App";
import { FakeEngine } from "../preview/engine";
import { type Scenario, SCENARIOS } from "../preview/scenario";
import { createFakeShell } from "../preview/shell";
import { FakeTransport } from "../preview/transport";
import { createClientSettingsFor } from "../settings/apply";
import type { SettingsTrigger } from "../shell";
import { settleReads } from "./user";

const NOW = 1_800_000_000;

/** The list redraws on this beat (FEATURES §5 "Live updates"). */
const REFRESH_MS = 250;

/** The list shows what events changed at its next beat. */
export async function redrawn(): Promise<void> {
  await vi.advanceTimersByTimeAsync(REFRESH_MS);
}

const CHANNEL = { postMessage: () => undefined, addEventListener: () => undefined, removeEventListener: () => undefined };

/** jsdom has no layout, so nothing resizes; the list reads its box once, as 0 by 0. */
class StillObserver {
  observe(): void {}
  disconnect(): void {}
}

/** The shell hands out a new description of the engine at each connect, which builds the job list again. */
function asShellConnects(transport: FakeTransport): FakeTransport {
  return Object.assign(Object.create(transport) as FakeTransport, {
    connect: async () => ({ ...(await transport.connect()) }),
  });
}

/** `shellCalls` is what the fake shell was asked to do, such as `openJobFile {id}`. `prepare` runs on the engine and the cleared local storage before the window opens. */
export async function mountMainWindow(scenario: Scenario = SCENARIOS.all, prepare: (engine: FakeEngine) => void = () => undefined) {
  vi.stubGlobal("ResizeObserver", StillObserver);
  localStorage.clear();
  const engine = new FakeEngine(scenario, NOW);
  prepare(engine);
  const link = new FakeTransport(engine, scenario.connection);
  const transport = asShellConnects(link);
  const shellCalls: string[] = [];
  const settingsOpened: [string | undefined, SettingsTrigger | undefined][] = [];
  const openSettings = (section?: string, trigger?: SettingsTrigger) => void settingsOpened.push([section, trigger]);
  const { shell } = createFakeShell({ desktop: scenario.desktop, leftOver: scenario.leftOver, channel: CHANNEL, addText: "", updateResult: scenario.updateResult, openSettings }, shellCalls);
  render(() => <App transport={transport} shell={shell} client={createClientSettingsFor(shell)} />);
  await settleReads();
  await redrawn();
  /** The engine goes away and comes back: the window gets a new session, as after the shell's reconnect. */
  const reconnect = async () => void (await link.restart());
  return { engine, transport, reconnect, shellCalls, settingsOpened };
}
