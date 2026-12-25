// Stored on this device and applied without the engine.

import { createSignal } from "solid-js";

export const THEMES = ["system", "light", "dark"] as const;
export const DENSITIES = ["comfortable", "compact"] as const;

export interface ClientSettings {
  theme: (typeof THEMES)[number];
  density: (typeof DENSITIES)[number];
  /** Adds the total speed beside the menu bar icon; macOS only. */
  showSpeed: boolean;
  /** Keeps the Dock icon while the main window is closed; macOS only. */
  alwaysInDock: boolean;
  /** A single new link from a paste or a drop is added with the usual defaults. */
  skipAddDialog: boolean;
  /** An OS notification for each event while the window is hidden or unfocused. */
  notifyFinished: boolean;
  notifyFailed: boolean;
  notifyAdded: boolean;
  notifyClipboard: boolean;
}

export const DEFAULTS: ClientSettings = { theme: "system", density: "comfortable", showSpeed: false, alwaysInDock: false, skipAddDialog: false, notifyFinished: true, notifyFailed: true, notifyAdded: true, notifyClipboard: true };

/** Keep in step with the tokens `row-comfortable` and `row-compact`. */
export const ROW_HEIGHTS: Record<ClientSettings["density"], number> = { comfortable: 36, compact: 28 };

const KEY = "client-settings";

export function parseClientSettings(text: string | null): ClientSettings {
  let stored: Partial<Record<keyof ClientSettings, unknown>> = {};
  try {
    const value: unknown = JSON.parse(text ?? "{}");
    stored = typeof value === "object" && value !== null ? value : {};
  } catch {
    return DEFAULTS;
  }
  return {
    theme: THEMES.find((theme) => theme === stored.theme) ?? DEFAULTS.theme,
    density: DENSITIES.find((density) => density === stored.density) ?? DEFAULTS.density,
    showSpeed: stored.showSpeed === true,
    alwaysInDock: stored.alwaysInDock === true,
    skipAddDialog: stored.skipAddDialog === true,
    notifyFinished: stored.notifyFinished !== false,
    notifyFailed: stored.notifyFailed !== false,
    notifyAdded: stored.notifyAdded !== false,
    notifyClipboard: stored.notifyClipboard !== false,
  };
}

export interface ClientSettingsDeps {
  storage: Pick<Storage, "getItem" | "setItem">;
  announce: () => void;
}

export function createClientSettings(deps: ClientSettingsDeps) {
  const read = () => parseClientSettings(deps.storage.getItem(KEY));
  const [settings, setSettings] = createSignal(read());
  const patch = (changes: Partial<ClientSettings>) => {
    setSettings({ ...settings(), ...changes });
    deps.storage.setItem(KEY, JSON.stringify(settings()));
    deps.announce();
  };
  return {
    settings,
    patch,
    reset: (keys?: readonly (keyof ClientSettings)[]) => patch(keys === undefined ? DEFAULTS : pick(DEFAULTS, keys)),
    reload: () => setSettings(read()),
  };
}

function pick(settings: ClientSettings, keys: readonly (keyof ClientSettings)[]): Partial<ClientSettings> {
  return Object.fromEntries(keys.map((key) => [key, settings[key]]));
}

export type ClientSettingsStore = ReturnType<typeof createClientSettings>;

export function applyTo(dataset: DOMStringMap, settings: ClientSettings): void {
  if (settings.theme === "system") {
    delete dataset.theme;
  } else {
    dataset.theme = settings.theme;
  }
  dataset.density = settings.density;
}
