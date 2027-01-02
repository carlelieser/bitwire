import type { JobPreviewNamesParams, RowPreview, PreviewInput } from "../engine/rpc.gen";
import { type Words, message, sentence } from "../i18n";
import { type Entry, isOverwritten, toAdd } from "./model";

export interface Choices {
  entries: readonly Entry[];
  /** The typed folder; blank leaves the queue's and the category's to decide. */
  folder: string;
  queue?: string | undefined;
}

export function previewInput(entry: Entry): PreviewInput {
  const name = (entry.name ?? "").trim();
  const probe = entry.status.kind === "ready" ? entry.status.probe : undefined;
  const suggested = probe?.suggestedName;
  return {
    input: entry.input,
    ...(name === "" ? {} : { name }),
    ...(name === "" && suggested !== undefined ? { suggestedName: suggested } : {}),
    ...(probe?.mime === undefined ? {} : { mime: probe.mime }),
    ...(entry.category === undefined ? {} : { category: entry.category }),
    ...(isOverwritten(entry) ? { conflict: "overwrite" as const } : {}),
  };
}

/** The most rows one `job.previewNames` takes (ARCHITECTURE §9.2). */
export const MAX_PREVIEW_ROWS = 500;

/** The question split into pages of at most `MAX_PREVIEW_ROWS` rows, in order; each page is asked separately. */
export function previewQuestion(choices: Choices, isFolderValid: boolean): JobPreviewNamesParams[] | undefined {
  const rows = toAdd(choices.entries);
  if (rows.length === 0 || !isFolderValid) {
    return undefined;
  }
  const folder = choices.folder.trim();
  const options = { ...(folder === "" ? {} : { directory: folder }), ...(choices.queue === undefined ? {} : { queue: choices.queue }) };
  const pages: JobPreviewNamesParams[] = [];
  for (let start = 0; start < rows.length; start += MAX_PREVIEW_ROWS) {
    pages.push({ inputs: rows.slice(start, start + MAX_PREVIEW_ROWS).map(previewInput), options });
  }
  return pages;
}

export interface ClashLine {
  text: Words;
  severity: "info" | "warning";
}

const LINES: Readonly<Record<RowPreview["kind"], (preview: RowPreview) => ClashLine | undefined>> = {
  save_as: (preview) => (preview.kind === "save_as" && preview.numbered ? { text: sentence("add-clash-save-as", { name: preview.name }), severity: "info" } : undefined),
  replace: (preview) => (preview.kind === "replace" ? { text: sentence("add-clash-replace", { name: preview.name }), severity: "info" } : undefined),
  left_out: () => ({ text: message("add-clash-left-out"), severity: "warning" }),
  will_fail: () => ({ text: message("add-clash-will-fail"), severity: "warning" }),
  folder_in_the_way: () => ({ text: message("add-clash-folder-in-the-way"), severity: "warning" }),
  unnamed: () => undefined,
  invalid_name: () => undefined,
  // The row's status says it: "Path too long".
  refused: () => undefined,
};

export function clashLine(preview: RowPreview | undefined): ClashLine | undefined {
  return preview === undefined ? undefined : LINES[preview.kind](preview);
}

/** Overwrite's own words would say the opposite of the row's line here, so they give way to it. */
export function isReplaceRuledOut(preview: RowPreview | undefined): boolean {
  return (preview?.kind === "save_as" && preview.numbered) || preview?.kind === "folder_in_the_way";
}
