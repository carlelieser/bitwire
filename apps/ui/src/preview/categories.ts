// The engine's built-in categories, and how the fake engine sorts a job by its name.

import type { AddEntry, CategorySetting, JobView } from "../engine/rpc.gen";

export const OTHER = "other";

export const BUILTIN_CATEGORIES: CategorySetting[] = [
  {
    id: "documents",
    name: "Documents",
    extensions: ["pdf", "doc", "docx", "odt", "rtf", "txt", "md", "xls", "xlsx", "ods", "csv", "ppt", "pptx", "odp", "epub", "mobi", "pages", "numbers", "key"],
  },
  { id: "archives", name: "Archives", extensions: ["zip", "rar", "7z", "tar", "gz", "tgz", "bz2", "tbz2", "xz", "txz", "zst", "lz", "lzma", "cab"] },
  { id: "audio", name: "Audio", extensions: ["mp3", "m4a", "aac", "flac", "wav", "ogg", "oga", "opus", "wma", "aiff", "aif", "mid", "midi"] },
  { id: "video", name: "Video", extensions: ["mp4", "m4v", "mkv", "webm", "avi", "mov", "wmv", "flv", "mpg", "mpeg", "m2ts", "3gp", "ogv"] },
  { id: "images", name: "Images", extensions: ["jpg", "jpeg", "png", "gif", "webp", "bmp", "tif", "tiff", "svg", "heic", "heif", "avif", "ico", "psd"] },
  { id: "programs", name: "Programs", extensions: ["exe", "msi", "msix", "appx", "apk", "deb", "rpm", "pkg", "appimage", "flatpak", "snap", "jar"] },
  { id: "disk_images", name: "Disk images", extensions: ["iso", "img", "dmg", "vhd", "vhdx", "vmdk", "qcow2"] },
  { id: OTHER, name: "Other", extensions: [] },
];

/** The first category listing the name's extension, the person's before the built-in ones; the fake has no media types. */
export function categoryOf(name: string, categories: readonly CategorySetting[]): string {
  const dot = name.lastIndexOf(".");
  const extension = dot > 0 ? name.slice(dot + 1).toLowerCase() : "";
  return categories.find((category) => extension !== "" && (category.extensions ?? []).includes(extension))?.id ?? OTHER;
}

/** The entry with its own category, else the shared one. */
export function withCategory(entry: AddEntry, shared: string | undefined): AddEntry {
  const category = entry.category ?? shared;
  return category === undefined ? entry : { ...entry, category };
}

/** A new job's category: the one chosen, else the built-in one its name gives. */
export function categoryFields(chosen: string | undefined, name: string): Pick<JobView, "category" | "isCategoryChosen"> {
  return { category: chosen ?? categoryOf(name, BUILTIN_CATEGORIES), isCategoryChosen: chosen !== undefined };
}

/** `job.update`'s category: one set by hand, or `null` for the one the name gives. */
export function categoryChange(chosen: string | null | undefined, name: string): Partial<Pick<JobView, "category" | "isCategoryChosen">> {
  if (chosen === undefined) {
    return {};
  }
  return categoryFields(chosen ?? undefined, name);
}
