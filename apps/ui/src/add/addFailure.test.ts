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
      "Bitwire can't keep new cookies and headers: the key for the saved ones is missing from the system keychain.",
    );
  });

  it("shows any other refusal as the engine sent it", () => {
    const folder = new EngineError({ code: 1104, message: "storage.default_dir is not an existing folder", data: { kind: "invalid_input" } });

    expect(addFailure(folder)).toBe("storage.default_dir is not an existing folder");
    expect(addFailure(new LinkError({ kind: "notConnected" }))).toBe("Bitwire isn't connected to the engine.");
  });
});
