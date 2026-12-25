// One Settings section, with its Restore defaults, over the fake engine.

import { render } from "@solidjs/testing-library";
import { createRoot } from "solid-js";
import { vi } from "vitest";

import { EngineApi } from "../engine/rpc.gen";
import type { EngineConnection } from "../engine/session";
import { FakeEngine } from "../preview/engine";
import { type Scenario, type ScenarioName, SCENARIOS } from "../preview/scenario";
import { FakeTransport } from "../preview/transport";
import type { Shell } from "../shell";
import { type SectionId, SECTIONS } from "../settings/catalog";
import { createClientSettings } from "../settings/client";
import { createEngineSettings } from "../settings/engine";
import { SectionContent } from "../settings/SectionContent";
import { person } from "./user";

const NOW = 1_800_000_000;

/** Lets the fake engine's answers reach the screen. */
export const flush = () => vi.advanceTimersByTimeAsync(0);

/** The section `id` as the Settings window draws it, over `scenario`'s engine. */
export async function openSection(id: SectionId, scenario: ScenarioName | Scenario = "all") {
  const engine = new FakeEngine(typeof scenario === "string" ? SCENARIOS[scenario] : scenario, NOW);
  const transport = new FakeTransport(engine, { kind: "up" });
  await transport.connect();
  const api = new EngineApi(transport);
  const settings = createRoot(() => createEngineSettings(api, transport, () => true));
  const client = createRoot(() => createClientSettings({ storage: localStorage, announce: () => undefined }));
  const section = SECTIONS.find((candidate) => candidate.id === id);
  if (section === undefined) {
    throw new Error(`The settings catalog has no ${id} section.`);
  }
  const connection = { isConnected: () => true, connection: () => ({ kind: "up" }) } as unknown as EngineConnection;
  await flush();
  render(() => <SectionContent api={api} engine={settings} client={client} shell={{} as Shell} connection={connection} dataDir={undefined} section={section} />);
  await flush();
  return { user: person(), engine };
}
