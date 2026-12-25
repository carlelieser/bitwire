import { describe, expect, it } from "vitest";

import { fullReason, fullSentence } from "./dataFolder";
import { EngineError } from "./errors";

const OWN_WORDS = "the disk where Bitwire keeps its data is full";

function full(volume?: string): EngineError {
  const data = { kind: "storage", storage: "no_space", ...(volume === undefined ? {} : { volume }) } as const;
  return new EngineError({ code: 1301, message: volume === undefined ? OWN_WORDS : "engine words", data });
}

describe("fullReason", () => {
  it("names the data folder's volume from the refusal's data", () => {
    expect(fullReason(full("Macintosh HD"))).toBe("Macintosh HD, where Bitwire keeps its data, is full");
  });

  it("gives the engine's reason when the volume is unknown", () => {
    expect(fullReason(full())).toBe(OWN_WORDS);
  });

  it("is nothing for any other refusal", () => {
    const denied = new EngineError({ code: 1301, message: "denied", data: { kind: "storage", storage: "permission_denied" } });

    expect(fullReason(denied)).toBeUndefined();
  });
});

describe("fullSentence", () => {
  it("asks to free some space after the reason", () => {
    expect(fullSentence("engine-full-refused", full("Macintosh HD"))).toBe("Macintosh HD, where Bitwire keeps its data, is full. Free some space, then try again.");
    expect(fullSentence("add-data-folder-full", full())).toBe(`Bitwire couldn't add the downloads: ${OWN_WORDS}. Free some space, then try again.`);
  });
});
