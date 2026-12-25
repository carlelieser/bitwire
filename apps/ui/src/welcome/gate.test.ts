import { describe, expect, it } from "vitest";

import { gateFor, WELCOME_VERSION } from "./gate";

const waiting = { hasView: false, version: undefined, hasReadFailed: false, isStopped: false };
const answered = { ...waiting, hasView: true };

describe("which screen the main window starts on", () => {
  it("shows the flow for a data folder below the current version", () => {
    expect(gateFor({ ...answered, version: 0 })).toBe("flow");
  });

  it("shows the window for a data folder at or above the current version", () => {
    expect(gateFor({ ...answered, version: WELCOME_VERSION })).toBe("window");
    expect(gateFor({ ...answered, version: WELCOME_VERSION + 1 })).toBe("window");
  });

  it("counts an answer without the mark as set up", () => {
    expect(gateFor(answered)).toBe("window");
  });

  it("waits while the value is unread", () => {
    expect(gateFor(waiting)).toBe("unread");
  });

  it("shows the window when the read failed or the engine is away", () => {
    expect(gateFor({ ...waiting, hasReadFailed: true })).toBe("window");
    expect(gateFor({ ...waiting, isStopped: true })).toBe("window");
  });
});
