// The cases are the engine's (crates/bw-core/tests/it/filename.rs).

import { describe, expect, it } from "vitest";

import { isDeviceName, isShortName } from "./windowsNames";

describe("a name Windows opens as a device", () => {
  it.each(["CON", "nul.txt", "Com1", "LPT9.tar.gz", "aux .log", "COM0", "lpt0.bin", "COM\u00b9", "lpt\u00b2.txt", "COM\u00b3", "CONIN$", "conout$.log"])("%j is one", (name) => {
    expect(isDeviceName(name)).toBe(true);
  });

  it.each(["CONSOLE", "COM10", "COM\u00b90", "COM\u2074", "LPT", "CONIN", "console.d"])("%j is none", (name) => {
    expect(isDeviceName(name)).toBe(false);
  });
});

describe("a name shaped like a Windows short name", () => {
  it.each(["REPORT~1.PDF", "progr~12", "A~1~2.txt", "abcdef~1.txt", "r\u00e9sum~1.txt", "R\u00c9SUM~1.TXT"])("%j is one", (name) => {
    expect(isShortName(name)).toBe(true);
  });

  it.each(["a~b.txt", "longername~1.txt", "x~1.html", "~1.txt", "abcdefg~1.txt", "a~.txt"])("%j is none", (name) => {
    expect(isShortName(name)).toBe(false);
  });
});
