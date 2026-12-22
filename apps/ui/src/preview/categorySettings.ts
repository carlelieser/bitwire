// The settings of the Categories section's scenarios.

import type { SettingsView } from "../engine/rpc.gen";
import { ANIME } from "./categoryFieldJobs";
import { AUDIOBOOKS, FONTS, withFonts } from "./categoryJobs";

const STORED = { layer: "stored" } as const;

/** Sorting by category on, the built-in Audio renamed Sounds, and three categories of the person's: Fonts and Audio with downloads in them, and Anime with a folder of its own. */
export function withCategorySettings(): SettingsView {
  const settings = withFonts();
  return {
    ...settings,
    "storage.default_dir": "/Users/preview/Downloads",
    "storage.sort_by_category": true,
    "categories.user": [FONTS, AUDIOBOOKS, ANIME],
    sources: { ...settings.sources, "storage.default_dir": STORED, "storage.sort_by_category": STORED },
  };
}

/** `withCategorySettings` with the built-in list fixed by a variable, the person's by the managed policy, and sorting by a flag. */
export function withLockedCategories(): SettingsView {
  const settings = withCategorySettings();
  const sources = {
    ...settings.sources,
    "categories.builtin": { layer: "environment", origin: "BITWIRE_CATEGORIES_BUILTIN" },
    "categories.user": { layer: "policy", origin: "/etc/bitwire/policy.toml" },
    "storage.sort_by_category": { layer: "flag", origin: "--set" },
  } as const;
  return { ...settings, sources };
}

/** `withCategorySettings` with the person's list fixed by the managed policy, while the built-in Audio is still renamed Sounds and the person's own Audio has its name: restoring the built-in list would repeat it. */
export function withLockedUserCategories(): SettingsView {
  const settings = withCategorySettings();
  return { ...settings, sources: { ...settings.sources, "categories.user": { layer: "policy", origin: "/etc/bitwire/policy.toml" } } };
}

/** `withCategorySettings` with Anime's folder on a drive that is not mounted: the engine refuses every change to the person's list, naming Anime, as it checks each folder of a list it is given. */
export function withUnmountedFolder(): SettingsView {
  const settings = withCategorySettings();
  const user = settings["categories.user"].map((category) => (category.id === ANIME.id ? { ...category, folder: "/Volumes/missing-drive/Anime" } : category));
  return { ...settings, "categories.user": user };
}
