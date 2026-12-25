import { cleanup, render, screen } from "@solidjs/testing-library";
import { createRoot, createSignal } from "solid-js";
import { vi } from "vitest";

import { EngineApi, type SettingsPatchParams } from "../engine/rpc.gen";
import type { EngineConnection } from "../engine/session";
import { FakeEngine } from "../preview/engine";
import { SCENARIOS, type ScenarioName } from "../preview/scenario";
import { FakeTransport } from "../preview/transport";
import type { Shell } from "../shell";
import { person } from "./user";
import { createClientSettings } from "../settings/client";
import { createEngineSettings } from "../settings/engine";
import { SectionContent } from "../settings/SectionContent";
import { proxiesSection } from "../settings/proxy/section";

export const NOW = 1_800_000_000;
export const flush = () => vi.advanceTimersByTimeAsync(0);

export const SYSTEM_LINE = "Bitwire doesn't use this computer's proxy settings yet, so downloads connect directly.";
export const APPLY_LINE = "Changes apply to new connections at once, including those of downloads already running.";
export const UPDATES_LINE = "Update checks use this computer's proxy settings, not these, for now.";
export const PENDING_LINE = "Enter the proxy's host and port to use it.";
export const UNSET_LINE = "Downloads can't connect until both a host and a port are set. Bitwire won't connect directly instead.";
export const HOST_PROBLEM = "Enter a host name or address, such as proxy.example.com.";
export const PORT_PROBLEM = "Enter a port from 1 to 65535.";
export const PORT_BLOCKED = "That port can't be used for a proxy. Enter another port.";
export const POLICY_NOTE = "Set by your organization's policy.";

export async function open(scenario: ScenarioName = "proxies") {
  const engine = new FakeEngine(SCENARIOS[scenario], NOW);
  const transport = new FakeTransport(engine, { kind: "up" });
  await transport.connect();
  const api = new EngineApi(transport);
  const [isConnected, setConnected] = createSignal(true);
  const settings = createRoot(() => createEngineSettings(api, transport, isConnected));
  const client = createRoot(() => createClientSettings({ storage: localStorage, announce: () => undefined }));
  const connection = { isConnected: () => true } as unknown as EngineConnection;
  await flush();
  const show = async () => {
    render(() => <SectionContent api={api} engine={settings} client={client} shell={{} as Shell} connection={connection} dataDir={undefined} section={proxiesSection()} />);
    await flush();
  };
  await show();
  const patches: SettingsPatchParams[] = [];
  const patch = engine.settingsPatch.bind(engine);
  vi.spyOn(engine, "settingsPatch").mockImplementation((params = {}) => (patches.push(params), patch(params)));
  const reconnect = async () => {
    setConnected(false);
    setConnected(true);
    await flush();
  };
  /** The person goes to another section and comes back: the section is built again, the window stays. */
  const remount = async () => {
    cleanup();
    await show();
  };
  return {
    remount,
    user: person(),
    engine,
    patches,
    reconnect,
    stores: { engine: settings, client },
  };
}

export const typeSelect = () => screen.getByRole("button", { name: /^Type/ }) as HTMLButtonElement;
export const radio = (name: string) => screen.getByRole("radio", { name }) as HTMLInputElement;
export const field = (name: string) => screen.getByLabelText(name) as HTMLInputElement;
export const has = (name: string) => screen.queryByLabelText(name) !== null;
export const describedText = (element: HTMLElement) =>
  (element.getAttribute("aria-describedby") ?? "")
    .split(" ")
    .filter((id) => id !== "")
    .map((id) => document.getElementById(id)?.textContent);

export async function type(user: ReturnType<typeof person>, name: string, text: string) {
  await user.clear(field(name));
  if (text !== "") {
    await user.type(field(name), text);
  }
  await user.keyboard("{Enter}");
  await flush();
}

/** Holds every settings change the window sends until the test releases it. */
export function holdPatches(engine: FakeEngine) {
  const passThrough = vi.mocked(engine.settingsPatch).getMockImplementation();
  if (passThrough === undefined) {
    throw new Error("holdPatches needs the engine opened by `open`");
  }
  const sent: SettingsPatchParams[] = [];
  const waiting: Array<{
    run: () => Promise<unknown>;
    fail: (error: Error) => void;
  }> = [];
  vi.spyOn(engine, "settingsPatch").mockImplementation(
    (params = {}) =>
      new Promise((resolve, reject) => {
        sent.push(params);
        waiting.push({
          run: () => passThrough(params).then(resolve, reject),
          fail: reject,
        });
      }),
  );
  return {
    sent,
    /** The engine answers the `nth` change as it would have. */
    release: async (nth: number) => {
      await waiting[nth]?.run();
      await flush();
    },
    /** The engine refuses the `nth` change with `error`. */
    refuse: async (nth: number, error: Error) => {
      waiting[nth]?.fail(error);
      await flush();
    },
  };
}
