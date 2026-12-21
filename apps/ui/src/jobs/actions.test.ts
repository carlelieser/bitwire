import { describe, expect, it } from "vitest";

import type { JobState, JobView } from "../engine/rpc.gen";
import { finishedIds, isAvailable, menuGroups, openOnEnter } from "./actions";
import type { Row } from "./table";

function row(id: string, state: JobState): Row {
  return { job: { id, state } as JobView, speed: 0, connections: 0 };
}

describe("finishedIds", () => {
  it("keeps only finished jobs", () => {
    expect(finishedIds([row("a", "complete"), row("b", "active"), row("c", "failed"), row("d", "complete")])).toEqual(["a", "d"]);
  });
});

describe("openOnEnter", () => {
  it("opens the file of a finished job", () => {
    expect(openOnEnter([row("a", "complete")])).toEqual(["a"]);
  });

  it("leaves unfinished and mixed selections to the details pane", () => {
    expect(openOnEnter([row("a", "active")])).toEqual([]);
    expect(openOnEnter([row("a", "complete"), row("b", "paused")])).toEqual([]);
    expect(openOnEnter([])).toEqual([]);
  });
});

describe("menuGroups", () => {
  const listing = (rows: Row[]) => menuGroups(rows).map((group) => group.map((entry) => entry.action));

  it("lists Open, Reveal and Remove for a finished job", () => {
    expect(listing([row("a", "complete")])).toEqual([["open", "reveal"], ["remove"]]);
  });

  it("lists what fits each unfinished state, with Cancel last", () => {
    expect(listing([row("a", "active")])).toEqual([["pause"], ["cancel"]]);
    expect(listing([row("a", "paused")])).toEqual([["resume"], ["cancel"]]);
    expect(listing([row("a", "failed")])).toEqual([["retry", "restart"], ["cancel"]]);
  });

  it("hides actions that apply to none of the jobs and acts on those that apply only", () => {
    const groups = menuGroups([row("a", "complete"), row("b", "active"), row("c", "complete")]);
    const idsOf = (action: string) => groups.flat().find((entry) => entry.action === action)?.ids;

    expect(groups.flat().map((entry) => entry.action)).toEqual(["pause", "open", "reveal", "cancel", "remove"]);
    expect(idsOf("open")).toEqual(["a", "c"]);
    expect(idsOf("cancel")).toEqual(["b"]);
    expect(idsOf("remove")).toEqual(["a", "c"]);
  });

  it("lists nothing for no jobs", () => {
    expect(menuGroups([])).toEqual([]);
  });
});

describe("isAvailable", () => {
  it("allows every action while the engine is connected", () => {
    for (const action of ["pause", "resume", "retry", "restart", "cancel", "remove", "open", "reveal"] as const) {
      expect(isAvailable(action, false)).toBe(true);
    }
  });

  it("leaves only the file actions while the list is dimmed", () => {
    expect(isAvailable("open", true)).toBe(true);
    expect(isAvailable("reveal", true)).toBe(true);
    for (const action of ["pause", "resume", "retry", "restart", "cancel", "remove"] as const) {
      expect(isAvailable(action, true)).toBe(false);
    }
  });
});

describe("menuGroups while dimmed", () => {
  const listing = (rows: Row[]) => menuGroups(rows, true).map((group) => group.map((entry) => entry.action));

  it("keeps Open and Reveal and drops the engine entries", () => {
    expect(listing([row("a", "complete")])).toEqual([["open", "reveal"]]);
    expect(listing([row("a", "complete"), row("b", "active")])).toEqual([["open", "reveal"]]);
  });

  it("lists nothing for unfinished jobs, so no menu opens", () => {
    expect(listing([row("a", "failed")])).toEqual([]);
  });
});
