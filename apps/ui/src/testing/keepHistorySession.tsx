// Opens Settings on Downloads over the fake engine, and what the Keep history tests do there.

import { render, screen } from "@solidjs/testing-library";
import { createRoot } from "solid-js";
import { vi } from "vitest";

import { EngineApi } from "../engine/rpc.gen";
import type { EngineConnection } from "../engine/session";
import { FakeEngine } from "../preview/engine";
import { type ScenarioName, SCENARIOS } from "../preview/scenario";
import { FakeTransport } from "../preview/transport";
import type { Shell } from "../shell";
import { ManualScheduler } from "./manualScheduler";
import { person } from "./user";
import { SECTIONS } from "../settings/catalog";
import { createClientSettings } from "../settings/client";
import { createEngineSettings } from "../settings/engine";
import { SectionContent } from "../settings/SectionContent";

const NOW = 1_800_000_000;
const LABEL = "Keep history";
let scheduler = new ManualScheduler();

/** Lets pending promises and the timers due now run, the section's own delayed work included. */
export async function flush(): Promise<void> {
  await vi.advanceTimersByTimeAsync(0);
  scheduler.advance(0);
  await vi.advanceTimersByTimeAsync(0);
}

export async function open(scenario: ScenarioName) {
  scheduler = new ManualScheduler();
  const engine = new FakeEngine(SCENARIOS[scenario], NOW);
  const transport = new FakeTransport(engine, { kind: "up" });
  await transport.connect();
  const api = new EngineApi(transport);
  const settings = createRoot(() => createEngineSettings(api, transport, () => true));
  const client = createRoot(() => createClientSettings({ storage: localStorage, announce: () => undefined }));
  const section = SECTIONS.find((candidate) => candidate.id === "downloads");
  if (section === undefined) {
    throw new Error("The settings catalog has no Downloads section.");
  }
  const connection = { isConnected: () => true } as unknown as EngineConnection;
  await flush();
  render(() => <SectionContent api={api} engine={settings} client={client} shell={{} as Shell} connection={connection} dataDir={undefined} section={section} scheduler={scheduler} />);
  await flush();
  return { user: person(), engine, scheduler, patch: vi.spyOn(engine, "settingsPatch"), count: vi.spyOn(engine, "historyCountExpired") };
}

export const trigger = () => screen.getByRole("button", { name: new RegExp(`^${LABEL}`) });
export const field = (name: "Days to keep" | "Downloads to keep") => screen.getByRole("spinbutton", { name }) as HTMLInputElement;
export const asked = () => screen.queryByRole("alertdialog");
export const kept = async (engine: FakeEngine) => (await engine.settingsGet())["history.retention"];

export type Session = Awaited<ReturnType<typeof open>>;

export async function pick(session: Session, choice: "Forever" | "Days…" | "Items…") {
  await session.user.click(trigger());
  await session.user.click(screen.getByRole("option", { name: choice }));
  await flush();
}

export async function enter(session: Session, name: "Days to keep" | "Downloads to keep", text: string) {
  await session.user.clear(field(name));
  await session.user.type(field(name), `${text}{Enter}`);
  await flush();
}
