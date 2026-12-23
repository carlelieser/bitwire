import { describe, expect, it } from "vitest";

import sharedCases from "../../../../api/selection-totals-cases.json";
import { type SelectionTotals, type SizedJob, selectionTotals } from "./selectionTotals";

interface SharedCase {
  about: string;
  jobs: SizedJob[];
  expected: SelectionTotals;
}
const cases: SharedCase[] = sharedCases;

// The engine's own test (crates/bw-rpc/tests/counts.rs) reads these cases too, to show the wire gives the jobs the one marked `isOnTheWire` names.
describe("selectionTotals", () => {
  for (const { about, jobs, expected } of cases) {
    it(`adds up ${about}`, () => {
      expect(selectionTotals(jobs)).toEqual(expected);
    });
  }
});
