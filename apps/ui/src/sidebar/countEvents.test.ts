import { describe, expect, it } from "vitest";

import countCases from "../../../../api/count-event-cases.json";
import groups from "../../../../api/sidebar-groups.json";
import type { JobState } from "../engine/rpc.gen";
import { viewState } from "../jobs/format";
import { changesCounts } from "./countEvents";

// The engine's own test (crates/bw-core/tests/sidebar_groups.rs) checks that the groups name every engine state once.
describe("the sidebar's groups", () => {
  it("hold the states the engine's states are mapped to", () => {
    for (const { group, states } of groups) {
      for (const state of states) {
        expect(viewState(state as JobState), state).toBe(group);
      }
    }
    expect(groups.map(({ group }) => group).sort()).toEqual(["completed", "downloading", "failed", "paused", "queued", "waiting"]);
  });
});

describe("changesCounts", () => {
  for (const { about, method, params, expected } of countCases) {
    it(`${expected ? "reads" : "does not read"} the counts again after ${method}: ${about}`, () => {
      expect(changesCounts({ method, params })).toBe(expected);
    });
  }
});
