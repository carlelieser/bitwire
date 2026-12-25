// The engine refuses the whole call for a link it cannot take (`data.path` `inputs[N]`),
// so that row is left out and the rest asked again, a few times at most.

import { engineData } from "../engine/errors";
import type { DuplicateRow, EngineApi } from "../engine/rpc.gen";

export const MAX_DUPLICATE_ROWS = 500;

export const MAX_REFUSED_RETRIES = 3;

const REFUSED_ROW = /^inputs\[(\d+)\](?:\.input)?$/;

function refusedRow(error: unknown): number | undefined {
  const path = engineData(error)?.path;
  const found = path === undefined ? null : REFUSED_ROW.exec(path);
  return found === null ? undefined : Number(found[1]);
}

export interface ChunkAnswer {
  answered: [input: string, answer: DuplicateRow][];
  left: string[];
  capped: string[];
}

export function chunked(inputs: readonly string[]): string[][] {
  const chunks: string[][] = [];
  for (let start = 0; start < inputs.length; start += MAX_DUPLICATE_ROWS) {
    chunks.push(inputs.slice(start, start + MAX_DUPLICATE_ROWS));
  }
  return chunks;
}

/** `canGoOn` is asked before each call after the first; when it says no, the unasked rows come back in neither list, to be asked later. */
export async function askChunk(api: EngineApi, chunk: readonly string[], canGoOn: () => boolean): Promise<ChunkAnswer> {
  let rows = chunk;
  const left: string[] = [];
  for (let retries = 0; ; retries += 1) {
    try {
      const { duplicates } = await api.jobCheckDuplicates({ inputs: [...rows] });
      return { answered: rows.flatMap((input, index) => (duplicates[index] === undefined ? [] : [[input, duplicates[index]] as [string, DuplicateRow]])), left, capped: [] };
    } catch (error: unknown) {
      const refused = refusedRow(error);
      const named = refused === undefined ? undefined : rows[refused];
      if (named === undefined) {
        throw error;
      }
      left.push(named);
      rows = rows.filter((_, index) => index !== refused);
      if (rows.length === 0 || retries >= MAX_REFUSED_RETRIES) {
        return { answered: [], left, capped: [...rows] };
      }
      if (!canGoOn()) {
        return { answered: [], left, capped: [] };
      }
    }
  }
}
