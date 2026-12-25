// What the address asks the preview to show, and the storage that goes with it.

import { availableLocales } from "../i18n";
import { DENSITIES, THEMES, type ClientSettings } from "../settings/client";
import { SCENARIO_NAMES, type ScenarioName } from "./scenario";

export type PreviewWindow = "main" | "settings" | "add" | "limit";

export interface PreviewQuery {
  /** `undefined` shows the list of scenarios and windows. */
  window: PreviewWindow | undefined;
  scenario: ScenarioName;
  theme: ClientSettings["theme"];
  density: ClientSettings["density"];
  /** A sidebar view key such as `state:waiting`; absent keeps All. */
  view: string | undefined;
  /** Opens the add dialog once the window is up. */
  isAddOpen: boolean;
  /** Starts with *Skip the add dialog* on. */
  isSkippingAdd: boolean;
  /** What the standalone add window starts with. */
  text: string;
  /** Files on another host a start was given, by name, for the main window's toasts. */
  refused: readonly string[];
  /** Lists with no link a start was given, by name, for the main window's toasts. */
  empty: readonly string[];
  /** Lists whose every link is on another host, by name, for the main window's toasts. */
  elsewhere: readonly string[];
  /** For each start, how many files had a path that isn't valid text, for the main window's toasts. */
  notUnicode: readonly number[];
  /** Every pick answers that the chosen path isn't valid text. */
  isPickNotUnicode: boolean;
  /** The text's language: en-US, or a test locale. */
  locale: string;
}

function choice<Value extends string>(params: URLSearchParams, name: string, allowed: readonly Value[], fallback: Value): Value {
  const given = params.get(name);
  if (given === null) {
    return fallback;
  }
  const found = allowed.find((candidate) => candidate === given);
  if (found === undefined) {
    throw new Error(`Preview: ?${name}=${given} is not one of ${allowed.join(", ")}`);
  }
  return found;
}

export function parseQuery(search: string): PreviewQuery {
  const params = new URLSearchParams(search);
  const given = params.get("window");
  return {
    window: given === null ? undefined : choice<PreviewWindow>(params, "window", ["main", "settings", "add", "limit"], "main"),
    scenario: choice(params, "scenario", SCENARIO_NAMES, "all"),
    theme: choice(params, "theme", THEMES, "light"),
    density: choice(params, "density", DENSITIES, "comfortable"),
    view: params.get("view") ?? undefined,
    isAddOpen: params.get("add") === "1",
    isSkippingAdd: params.get("skip") === "1",
    text: params.get("text") ?? "",
    refused: params.getAll("refused"),
    empty: params.getAll("empty"),
    elsewhere: params.getAll("elsewhere"),
    notUnicode: params.getAll("not-unicode").map(Number).filter((count) => Number.isInteger(count) && count > 0),
    isPickNotUnicode: params.get("pick") === "not-unicode",
    locale: choice(params, "locale", availableLocales(), "en-US"),
  };
}

/** Starts from empty storage so a link always shows the same thing. */
export function seedStorage(storage: Pick<Storage, "clear" | "setItem">, query: PreviewQuery): void {
  storage.clear();
  storage.setItem("client-settings", JSON.stringify({ theme: query.theme, density: query.density, skipAddDialog: query.isSkippingAdd }));
  if (query.view !== undefined) {
    storage.setItem("sidebar-view", query.view);
  }
}

/** The address of a preview page, carrying the choices that stay the same across windows. */
export function previewHref(query: PreviewQuery, window: PreviewWindow): string {
  const params = new URLSearchParams({ window, scenario: query.scenario, theme: query.theme, density: query.density, locale: query.locale });
  return `?${params.toString()}`;
}
