// The fake engine's bound on a job's folder (ARCHITECTURE §9.2, P-40): a
// category folder past it leaves the job in the folder it has, saying why,
// and a folder given past it once the name is in it refuses the row.

import type { EngineError } from "../engine/errors";
import type { FolderKept, RpcError } from "../engine/rpc.gen";
import { refused } from "./refusals";

/** `MAX_DIRECTORY_BYTES` in bw-core's `text_bounds`. */
export const MAX_DIRECTORY_BYTES = 32 * 1024;

const bytesOf = (text: string) => new TextEncoder().encode(text).length;

/** Where sorting puts a job: its category's folder, or none (the download folder) and why when that folder is too long. */
export interface Placed {
  folder?: string | undefined;
  folderKept?: FolderKept;
}

/** The category folder sorting would choose, unless it is past the bound: then `fallback`, the folder the job has without it. */
export function sortedOrKept(folder: string | undefined, category: string, fallback?: string): Placed {
  return folder !== undefined && bytesOf(folder) > MAX_DIRECTORY_BYTES ? { folder: fallback, folderKept: { reason: "tooLong", category } } : { folder };
}

/** The refusal of a row whose given folder, with its name in it, is past the bound: at the shared folder when that alone is, else at the row. */
export function pathRefusal(given: string | undefined, name: string, index: number): EngineError | undefined {
  if (given === undefined || bytesOf(`${given}/${name}`) <= MAX_DIRECTORY_BYTES) {
    return undefined;
  }
  const isFolderAlone = bytesOf(given) > MAX_DIRECTORY_BYTES;
  const bytes = isFolderAlone ? bytesOf(given) : bytesOf(`${given}/${name}`);
  const path = isFolderAlone ? "options.directory" : `inputs[${index}]`;
  return refused({ kind: "invalid_input", field: "directory", path, size: { bytes, maxBytes: MAX_DIRECTORY_BYTES } }, `directory is ${bytes} bytes, more than ${MAX_DIRECTORY_BYTES}`);
}

/** A refusal as a preview row carries it. */
export function rpcErrorOf(error: EngineError): RpcError {
  return { code: error.code, message: error.message, ...(error.data === undefined ? {} : { data: error.data }) };
}
