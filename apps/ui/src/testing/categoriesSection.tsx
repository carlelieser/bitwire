// The Settings window's Categories section over the fake engine, beside a
// live category list the way the sidebar, the filter, and the add dialog read it.

import { render, screen } from "@solidjs/testing-library";
import { createRoot, For } from "solid-js";
import { vi } from "vitest";

import { useCategories } from "../categories/context";
import { EngineApi } from "../engine/rpc.gen";
import { FakeEngine } from "../preview/engine";
import { type Scenario, type ScenarioName, SCENARIOS } from "../preview/scenario";
import { FakeTransport } from "../preview/transport";
import { SECTIONS } from "../settings/catalog";
import { createClientSettings } from "../settings/client";
import { RestoreDefaults } from "../settings/RestoreDefaults";
import { CategoriesRows } from "../settings/categories/CategoriesSection";
import { createEngineSettings } from "../settings/engine";
import { EngineSwitchSetting } from "../settings/EngineFields";
import { LiveCategoriesWindow } from "./liveCategories";
import { person } from "./user";

const NOW = 1_800_000_000;

/** Lets the fake engine's answers reach the screen. */
export const flush = () => vi.advanceTimersByTimeAsync(0);

function LiveNames() {
  const categories = useCategories();
  return (
    <>
      <p>{categories().isSorting ? "Sorting into folders" : "Not sorting"}</p>
      <ul aria-label="Live categories">
        <For each={categories().items}>{(item) => <li>{item.name}</li>}</For>
      </ul>
    </>
  );
}

export async function openCategories(scenario: ScenarioName | Scenario = "category-settings") {
  const engine = new FakeEngine(typeof scenario === "string" ? SCENARIOS[scenario] : scenario, NOW);
  const transport = new FakeTransport(engine, { kind: "up" });
  await transport.connect();
  const api = new EngineApi(transport);
  const settings = createRoot(() => createEngineSettings(api, transport, () => true));
  const section = SECTIONS.find((candidate) => candidate.id === "categories");
  if (section === undefined) {
    throw new Error("The settings catalog has no Categories section.");
  }
  const client = createRoot(() => createClientSettings({ storage: localStorage, announce: () => undefined }));
  const chooseFolder = vi.fn(async (_current: string): Promise<string | null> => null);
  await flush();
  render(() => (
    <LiveCategoriesWindow api={api} transport={transport}>
      <EngineSwitchSetting engine={settings} setting="storage.sort_by_category" label="Sort into category folders" />
      <CategoriesRows engine={settings} api={api} section={section} chooseFolder={chooseFolder} />
      <RestoreDefaults engine={settings} client={client} section={section} />
      <LiveNames />
    </LiveCategoriesWindow>
  ));
  await flush();
  return { user: person(), engine, settings, chooseFolder };
}

/** The names the section lists in a list, in order. */
export function listed(label: "Built-in categories" | "Your categories"): string[] {
  return [...screen.getByRole("list", { name: label }).querySelectorAll(".category-name")].map((name) => name.textContent ?? "");
}

/** The names the rest of the window reads from the shared list. */
export function live(): string[] {
  return [...screen.getByRole("list", { name: "Live categories" }).querySelectorAll("li")].map((name) => name.textContent ?? "");
}

/** Whether the sheet that adds or edits a category is on screen. */
export function isSheetOpen(): boolean {
  return document.querySelector(".category-form") !== null;
}
