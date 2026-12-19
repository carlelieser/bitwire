// The sections of the settings window and the settings in each, which the
// search field filters.

export type SectionId = "general" | "appearance" | "downloads" | "connections" | "advanced";

export interface Section {
  id: SectionId;
  label: string;
  /** Setting labels by id, in order. */
  settings: Record<string, string>;
}

export const SECTIONS: readonly Section[] = [
  { id: "general", label: "General", settings: { folder: "Download folder" } },
  { id: "appearance", label: "Appearance", settings: { theme: "Theme", density: "Density" } },
  { id: "downloads", label: "Downloads", settings: { clear: "Clear completed" } },
  {
    id: "connections",
    label: "Connections",
    settings: { perJob: "Per download", minSegment: "Smallest segment", maxAttempts: "Retries per source" },
  },
  {
    id: "advanced",
    label: "Advanced",
    settings: { preallocate: "Reserve disk space up front", restart: "Restart engine", dataFolder: "Data folder", resetAll: "Reset all settings" },
  },
];

/** The sections with a match, each with only its matching settings; a section's own name matches all of it. */
export function search(query: string): Section[] {
  const wanted = query.trim().toLocaleLowerCase();
  const matches = (text: string) => text.toLocaleLowerCase().includes(wanted);
  return SECTIONS.flatMap((section) => {
    const settings = matches(section.label) ? section.settings : Object.fromEntries(Object.entries(section.settings).filter(([, label]) => matches(label)));
    return Object.keys(settings).length === 0 ? [] : [{ ...section, settings }];
  });
}
