import { describe, expect, it } from "vitest";

import type { QueueView } from "../engine/rpc.gen";
import { deleteQuestion, queueActions, queueMenuItems } from "./queueMenu";

function queue(overrides: Partial<QueueView> = {}): QueueView {
  return { id: "q1", name: "Nightly", maxActive: 2, isPaused: false, isDefault: false, ...overrides };
}

describe("queueActions", () => {
  it("offers Edit, Pause, and Delete for a running user queue", () => {
    expect(queueActions(queue(), false)).toEqual([["edit"], ["pause"], ["delete"]]);
  });

  it("offers Resume instead of Pause for a paused queue", () => {
    expect(queueActions(queue({ isPaused: true }), false)).toEqual([["edit"], ["resume"], ["delete"]]);
  });

  it("hides Delete for the default queue", () => {
    expect(queueActions(queue({ isDefault: true }), false)).toEqual([["edit"], ["pause"]]);
  });

  it("offers nothing while the engine is away", () => {
    expect(queueActions(queue(), true)).toEqual([]);
  });

  it("labels each action as the spec writes it", () => {
    const labels = queueMenuItems(queueActions(queue({ isPaused: true }), false)).map((group) => group.map((item) => item.label));
    expect(labels).toEqual([["Edit…"], ["Resume"], ["Delete…"]]);
  });
});

describe("deleteQuestion", () => {
  it("says where the queue's downloads go", () => {
    expect(deleteQuestion(queue(), 3, "Default")).toEqual({
      title: "Delete the queue Nightly?",
      body: "Its 3 downloads move to the Default queue.",
      keep: "Keep",
      confirm: "Delete queue",
    });
  });

  it("counts one download, and none, in plain words", () => {
    expect(deleteQuestion(queue(), 1, "Main").body).toBe("Its 1 download moves to the Main queue.");
    expect(deleteQuestion(queue(), 0, "Default").body).toBe("It has no downloads.");
  });
});
