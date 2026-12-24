// How the add dialog splits its rows into calls the engine takes
// (ARCHITECTURE §9.2): at most so many inputs and so many bytes of them a
// call, in order. The bounds are passed in, so a test reaches them with a few
// rows.

import type { AddInput } from "../engine/rpc.gen";
import type { Entry } from "./model";

/** The most inputs one `job.add` takes (ARCHITECTURE §9.2). */
export const MAX_ADD_ROWS = 10_000;
/** The most bytes of inputs one call carries: a message holds 16 MiB, and the rest of the call fits in what this leaves. */
export const MAX_ADD_BYTES = 12 * 1024 * 1024;
/** The most ids one `job.list` is given here (`ids` takes 1,000). */
export const MAX_READ_IDS = 1_000;

export interface Limits {
  maxRows: number;
  maxBytes: number;
  maxIds: number;
}

export const DEFAULT_LIMITS: Limits = { maxRows: MAX_ADD_ROWS, maxBytes: MAX_ADD_BYTES, maxIds: MAX_READ_IDS };

/** One call's rows and inputs. */
export interface Chunk {
  rows: Entry[];
  inputs: AddInput[];
}

const ENCODER = new TextEncoder();

/** The bytes `input` takes in a call, with the comma after it. */
export function inputBytes(input: AddInput): number {
  return ENCODER.encode(JSON.stringify(input)).length + 1;
}

/** The rows in calls of at most `limits.maxRows` inputs and `limits.maxBytes` of them, in order. */
export function chunked(rows: readonly Entry[], inputOf: (entry: Entry) => AddInput, limits: Limits = DEFAULT_LIMITS): Chunk[] {
  const chunks: Chunk[] = [];
  let bytes = 0;
  for (const row of rows) {
    const input = inputOf(row);
    const size = inputBytes(input);
    const last = chunks.at(-1);
    const isFull = last === undefined || last.rows.length >= limits.maxRows || bytes + size > limits.maxBytes;
    if (isFull) {
      chunks.push({ rows: [row], inputs: [input] });
      bytes = size;
    } else {
      last.rows.push(row);
      last.inputs.push(input);
      bytes += size;
    }
  }
  return chunks;
}
