// Kept as a sum over the rows, so a change costs one row's work: the rows fit
// in one call exactly when neither sum is over its bound, or there is only one row.

import { withPluginFields } from "../plugins/addFields";
import type { AddEntryPluginFields } from "../plugins/wire";
import { inputBytes, type Limits } from "./chunks";
import { addInput, type Entry, isToAdd } from "./model";
import { type Batch, batchOf } from "./pluginRows";
import type { Contribution, Sums } from "./tally";

const rowsKey = (batch: Batch) => `call-rows:${batch}`;
const bytesKey = (batch: Batch) => `call-bytes:${batch}`;

export function callShare(entry: Entry, fieldsOf: (entry: Entry) => AddEntryPluginFields): Contribution {
  if (!isToAdd(entry)) {
    return {};
  }
  const batch = batchOf(entry);
  return { [rowsKey(batch)]: 1, [bytesKey(batch)]: inputBytes(withPluginFields(addInput(entry), fieldsOf(entry))) };
}

/** One row is one call whatever its bytes, as a call always takes its first row. */
export function isSplit(sums: Sums, batch: Batch, limits: Limits): boolean {
  const rows = sums.amount(rowsKey(batch));
  return rows > limits.maxRows || (rows > 1 && sums.amount(bytesKey(batch)) > limits.maxBytes);
}
