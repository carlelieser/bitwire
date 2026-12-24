// A folder the engine refused because it lies inside a torrent job's
// folder (FEATURES §5 "Add dialog", P-36): which Folder field the refusal
// names, and its words, which name the torrent by its job.

import { engineData } from "../engine/errors";
import type { EngineApi } from "../engine/rpc.gen";

const ROW = /^inputs\[(\d+)\]\.directory$/;

/** The refusal's torrent job, and the row whose own folder it is; no row for the dialog's shared folder. */
export interface FolderClaim {
  torrent: string;
  entry?: number;
}

/** Where the refusal of a folder inside a torrent's folder goes; `undefined` for any other refusal. */
export function folderClaimOf(error: unknown): FolderClaim | undefined {
  const data = engineData(error);
  if (data?.kind !== "invalid_input" || data.field !== "directory" || data.jobId === undefined) {
    return undefined;
  }
  const entry = data.path === undefined ? undefined : ROW.exec(data.path)?.[1];
  return entry === undefined ? { torrent: data.jobId } : { torrent: data.jobId, entry: Number(entry) };
}

/** The Folder field's message, the torrent's name isolated from the words around it; "another download" when its job can't be read. */
export function folderClaimText(name: string | undefined): string {
  const torrent = name === undefined ? "another download" : `\u2068${name}\u2069`;
  return `This folder is inside the folder of ${torrent}, which holds that download's files. Choose another folder.`;
}

/** The message for `claim`, reading the torrent's name from its job; a job that can't be read is "another download", never an error. */
export async function folderClaimWords(api: Pick<EngineApi, "jobGet">, claim: FolderClaim): Promise<string> {
  try {
    return folderClaimText((await api.jobGet({ id: claim.torrent })).name);
  } catch {
    return folderClaimText(undefined);
  }
}
