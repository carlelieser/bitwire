import { describe, expect, it } from "vitest";

import sharedCases from "../../../../api/duplicate-cases.json";
import type { DuplicateRow } from "../engine/rpc.gen";
import { FakeEngine } from "./engine";
import { SCENARIOS } from "./scenario";

const NOW = 1_800_000_000;

interface SharedCase {
  about: string;
  jobs: string[];
  rows: string[];
  /** Which rows the dialog has checked; all when absent. Only these are asked about, so `expected` has an entry for each. */
  checked?: boolean[];
  expected: ({ kind: "fresh" } | { kind: "existing"; job: number } | { kind: "repeat"; of: number })[];
}

describe("the fake engine's duplicate check", () => {
  it.each(sharedCases as SharedCase[])("answers as the engine does: $about", async (shared) => {
    const fake = new FakeEngine(SCENARIOS.empty, NOW);
    const seeded = await fake.jobAdd({ inputs: shared.jobs, onDuplicate: "add" });

    const sent = shared.rows.filter((_, place) => shared.checked?.[place] ?? true);
    const result = await fake.jobCheckDuplicates({ inputs: sent });

    const expected = shared.expected.map((row): DuplicateRow => (row.kind === "existing" ? { kind: "existing", job: seeded.jobs[row.job]?.id ?? "", state: seeded.jobs[row.job]?.state ?? "queued" } : row));
    expect(result.duplicates).toEqual(expected);
  });

  it("asks for between 1 and 500 rows, as the engine does", async () => {
    const fake = new FakeEngine(SCENARIOS.empty, NOW);
    const rows = (count: number) => Array.from({ length: count }, (_, row) => `https://example.com/files/${row}.bin`);

    await expect(fake.jobCheckDuplicates({ inputs: [] })).rejects.toMatchObject({ data: { kind: "invalid_params" } });
    await expect(fake.jobCheckDuplicates({ inputs: rows(501) })).rejects.toMatchObject({ data: { kind: "invalid_params", maxRows: 500 } });
    expect((await fake.jobCheckDuplicates({ inputs: rows(500) })).duplicates).toHaveLength(500);
  });
});
