import { describe, expect, it } from "vitest";

import type { JobState, JobView } from "../engine/rpc.gen";
import { finishedIds, openOnEnter } from "./actions";
import type { Row } from "./table";

function row(id: string, state: JobState): Row {
  return { job: { id, state } as JobView, speed: 0 };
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
