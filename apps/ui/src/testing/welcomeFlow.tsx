// The welcome flow over the fake engine, for DOM tests of its frame.

import { render, screen } from "@solidjs/testing-library";
import { createRoot } from "solid-js";
import { onTestFinished, vi } from "vitest";

import type { Connection } from "../engine/connection";
import { EngineApi, type SettingsView } from "../engine/rpc.gen";
import { FakeEngine } from "../preview/engine";
import { type Scenario, SCENARIOS } from "../preview/scenario";
import { createFakeShell } from "../preview/shell";
import { FakeTransport } from "../preview/transport";
import { createEngineSettings } from "../settings/engine";
import type { WelcomeStepSpec } from "../welcome/step";
import { BUILT_STEPS } from "../welcome/steps";
import { WelcomeFlow } from "../welcome/WelcomeFlow";
import { person, settleReads } from "./user";

const CHANNEL = { postMessage: () => undefined, addEventListener: () => undefined, removeEventListener: () => undefined };
const CONNECTED = { kind: "connected", info: { engine: "test", apiVersion: 1, dataDir: "/data", methods: [] } } as unknown as Connection;

export const DEFAULT_FOLDER = "/Users/preview/Downloads";
export const CHOSEN = "/Users/preview/Downloads/Chosen";

/** Opens the flow over `scenario`'s engine; `engine` and the callbacks are what the tests look at. */
export async function openFlow(steps: readonly WelcomeStepSpec[] = BUILT_STEPS, scenario: Scenario = SCENARIOS.welcome) {
  const engine = new FakeEngine(scenario, 1_800_000_000);
  const transport = new FakeTransport(engine, scenario.connection);
  await transport.connect();
  const { settings, dispose } = createRoot((dispose) => ({ dispose, settings: createEngineSettings(new EngineApi(transport), transport, () => true) }));
  onTestFinished(dispose);
  await settleReads();
  const { shell } = createFakeShell({ desktop: scenario.desktop, leftOver: null, channel: CHANNEL, addText: "", updateResult: scenario.updateResult, openSettings: () => undefined }, []);
  const callbacks = { onFinish: vi.fn(), onEnding: vi.fn(), onLeave: vi.fn() };
  const isMarkFixed = () => settings.fixedBy("welcome.version") !== undefined;
  render(() => <WelcomeFlow steps={steps} engine={settings} shell={shell} connection={CONNECTED} onRestartEngine={() => undefined} isMarkFixed={isMarkFixed} {...callbacks} />);
  const patch = vi.spyOn(engine, "settingsPatch");
  const press = async (name: string) => {
    await person().click(screen.getByRole("button", { name }));
    await settleReads();
  };
  const read = async (): Promise<SettingsView> => engine.settingsGet();
  return { engine, press, read, patch, ...callbacks };
}

/** Every setting's value but the mark. */
export function valuesOtherThanMark(view: SettingsView): Record<string, unknown> {
  return Object.fromEntries(Object.entries(view).filter(([key]) => key !== "welcome.version" && key !== "sources"));
}

export const chooseFolder = () => person().click(screen.getByRole("button", { name: "Choose…" }));
