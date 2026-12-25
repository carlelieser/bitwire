// The sections of the settings window and the settings in each, which the
// search field filters.

import { message } from "../i18n";
import { proxiesSection } from "./proxy/section";

export type SectionId = "general" | "appearance" | "notifications" | "downloads" | "connections" | "limits" | "proxies" | "categories" | "plugins" | "advanced";

/** The section a name stands for, or `undefined` when it names none. */
export function parseSection(name: string | null): SectionId | undefined {
  return SECTION_IDS.find((id) => id === name);
}

/** The label Settings gives a setting, so a place that shows the same setting uses the same words. */
export function labelOf(section: SectionId, setting: string): string {
  const label = SECTIONS.find((candidate) => candidate.id === section)?.settings[setting];
  if (label === undefined) {
    throw new Error(`labelOf: settings section ${section} has no setting ${setting}`);
  }
  return label;
}

/** Every section's id, those built from the string catalogue included. */
const SECTION_IDS: readonly SectionId[] = ["general", "appearance", "notifications", "downloads", "connections", "limits", "proxies", "categories", "plugins", "advanced"];

export interface Section {
  id: SectionId;
  label: string;
  /** Setting labels by id, in order. */
  settings: Record<string, string>;
}

/**
 * The sections, in the order of FEATURES F-5.1 "Settings": General, Appearance,
 * Notifications, Downloads, Connections, Limits, Proxies, Browser integration,
 * Categories, Privacy, Plugins, Remote access, Advanced. This array is the one
 * place that order lives; a section not built yet slots in where that list puts it.
 */
export const SECTIONS: readonly Section[] = [
  {
    id: "general",
    label: "General",
    settings: {
      folder: "Download folder",
      sortByCategory: "Sort into category folders",
      skipAddDialog: "Skip the add dialog",
      clipboard: "Clipboard monitor",
      updateCheck: "Check for updates automatically",
      updateChannel: "Update channel",
      updateNow: "Updates",
      showSpeed: "Show speed in menu bar",
      alwaysInDock: "Always show in Dock",
    },
  },
  { id: "appearance", label: "Appearance", settings: { theme: "Theme", density: "Density" } },
  {
    id: "notifications",
    label: "Notifications",
    settings: {
      finished: "Download finished",
      failed: "Download failed",
      added: "Added while the window is hidden",
      clipboard: "Clipboard link detected",
      system: "Open system notification settings",
    },
  },
  { id: "downloads", label: "Downloads", settings: { conflict: "When a file already exists", publishedChecksums: "Look for published checksums", history: "Keep history", clear: "Clear completed" } },
  {
    id: "connections",
    label: "Connections",
    settings: {
      perJob: "Per download",
      perHost: "Per server",
      total: "Total",
      minSegment: "Smallest segment",
      readTimeout: "Silent server timeout",
      stallAfter: "Show stalled after",
      maxAttempts: "Retries per source",
      maxAfter: "Longest requested wait",
    },
  },
  { id: "limits", label: "Limits", settings: { download: "Limit download speed", presets: "Presets" } },
  { id: "categories", label: "Categories", settings: { builtin: "Built-in categories", user: "Your categories" } },
  { id: "plugins", label: "Plugins", settings: { installed: "Installed plugins" } },
  {
    id: "advanced",
    label: "Advanced",
    settings: {
      preallocate: "Reserve disk space up front",
      onRemoteChange: "If the server's file changes",
      insecureHosts: "Skip certificate checks for",
      idleExit: "Stop engine when idle",
      restart: "Restart engine",
      dataFolder: "Data folder",
      resetAll: "Reset all settings",
    },
  },
];

/** Settings for macOS's menu bar and Dock, which other systems lack. */
const MAC_ONLY: ReadonlySet<string> = new Set(["showSpeed", "alwaysInDock"]);

/** General's last row, which only a shell that can run the welcome flow again has; read when it is asked for, as the window's language is set before the first render. */
function withRunSetup(section: Section): Section {
  return section.id === "general" ? { ...section, settings: { ...section.settings, runSetup: message("settings-run-setup-again") } } : section;
}

/** The sections with Proxies after Limits, where FEATURES F-5.1 puts it; its labels are read when it is asked for. */
function withProxies(sections: readonly Section[]): Section[] {
  const at = sections.findIndex((section) => section.id === "limits") + 1;
  return [...sections.slice(0, at), proxiesSection(), ...sections.slice(at)];
}

/** The sections and settings this system has; Plugins only with an engine that has plugins, Run setup again only where the shell can run the flow again. */
export function sectionsFor(platform: string, hasPlugins = false, canRunSetup = false): readonly Section[] {
  const sections = hasPlugins ? SECTIONS : SECTIONS.filter((section) => section.id !== "plugins");
  const here = /mac/i.test(platform) ? sections : sections.map((section) => ({ ...section, settings: Object.fromEntries(Object.entries(section.settings).filter(([id]) => !MAC_ONLY.has(id))) }));
  return withProxies(canRunSetup ? here.map(withRunSetup) : here);
}

/** The sections with a match, each with only its matching settings; a section's own name matches all of it. */
export function search(sections: readonly Section[], query: string): Section[] {
  const wanted = query.trim().toLocaleLowerCase();
  const matches = (text: string) => text.toLocaleLowerCase().includes(wanted);
  return sections.flatMap((section) => {
    const settings = matches(section.label) ? section.settings : Object.fromEntries(Object.entries(section.settings).filter(([, label]) => matches(label)));
    return Object.keys(settings).length === 0 ? [] : [{ ...section, settings }];
  });
}
