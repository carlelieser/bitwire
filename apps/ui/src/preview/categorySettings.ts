import type { SettingsView } from "../engine/rpc.gen";
import { ANIME } from "./categoryFieldJobs";
import { AUDIOBOOKS, FONTS, withFonts } from "./categoryJobs";

const STORED = { layer: "stored" } as const;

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

/** Restoring the built-in list would repeat the person's own Audio name, so the policy locks the person's list. */
export function withLockedUserCategories(): SettingsView {
  const settings = withCategorySettings();
  return { ...settings, sources: { ...settings.sources, "categories.user": { layer: "policy", origin: "/etc/bitwire/policy.toml" } } };
}

/** The engine checks every folder of a list it is given, so an unmounted Anime folder refuses every change to the person's list. */
export function withUnmountedFolder(): SettingsView {
  const settings = withCategorySettings();
  const user = settings["categories.user"].map((category) => (category.id === ANIME.id ? { ...category, folder: "/Volumes/missing-drive/Anime" } : category));
  return { ...settings, "categories.user": user };
}
