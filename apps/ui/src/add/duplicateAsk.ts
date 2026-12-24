// One `job.checkDuplicates` call for a chunk of the dialog's links, and what
// the engine's refusal of a row in it does to the call. The whole call is
// refused for a link it cannot take (`data.path` `inputs[N]`), as the add
// refuses it; until the engine answers each row for itself, the row is left
// out and the rest asked again, a few times at most.

import { engineData } from "../engine/errors";
import type { DuplicateRow, EngineApi } from "../engine/rpc.gen";

/** The most rows one `job.checkDuplicates` takes. */
export const MAX_DUPLICATE_ROWS = 500;

/** How many times a refused call is asked again without the row it named. */
export const MAX_REFUSED_RETRIES = 3;

const REFUSED_ROW = /^inputs\[(\d+)\](?:\.input)?$/;

/** The index of the row the engine refused the whole call for. */
function refusedRow(error: unknown): number | undefined {
  const path = engineData(error)?.path;
  const found = path === undefined ? null : REFUSED_ROW.exec(path);
  return found === null ? undefined : Number(found[1]);
}

/**
 * The engine's answer for each link it answered; the links it refused, which
 * are left without a line; and the links still unasked when the retries ran out.
 */
export interface ChunkAnswer {
  answered: [input: string, answer: DuplicateRow][];
  left: string[];
  capped: string[];
}

/** Splits links into calls of at most 500. */
export function chunked(inputs: readonly string[]): string[][] {
  const chunks: string[][] = [];
  for (let start = 0; start < inputs.length; start += MAX_DUPLICATE_ROWS) {
    chunks.push(inputs.slice(start, start + MAX_DUPLICATE_ROWS));
  }
  return chunks;
}

/**
 * Asks about `chunk`; a refusal that names no row of it, or none by an index, is thrown.
 * `canGoOn` is asked before each call after the first: when it says no, the rows
 * still unasked come back in neither list, to be asked later.
 */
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
