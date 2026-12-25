// P-122 in Settings: a change whose connection closed before the engine
// answered may or may not have been saved, so its row says so, by its label,
// as a warning; a real refusal keeps today's problem.

import { cleanup, render } from "@solidjs/testing-library";
import { createRoot } from "solid-js";
import { afterEach, describe, expect, it } from "vitest";

import { EngineError, LinkError } from "../engine/errors";
import type { EngineApi } from "../engine/rpc.gen";
import type { EngineTransport } from "../engine/transport";
import { createEngineSettings } from "./engine";
import { Row } from "./Row";

afterEach(cleanup);

const lost = () => new LinkError({ kind: "closed", cause: "reset", outcome: "unknown" }, { generation: 1, isStale: false });

/** What the row shows after a change the engine answered with `error`. */
async function changed(error: Error) {
  const api = { settingsPatch: () => Promise.reject(error) } as unknown as EngineApi;
  const transport = { listen: () => () => undefined } as unknown as EngineTransport;
  const settings = createRoot(() => createEngineSettings(api, transport, () => false));
  const problem = await settings.patch({ "speed.global_limit": 1 } as never);
  render(() => (
    <Row label="Global speed limit" messageId="limit-message" problem={problem}>
      <input aria-describedby="limit-message" />
    </Row>
  ));
  const shown = document.getElementById("limit-message");
  return { severity: shown?.dataset.severity, text: shown?.textContent, buttons: document.querySelectorAll("button").length };
}

describe("a settings change whose outcome is unknown", () => {
  it("names the row in a warning, with no retry", async () => {
    expect(await changed(lost())).toEqual({
      severity: "warning",
      text: "Bitwire lost its connection to the engine before hearing back, so \u2068Global speed limit\u2069 may or may not have been saved. Check it once Bitwire reconnects.",
      buttons: 0,
    });
  });

  it("says of an action's row, such as Reset all, only that it can't tell, as a warning", async () => {
    const api = { settingsReset: () => Promise.reject(lost()) } as unknown as EngineApi;
    const transport = { listen: () => () => undefined } as unknown as EngineTransport;
    const settings = createRoot(() => createEngineSettings(api, transport, () => false));
    const problem = await settings.reset();
    render(() => (
      <Row label="Reset" messageId="reset-message" problem={problem} isAction>
        <button type="button">Reset all settings</button>
      </Row>
    ));

    const shown = document.getElementById("reset-message");
    expect({ severity: shown?.dataset.severity, text: shown?.textContent }).toEqual({
      severity: "warning",
      text: "Bitwire lost its connection to the engine before hearing back, so it can't tell whether that worked. Check once it reconnects.",
    });
  });

  it("keeps today's problem when the engine refused the change", async () => {
    expect(await changed(new EngineError({ code: 1104, message: "speed.global_limit is too large" }))).toEqual({
      severity: "danger",
      text: "speed.global_limit is too large",
      buttons: 0,
    });
  });
});
