import { describe, expect, it } from "vitest";

import { PROTOCOL_VERSION } from "./protocol.ts";
import { checkProtocol } from "./version.ts";

describe("checkProtocol", () => {
  it("matches when the numbers are equal", () => {
    expect(checkProtocol(PROTOCOL_VERSION)).toBe("match");
  });

  it("asks to update Bitwire when the extension is higher", () => {
    expect(checkProtocol(PROTOCOL_VERSION - 1)).toBe("update_bitwire");
  });

  it("asks to update the extension when the extension is lower", () => {
    expect(checkProtocol(PROTOCOL_VERSION + 1)).toBe("update_extension");
  });

  it("starts at 1", () => {
    expect(PROTOCOL_VERSION).toBe(1);
  });
});
