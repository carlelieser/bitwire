import { describe, expect, it } from "vitest";

import type { JobView } from "../engine/rpc.gen";
import { menuGroups } from "./actions";
import { menuModel } from "./menuItems";
import type { Row } from "./table";

const row = (id: string, queue: string): Row => ({ job: { id, queue, state: "active" } as JobView, speed: 0, connections: 0, revision: 0 });
const queues = [
  { id: "q1", name: "Default" },
  { id: "q2", name: "Night" },
];

describe("menuModel", () => {
  const model = menuModel(menuGroups([row("a", "q1"), row("b", "q1")], false, queues));

  it("labels each entry as the spec words it", () => {
    expect(model.groups.map((group) => group.map((item) => item.label))).toEqual([["Pause"], ["Copy URL"], ["Move to queue", "Move to top", "Move to bottom"], ["Edit…"], ["Cancel…"]]);
  });

  it("holds the queues in a submenu under Move to queue", () => {
    const move = model.groups[2]?.[0];

    expect(move?.items).toEqual([{ id: "moveToQueue:q2", label: "Night" }]);
  });

  it("maps a queue item to its queue and the jobs that move", () => {
    expect(model.choices.get("moveToQueue:q2")).toEqual({ action: "moveToQueue", ids: ["a", "b"], queue: "q2" });
  });

  it("maps a plain item to its action and jobs", () => {
    expect(model.choices.get("moveTop")).toEqual({ action: "moveTop", ids: ["a", "b"] });
    expect(model.choices.get("copy")).toEqual({ action: "copy", ids: ["a", "b"] });
  });
});
