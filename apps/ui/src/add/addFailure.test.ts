import { describe, expect, it } from "vitest";

import { EngineError, LinkError } from "../engine/errors";
import { addFailure } from "./addFailure";

function refused(detail: "credentials_unavailable" | "credentials_unreadable"): EngineError {
  const data = { kind: "storage", error: { kind: "storage", detail } } as const;
  return new EngineError({ code: 1301, message: "the credential store could not be reached: locked", data });
}

describe("addFailure", () => {
  it("words a credential store failure from its data, not from the message", () => {
    expect(addFailure(refused("credentials_unavailable"))).toBe(
      "Bitwire couldn't reach the system keychain to keep the cookies and headers. Unlock it, then try again.",
    );
    expect(addFailure(refused("credentials_unreadable"))).toBe(
      "Bitwire can't keep new cookies and headers: the system keychain holds their key in a form it can't read.",
    );
  });

  it.each([
    ["notAbsolute", "Enter a full folder path."],
    ["notFound", "Choose a folder that exists and that Bitwire can save to."],
    ["notADirectory", "Choose a folder that exists and that Bitwire can save to."],
    ["notWritable", "Choose a folder that exists and that Bitwire can save to."],
  ] as const)("words a refused folder by its rule %s, whatever the message says", (name, words) => {
    const data = { kind: "invalid_input", field: "directory", path: "options.directory", rule: { name } } as const;

    expect(addFailure(new EngineError({ code: 1104, message: "directory must be an absolute path", data }))).toBe(words);
  });

  it("says a full disk under Bitwire's data and asks to free some space", () => {
    const data = { kind: "storage", storage: "no_space", volume: "Macintosh HD" } as const;
    const full = new EngineError({ code: 1301, message: "Macintosh HD, where Bitwire keeps its data, is full", data });

    expect(addFailure(full)).toBe("Bitwire couldn't add the downloads: Macintosh HD, where Bitwire keeps its data, is full. Free some space, then try again.");
  });

  it("shows any other refusal as the engine sent it", () => {
    const folder = new EngineError({ code: 1104, message: "options.priority is odd", data: { kind: "invalid_input" } });

    expect(addFailure(folder)).toBe("options.priority is odd");
    expect(addFailure(new LinkError({ kind: "notConnected" }))).toBe("Bitwire isn't connected to the engine.");
  });
});
