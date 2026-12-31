import { message } from "../i18n";
import { proxiesSection } from "./proxy/section";

export type SectionId = "general" | "appearance" | "notifications" | "downloads" | "connections" | "limits" | "proxies" | "categories" | "plugins" | "advanced";

export function parseSection(name: string | null): SectionId | undefined {
  return allSections().find((section) => section.id === name)?.id;
}

export function labelOf(section: SectionId, setting: string): string {
  const label = allSections().find((candidate) => candidate.id === section)?.settings[setting];
  if (label === undefined) {
    throw new Error(message("settings-label-of-missing", { section, setting }));
  }
  return label;
}

export interface Section {
  id: SectionId;
  label: string;
  settings: Record<string, string>;
}

/** Sections whose labels are written here; `sectionsFor` adds the ones built from the string catalogue (Proxies). */
export function sections(): readonly Section[] {
  return [
  {
    id: "general",
    label: message("settings-section-general"),
    settings: {
      folder: message("settings-setting-download-folder"),
      sortByCategory: message("settings-setting-sort-by-category"),
      skipAddDialog: message("settings-setting-skip-add-dialog"),
      clipboard: message("settings-setting-clipboard"),
      updateCheck: message("settings-setting-update-check"),
      updateChannel: message("settings-setting-update-channel"),
      updateNow: message("settings-setting-updates"),
      showSpeed: message("settings-setting-show-speed"),
      alwaysInDock: message("settings-setting-always-in-dock"),
    },
  },
  { id: "appearance", label: message("settings-section-appearance"), settings: { theme: message("settings-setting-theme"), density: message("settings-setting-density") } },
  {
    id: "notifications",
    label: message("settings-section-notifications"),
    settings: {
      finished: message("settings-setting-notification-finished"),
      failed: message("settings-setting-notification-failed"),
      added: message("settings-setting-notification-added"),
      clipboard: message("settings-setting-notification-clipboard"),
      system: message("settings-setting-notification-system"),
    },
  },
  { id: "downloads", label: message("settings-section-downloads"), settings: { conflict: message("settings-setting-conflict"), publishedChecksums: message("settings-setting-published-checksums"), history: message("settings-setting-history"), clear: message("settings-setting-clear-completed") } },
  {
    id: "connections",
    label: message("settings-section-connections"),
    settings: {
      perJob: message("settings-setting-per-job"),
      perHost: message("settings-setting-per-host"),
      total: message("settings-setting-total"),
      minSegment: message("settings-setting-min-segment"),
      readTimeout: message("settings-setting-read-timeout"),
      stallAfter: message("settings-setting-stall-after"),
      maxAttempts: message("settings-setting-max-attempts"),
      maxAfter: message("settings-setting-max-after"),
    },
  },
  { id: "limits", label: message("settings-section-limits"), settings: { download: message("settings-setting-download-limit"), presets: message("settings-setting-presets") } },
  { id: "categories", label: message("settings-section-categories"), settings: { builtin: message("settings-setting-builtin-categories"), user: message("settings-setting-user-categories") } },
  { id: "plugins", label: message("settings-section-plugins"), settings: { installed: message("settings-setting-installed-plugins") } },
  {
    id: "advanced",
    label: message("settings-section-advanced"),
    settings: {
      preallocate: message("settings-setting-preallocate"),
      onRemoteChange: message("settings-setting-on-remote-change"),
      insecureHosts: message("settings-setting-insecure-hosts"),
      idleExit: message("settings-setting-idle-exit"),
      restart: message("settings-setting-restart"),
      dataFolder: message("settings-setting-data-folder"),
      resetAll: message("settings-setting-reset-all"),
      diagnostics: message("settings-setting-diagnostics"),
      experimental: message("settings-setting-experimental"),
    },
  },
  ];
}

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
  const all = sections();
  const available = hasPlugins ? all : all.filter((section) => section.id !== "plugins");
  const here = /mac/i.test(platform) ? available : available.map((section) => ({ ...section, settings: Object.fromEntries(Object.entries(section.settings).filter(([id]) => !MAC_ONLY.has(id))) }));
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
