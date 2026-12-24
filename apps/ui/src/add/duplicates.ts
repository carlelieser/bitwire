// Asking the engine which of the dialog's links are already jobs
// (`job.checkDuplicates`, FEATURES §5 "Add dialog"). The answer is advice that
// arrives after the row shows its probe state: it never holds Download, and one
// that no longer fits the row's link is dropped.

import { createSignal, onCleanup, untrack } from "solid-js";

import { engineData, reasonOf } from "../engine/errors";
import type { DuplicateRow, EngineApi } from "../engine/rpc.gen";
import type { RowStore } from "./rows";

/** The most rows one `job.checkDuplicates` takes. */
export const MAX_DUPLICATE_ROWS = 500;

const REFUSED_ROW = /^inputs\[(\d+)\](?:\.input)?$/;

/** The index of the row the engine refused the whole call for, as the add would refuse it. */
function refusedRow(error: unknown): number | undefined {
  const path = engineData(error)?.path;
  const found = path === undefined ? null : REFUSED_ROW.exec(path);
  return found === null ? undefined : Number(found[1]);
}

function chunked(inputs: readonly string[]): string[][] {
  const chunks: string[][] = [];
  for (let start = 0; start < inputs.length; start += MAX_DUPLICATE_ROWS) {
    chunks.push(inputs.slice(start, start + MAX_DUPLICATE_ROWS));
  }
  return chunks;
}

/**
 * Asks about each link once, when its row appears; a link asked about is not
 * asked again while its row stays, and one whose question failed is asked
 * again by the next change of the rows.
 */
export function createDuplicateCheck(api: EngineApi, rows: RowStore) {
  const tickets = new Map<string, number>();
  let latest = 0;
  const [failure, setFailure] = createSignal<string | undefined>(undefined);
  const show = (input: string, ticket: number, answer: DuplicateRow | undefined) => {
    if (answer?.kind !== "existing" || tickets.get(input) !== ticket) {
      return;
    }
    const of = { id: answer.job, state: answer.state };
    rows.update(input, (entry) => (entry.duplicate === undefined ? { ...entry, duplicate: { of, choice: "skip" } } : entry));
  };
  /** One call; a row the engine refuses is left out of the question, as it is of the add's, and the rest asked again. */
  const askChunk = async (chunk: readonly string[], ticket: number): Promise<void> => {
    try {
      const { duplicates } = await api.jobCheckDuplicates({ inputs: [...chunk] });
      chunk.forEach((input, index) => show(input, ticket, duplicates[index]));
    } catch (error: unknown) {
      const refused = refusedRow(error);
      if (refused === undefined || refused >= chunk.length) {
        throw error;
      }
      const rest = chunk.filter((_, index) => index !== refused);
      if (rest.length > 0) {
        await askChunk(rest, ticket);
      }
    }
  };
  const ask = async (inputs: readonly string[]) => {
    latest += 1;
    const ticket = latest;
    inputs.forEach((input) => tickets.set(input, ticket));
    try {
      for (const chunk of chunked(inputs)) {
        await askChunk(chunk, ticket);
      }
      setFailure(undefined);
    } catch (error: unknown) {
      inputs.filter((input) => tickets.get(input) === ticket).forEach((input) => tickets.delete(input));
      setFailure(reasonOf(error));
    }
  };
  /** Call after the rows change: links that left are forgotten, new ones asked about. */
  const rowsChanged = () => {
    const order = untrack(rows.order);
    const present = new Set(order);
    [...tickets.keys()].filter((input) => !present.has(input)).forEach((input) => tickets.delete(input));
    const fresh = order.filter((input) => !tickets.has(input));
    if (fresh.length > 0) {
      void ask(fresh);
    }
  };
  onCleanup(() => tickets.clear());
  return { rowsChanged, failure };
}
