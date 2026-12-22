import { describe, expect, it } from "vitest";

import failures from "../../../desktop/tests/fixtures/locked_failures.json";
import { callError } from "./errors";
import { lockedNote, lockedRefusal, variableOf } from "./locked";

describe("lockedRefusal", () => {
  it("words each refused change from its layer, as the shell does (apps/desktop/tests/call_failure.rs)", () => {
    expect(failures.map(({ failure }) => lockedRefusal(callError(failure)))).toEqual(failures.map(({ text }) => text));
  });

  it("leaves a refusal that locks nothing to its own wording", () => {
    const refused = callError({ kind: "engine", error: { code: 1104, message: "retry.base is longer than retry.cap", data: { kind: "invalid_input" } } });

    expect(lockedRefusal(refused)).toBeUndefined();
    expect(lockedRefusal("a plain text")).toBeUndefined();
  });
});

describe("lockedNote", () => {
  it("says nothing for a layer that does not fix the value", () => {
    expect(["default", "file", "stored"].map((layer) => lockedNote(layer as "default", undefined))).toEqual([undefined, undefined, undefined]);
  });
});

describe("variableOf", () => {
  it("is BITWIRE_ and the key in capitals with underscores", () => {
    expect(variableOf("connections.per_job")).toBe("BITWIRE_CONNECTIONS_PER_JOB");
    expect(variableOf("limits.download")).toBe("BITWIRE_LIMITS_DOWNLOAD");
  });
});
