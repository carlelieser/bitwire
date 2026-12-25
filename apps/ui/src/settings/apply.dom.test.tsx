// One client settings store per window: a second one for the same shell is
// what a JSX prop that makes it builds at every read.

import { createRoot } from "solid-js";
import { describe, expect, it } from "vitest";

import { SCENARIOS } from "../preview/scenario";
import { createFakeShell } from "../preview/shell";
import { createClientSettingsFor } from "./apply";

const CHANNEL = { postMessage: () => undefined, addEventListener: () => undefined, removeEventListener: () => undefined };

function shellOf() {
  const scenario = SCENARIOS.all;
  return createFakeShell({ desktop: scenario.desktop, leftOver: null, channel: CHANNEL, addText: "", updateResult: scenario.updateResult, openSettings: () => undefined }, []).shell;
}

describe("client settings made for a shell", () => {
  it("refuse a second store while the first lives", () => {
    const shell = shellOf();

    createRoot((dispose) => {
      createClientSettingsFor(shell);
      expect(() => createClientSettingsFor(shell)).toThrow("Client settings were made twice for one shell");
      dispose();
    });
  });

  it("allow a new store once the first window is gone", () => {
    const shell = shellOf();
    createRoot((dispose) => {
      createClientSettingsFor(shell);
      dispose();
    });

    createRoot((dispose) => {
      expect(() => createClientSettingsFor(shell)).not.toThrow();
      dispose();
    });
  });
});
