import { createRoot } from "solid-js";
import { describe, expect, it } from "vitest";

import { checking } from "./model";
import { createRowStore } from "./rows";
import { type Contribution, createTally } from "./tally";

const A = "https://a.example/a.zip";
const B = "https://a.example/b.zip";

function tallied() {
  return createRoot((dispose) => {
    const rows = createRowStore();
    const tally = createTally(rows, (entry): Contribution => (entry.isChecked ? { checked: 1, [`host:${new URL(entry.input).host}`]: 1 } : {}));
    return { rows, tally, dispose };
  });
}

describe("a tally of the add dialog's rows", () => {
  it("moves by a row's change, and drops a row that leaves the list", () => {
    const { rows, tally } = tallied();
    rows.replace([A, B], (input) => checking(input));
    expect(tally.amount("checked")).toBe(2);

    rows.update(A, (entry) => ({ ...entry, isChecked: false }));
    expect(tally.amount("checked")).toBe(1);

    rows.replace([A], (input) => checking(input));
    expect(tally.amount("checked")).toBe(0);
    expect(tally.keys("host:")).toEqual([]);
  });

  it("counts each change of a key, so a swap of checked rows is seen", () => {
    const { rows, tally } = tallied();
    rows.replace([A, B], (input) => ({ ...checking(input), isChecked: input === A }));
    const before = tally.changes("checked");

    rows.update(A, (entry) => ({ ...entry, isChecked: false }));
    rows.update(B, (entry) => ({ ...entry, isChecked: true }));

    expect(tally.amount("checked")).toBe(1);
    expect(tally.changes("checked")).toBe(before + 2);
  });

  it("stops following the rows once its owner is gone", () => {
    const { rows, tally, dispose } = tallied();
    rows.replace([A], (input) => checking(input));
    dispose();

    rows.replace([A, B], (input) => checking(input));

    expect(tally.amount("checked")).toBe(0);
  });
});
