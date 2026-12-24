import { describe, expect, it } from "vitest";
import { cellVerdict, countCoverage, renderCounts } from "./counts.ts";

const table = [
  "| Doc reference | Feature | Tier | On main (per docs) | Scenarios | macOS | Windows | Linux | Defects |",
  "| --- | --- | --- | --- | --- | --- | --- | --- | --- |",
  "| F-1.1 | Add | MVP | current | QA-ADD-01 | — | — | PASS | — |",
  "| F-1.2 | Clipboard | MVP | current | UNTESTED | — | — | — | — |",
  "| F-5.1 Add dialog | Add dialog | MVP | current | QA-ADD-03 | — | — | FAIL | QA-D3 |",
  "| F-5.2 | CLI | MVP | current | QA-CLI-01 | — | — | PASS for `config` only | — |",
  "| F-2.5 | Proxies | MVP | not built | — | NOT BUILT | NOT BUILT | NOT BUILT | — |",
  "| F-4.1 | Checksums | MVP | current | QA-INT-01 | — | — | PARTIAL | — |",
  "| F-3.5 | Scheduler | v0.2 | later | — | NOT BUILT | NOT BUILT | NOT BUILT | — |",
  "| F-5.4 | Remote | v0.4 | later | — | — | — | — | — |",
].join("\n");

describe("countCoverage", () => {
  it("counts rows with a verdict, passing and failing, per milestone and platform", () => {
    const linux = countCoverage(table).get("v0.1")?.Linux;
    expect(linux).toEqual({ rows: 6, withVerdict: 5, passing: 2, failing: 2 });
  });

  it("counts NOT BUILT as a verdict that neither passes nor fails", () => {
    expect(countCoverage(table).get("v0.2")?.macOS).toEqual({ rows: 1, withVerdict: 1, passing: 0, failing: 0 });
  });

  it("leaves out tiers outside v0.1 to v0.3", () => {
    expect([...countCoverage(table).keys()].sort()).toEqual(["v0.1", "v0.2"]);
  });

  it("reads a cell's verdict from its start, and none from a dash", () => {
    expect([cellVerdict(" PASS ([T1241](x)) "), cellVerdict(" — "), cellVerdict("NOT BUILT (P-68)")]).toEqual(["PASS", undefined, "NOT BUILT"]);
  });

  it("renders one line per milestone and platform", () => {
    expect(renderCounts(countCoverage(table)).split("\n")).toContain("| v0.1 | Linux | 6 | 5 | 2 | 2 |");
  });
});
