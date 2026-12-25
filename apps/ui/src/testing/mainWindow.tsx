// The real main window over the fake engine, for DOM tests that need the
// list, its header, and the detail pane together.

import { render } from "@solidjs/testing-library";
import { vi } from "vitest";

import { App } from "../App";
import { engineGateway } from "../plugins/engineGateway";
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

/** What the windows of one app say to each other. */
export type Channel = Pick<BroadcastChannel, "postMessage" | "addEventListener" | "removeEventListener">;

const CHANNEL: Channel = { postMessage: () => undefined, addEventListener: () => undefined, removeEventListener: () => undefined };

/** jsdom has no layout, so nothing resizes; the list reads its box once, as 0 by 0. */
class StillObserver {
  observe(): void {}
  unobserve(): void {}
  disconnect(): void {}
}

/** The shell hands out a new description of the engine at each connect, which builds no view again (#441). */
function asShellConnects(transport: FakeTransport): FakeTransport {
  return Object.assign(Object.create(transport) as FakeTransport, {
    connect: async () => ({ ...(await transport.connect()) }),
    /** Counts its attempts on the transport itself, as the shell's restart does. */
    restart: async () => ({ ...(await transport.restart()) }),
  });
}

interface Mounting {
  scenario: Scenario;
  prepare: (engine: FakeEngine) => void;
  /** Leaves the connection pending for good. */
  isConnecting: boolean;
  channel: Channel;
  /** Files on another host a start was given, waiting for the window. */
  refusedNames?: readonly string[];
  /** Lists with no link a start was given, waiting for the window. */
  emptyNames?: readonly string[];
  /** Lists whose every link is on another host a start was given, waiting for the window. */
  elsewhereNames?: readonly string[];
  /** The window's plugins, as the app gives them: through the engine's `plugin.*` calls, for the methods it listed. */
  isOverEnginePlugins?: boolean;
}

/** `shellCalls` is what the fake shell was asked to do, such as `openJobFile {id}`; `settingsOpened` is each section and trigger it was asked to open the settings at. `prepare` runs on the engine and the cleared local storage before the window opens. */
export function mountMainWindow(scenario: Scenario = SCENARIOS.all, prepare: (engine: FakeEngine) => void = () => undefined, channel: Channel = CHANNEL) {
  return mount({ scenario, prepare, isConnecting: false, channel });
}

/** The window as a start that was given files on another host opens it, over `scenario`'s engine. */
export function mountMainWindowRefusing(refusedNames: readonly string[], scenario: Scenario = SCENARIOS.all) {
  return mount({ scenario, prepare: () => undefined, isConnecting: false, channel: CHANNEL, refusedNames });
}

/** The window as a start that was given lists with no link opens it. */
export function mountMainWindowWithEmptyLists(emptyNames: readonly string[], scenario: Scenario = SCENARIOS.all) {
  return mount({ scenario, prepare: () => undefined, isConnecting: false, channel: CHANNEL, emptyNames });
}

/** The window as a start that was given lists whose every link is on another host opens it. */
export function mountMainWindowWithElsewhereLists(elsewhereNames: readonly string[], scenario: Scenario = SCENARIOS.all) {
  return mount({ scenario, prepare: () => undefined, isConnecting: false, channel: CHANNEL, elsewhereNames });
}

/** The window as the app opens it, with its plugins through the engine's `plugin.*` calls, over `scenario`'s engine, which serves them (`hasEnginePlugins`). */
export function mountMainWindowWithEnginePlugins(scenario: Scenario = SCENARIOS["plugins-engine-main"]) {
  return mount({ scenario, prepare: () => undefined, isConnecting: false, channel: CHANNEL, isOverEnginePlugins: true });
}

/** The window over an engine that never answers `api.hello`. */
export function mountMainWindowConnecting(scenario: Scenario = SCENARIOS.all) {
  return mount({ scenario, prepare: () => undefined, isConnecting: true, channel: CHANNEL });
}

async function mount({ scenario, prepare, isConnecting, channel, refusedNames, emptyNames, elsewhereNames, isOverEnginePlugins }: Mounting) {
  vi.stubGlobal("ResizeObserver", StillObserver);
  localStorage.clear();
  const engine = new FakeEngine(scenario, NOW);
  prepare(engine);
  const link = new FakeTransport(engine, scenario.connection);
  const connected = asShellConnects(link);
  /** An engine that has not answered `api.hello` yet. */
  const transport = isConnecting ? Object.assign(Object.create(connected) as FakeTransport, { connect: () => new Promise<never>(() => undefined) }) : connected;
  const shellCalls: string[] = [];
  const settingsOpened: [string | undefined, SettingsTrigger | undefined][] = [];
  const openSettings = (section?: string, trigger?: SettingsTrigger) => void settingsOpened.push([section, trigger]);
  const { shell, showAdd, showView, showJob, runSetup } = createFakeShell({ desktop: scenario.desktop, leftOver: scenario.leftOver, channel, addText: "", refusedNames, emptyNames, elsewhereNames, updateResult: scenario.updateResult, openSettings }, shellCalls);
  const pluginsFor = isOverEnginePlugins === true ? (methods: readonly string[]) => engineGateway(transport, methods) : undefined;
  /** Made once: as a prop it would be made again at every read, each with its own listener on the channel. */
  render(() => {
    const client = createClientSettingsFor(shell);
    return <App transport={transport} shell={shell} client={client} pluginsFor={pluginsFor} />;
  });
  await settleReads();
  await redrawn();
  /** The engine goes away and comes back: the window gets a new session, as after the shell's reconnect. */
  const reconnect = async () => void (await link.restart());
  return { engine, transport, reconnect, shellCalls, settingsOpened, showAdd, showView, showJob, runSetup };
}
