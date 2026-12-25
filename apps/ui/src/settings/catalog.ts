import { message } from "../i18n";
import { proxiesSection } from "./proxy/section";

export type SectionId = "general" | "appearance" | "notifications" | "downloads" | "connections" | "limits" | "proxies" | "categories" | "plugins" | "advanced";

export function parseSection(name: string | null): SectionId | undefined {
  return allSections().find((section) => section.id === name)?.id;
}

export function labelOf(section: SectionId, setting: string): string {
  const label = allSections().find((candidate) => candidate.id === section)?.settings[setting];
  if (label === undefined) {
    throw new Error(`labelOf: settings section ${section} has no setting ${setting}`);
  }
  return label;
}

export interface Section {
  id: SectionId;
  label: string;
  settings: Record<string, string>;
}

/** Sections whose labels are written here; `sectionsFor` adds the ones built from the string catalogue (Proxies). */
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

const MAC_ONLY: ReadonlySet<string> = new Set(["showSpeed", "alwaysInDock"]);

/** Read when asked for, as the window's language is set before the first render. */
function withRunSetup(section: Section): Section {
  return section.id === "general" ? { ...section, settings: { ...section.settings, runSetup: message("settings-run-setup-again") } } : section;
}

/** Proxies' labels are read when asked for, as the window's language is set before the first render. */
function withProxies(sections: readonly Section[]): Section[] {
  const at = sections.findIndex((section) => section.id === "limits") + 1;
  return [...sections.slice(0, at), proxiesSection(), ...sections.slice(at)];
}

function allSections(): readonly Section[] {
  return sectionsFor("macOS", true, true);
}

export function sectionsFor(platform: string, hasPlugins = false, canRunSetup = false): readonly Section[] {
  const sections = hasPlugins ? SECTIONS : SECTIONS.filter((section) => section.id !== "plugins");
  const here = /mac/i.test(platform) ? sections : sections.map((section) => ({ ...section, settings: Object.fromEntries(Object.entries(section.settings).filter(([id]) => !MAC_ONLY.has(id))) }));
  return withProxies(canRunSetup ? here.map(withRunSetup) : here);
}

/** "Proxies" as "proxy", so a search for the singular finds the section. */
function singular(label: string): string {
  return label.replace(/ies$/i, "y").replace(/s$/i, "");
}

export function search(sections: readonly Section[], query: string): Section[] {
  const wanted = query.trim().toLocaleLowerCase();
  const matches = (text: string) => text.toLocaleLowerCase().includes(wanted);
  const isNamed = (label: string) => matches(label) || matches(singular(label));
  return sections.flatMap((section) => {
    const settings = isNamed(section.label) ? section.settings : Object.fromEntries(Object.entries(section.settings).filter(([, label]) => matches(label)));
    return Object.keys(settings).length === 0 ? [] : [{ ...section, settings }];
  });
}
