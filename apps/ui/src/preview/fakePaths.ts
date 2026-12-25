import type { EngineError } from "../engine/errors";
import type { FolderKept, RpcError } from "../engine/rpc.gen";
import { refused } from "./refusals";

export const MAX_DIRECTORY_BYTES = 32 * 1024;

const bytesOf = (text: string) => new TextEncoder().encode(text).length;

export interface Placed {
  folder?: string | undefined;
  folderKept?: FolderKept;
}

export function sortedOrKept(folder: string | undefined, category: string, fallback?: string): Placed {
  return folder !== undefined && bytesOf(folder) > MAX_DIRECTORY_BYTES ? { folder: fallback, folderKept: { reason: "tooLong", category } } : { folder };
}

export function pathRefusal(given: string | undefined, name: string, index: number): EngineError | undefined {
  if (given === undefined || bytesOf(`${given}/${name}`) <= MAX_DIRECTORY_BYTES) {
    return undefined;
  }
  const isFolderAlone = bytesOf(given) > MAX_DIRECTORY_BYTES;
  const bytes = isFolderAlone ? bytesOf(given) : bytesOf(`${given}/${name}`);
  const path = isFolderAlone ? "options.directory" : `inputs[${index}]`;
  return refused({ kind: "invalid_input", field: "directory", path, size: { bytes, maxBytes: MAX_DIRECTORY_BYTES } }, `directory is ${bytes} bytes, more than ${MAX_DIRECTORY_BYTES}`);
}

export function rpcErrorOf(error: EngineError): RpcError {
  return { code: error.code, message: error.message, ...(error.data === undefined ? {} : { data: error.data }) };
}
