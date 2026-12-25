import { render } from "@solidjs/testing-library";
import { describe, expect, it } from "vitest";

import type { Connection } from "./connection";
import { StatusText } from "./StatusText";

const FIELDS = { engine: "0.4.2", apiVersion: 7 };
const textFor = (connection: Connection) => render(() => <StatusText connection={connection} />).container.textContent;

describe("the status bar's words for the connection", () => {
  it("says Connecting while the engine is not yet reached", () => {
    expect(textFor({ kind: "connecting", since: 0 })).toBe("Connecting…");
  });

  it("says Not connected once the connection has ended", () => {
    expect(textFor({ kind: "stopped" })).toBe("Not connected");
  });

  it("gives the engine's version and API version when connected, with the values in the numeric face", () => {
    const { container } = render(() => <StatusText connection={{ kind: "connected", info: FIELDS as never }} />);

    expect(container.textContent?.replace(/[\u2068\u2069]/g, "")).toBe("Connected · engine 0.4.2, API 7");
    expect(container.querySelector(".numeric")).not.toBeNull();
  });
});
