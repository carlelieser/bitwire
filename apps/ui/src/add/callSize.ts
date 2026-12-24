// Whether one way of treating a duplicate makes more than one `job.add`, so
// more than one batch (FEATURES F-1.5): its rows are more than a call takes,
// or their entries more bytes than it carries. Kept as a sum over the rows,
// so a change costs one row's work, and exact: the rows fit in one call
// exactly when neither sum is over its bound, or there is only one row.

import { withPluginFields } from "../plugins/addFields";
import type { AddEntryPluginFields } from "../plugins/wire";
import { inputBytes, type Limits } from "./chunks";
import { addInput, type Entry, isToAdd } from "./model";
import { type Batch, batchOf } from "./pluginRows";
import type { Contribution, Sums } from "./tally";

const rowsKey = (batch: Batch) => `call-rows:${batch}`;
const bytesKey = (batch: Batch) => `call-bytes:${batch}`;

/** What a row adds to its call: one row, and its entry's bytes as the call sends it. */
export function callShare(entry: Entry, fieldsOf: (entry: Entry) => AddEntryPluginFields): Contribution {
  if (!isToAdd(entry)) {
    return {};
  }
  const batch = batchOf(entry);
  return { [rowsKey(batch)]: 1, [bytesKey(batch)]: inputBytes(withPluginFields(addInput(entry), fieldsOf(entry))) };
}

/** Whether the rows of `batch` make more than one call. One row is one call whatever its bytes, as a call always takes its first row. */
export function isSplit(sums: Sums, batch: Batch, limits: Limits): boolean {
  const rows = sums.amount(rowsKey(batch));
  return rows > limits.maxRows || (rows > 1 && sums.amount(bytesKey(batch)) > limits.maxBytes);
}
