import { createRoot, createSignal } from "solid-js";
import { describe, expect, it } from "vitest";

import type { Connection } from "../engine/connection";
import { createRerun } from "./rerun";

const CONNECTED = { kind: "connected" } as unknown as Connection;
const FAILED: Connection = { kind: "failed", cause: "no engine" };

describe("a request for the flow held while the main window is reading", () => {
  it("is dropped when Start failed shows, so it does not open after the engine restarts", () => {
    createRoot((dispose) => {
      const [connection, setConnection] = createSignal<Connection>(CONNECTED);
      const rerun = createRerun(connection);
      rerun.request("unread");

      setConnection(FAILED);
      setConnection(CONNECTED);
      rerun.settle("window", true);

      expect(rerun.isOpen()).toBe(false);
      dispose();
    });
  });

  it("opens once the settings were read", () => {
    createRoot((dispose) => {
      const rerun = createRerun(() => CONNECTED);
      rerun.request("unread");

      rerun.settle("window", true);

      expect(rerun.isOpen()).toBe(true);
      dispose();
    });
  });
});
