// The cases are the engine's (crates/bw-core/tests/it/filename.rs).

import { describe, expect, it } from "vitest";

import { isDeviceName } from "./windowsNames";

describe("a name Windows opens as a device", () => {
  it.each(["CON", "nul.txt", "Com1", "LPT9.tar.gz", "aux .log", "COM0", "lpt0.bin", "COM\u00b9", "lpt\u00b2.txt", "COM\u00b3", "CONIN$", "conout$.log"])("%j is one", (name) => {
    expect(isDeviceName(name)).toBe(true);
  });

  it.each(["CONSOLE", "COM10", "COM\u00b90", "COM\u2074", "LPT", "CONIN", "console.d"])("%j is none", (name) => {
    expect(isDeviceName(name)).toBe(false);
  });
});
