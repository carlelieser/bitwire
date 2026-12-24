// What the add dialog tells of a row's name before the add (FEATURES §5
// "Add dialog", "Name clash on disk"): the question it asks the engine, and
// the words for each typed answer.

import type { JobPreviewNamesParams, RowPreview, PreviewInput } from "../engine/rpc.gen";
import { type Entry, isOverwritten, toAdd } from "./model";

/** What the dialog's rows and folder choose, which the preview depends on. */
export interface Choices {
  entries: readonly Entry[];
  /** The typed folder; blank leaves the queue's and the category's to decide. */
  folder: string;
  queue?: string | undefined;
}

/** The row as the engine's preview takes it: its typed name, else the one its probe found, the type its probe found, and its own policy when it overwrites, as `job.add` is sent it. */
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

/** The most rows one `job.previewNames` takes (ARCHITECTURE §9.2); rows past them show no line. */
export const MAX_PREVIEW_ROWS = 500;

/** The rows the add would make, in order, up to the most one question takes, and the options they share; none while nothing is to be added or the folder is not a full path. */
export function previewQuestion(choices: Choices, isFolderValid: boolean): JobPreviewNamesParams | undefined {
  const rows = toAdd(choices.entries).slice(0, MAX_PREVIEW_ROWS);
  if (rows.length === 0 || !isFolderValid) {
    return undefined;
  }
  const folder = choices.folder.trim();
  const options = { ...(folder === "" ? {} : { directory: folder }), ...(choices.queue === undefined ? {} : { queue: choices.queue }) };
  return { inputs: rows.map(previewInput), options };
}

/** How serious a line is: a name that changes is news, a download that will not happen is a warning. */
export interface ClashLine {
  text: string;
  severity: "info" | "warning";
}

const LINES: Readonly<Record<RowPreview["kind"], (preview: RowPreview) => ClashLine | undefined>> = {
  save_as: (preview) => (preview.kind === "save_as" && preview.numbered ? { text: `Will save as ${preview.name}`, severity: "info" } : undefined),
  replace: (preview) => (preview.kind === "replace" ? { text: `Will replace ${preview.name}; the old file goes to the Trash`, severity: "info" } : undefined),
  left_out: () => ({ text: "Won't be added: a file has this name", severity: "warning" }),
  will_fail: () => ({ text: "Will stop at once: a file has this name", severity: "warning" }),
  folder_in_the_way: () => ({ text: "Can't replace: a folder has this name", severity: "warning" }),
  unnamed: () => undefined,
  invalid_name: () => undefined,
  // The row's status says it: "Path too long".
  refused: () => undefined,
};

/** The words under a row for what the engine said of its name; nothing when the name stays as it is. */
export function clashLine(preview: RowPreview | undefined): ClashLine | undefined {
  return preview === undefined ? undefined : LINES[preview.kind](preview);
}

/** Whether the engine said the row's own name will not be replaced: it is numbered around another download's, or a folder has it. Overwrite's own words would then say the opposite of the row's line, so they give way to it. */
export function isReplaceRuledOut(preview: RowPreview | undefined): boolean {
  return (preview?.kind === "save_as" && preview.numbered) || preview?.kind === "folder_in_the_way";
}
