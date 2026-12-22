import { describe, expect, it } from "vitest";

import type { JobView } from "../engine/rpc.gen";
import { rowAction } from "./rowAction";
import type { Row } from "./table";

const finished = (overrides: Partial<JobView> = {}): Row => ({ job: { id: "j", state: "complete", queue: "q", ...overrides } as JobView, speed: 0, connections: 0, revision: 0 });

describe("the row's action button of a finished download", () => {
  it("reveals the file", () => {
    expect(rowAction(finished())?.action).toBe("reveal");
  });

  it("is absent once another download replaced the file", () => {
    expect(rowAction(finished({ fileReplaced: true }))).toBeUndefined();
  });
});
