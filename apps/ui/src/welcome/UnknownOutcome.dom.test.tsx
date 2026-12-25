// A write whose connection closed before the engine answered may or may not have been saved,
// so the warning says so and never claims the settings are unchanged.

import { screen } from "@solidjs/testing-library";
import { describe, expect, it } from "vitest";

import { LinkError } from "../engine/errors";
import { chooseFolder, openFlow } from "../testing/welcomeFlow";

describe("a welcome step's write whose outcome is unknown", () => {
  it("names the step in a warning and keeps Try again", async () => {
    const { engine, press } = await openFlow();
    await press("Get started");
    await chooseFolder();
    engine.settingsPatch = () => Promise.reject(new LinkError({ kind: "closed", cause: "reset", outcome: "unknown" }, { generation: 1, isStale: false }));

    await press("Done");

    const shown = [...document.querySelectorAll(".welcome-refused .bw-inline-alert")].map((alert) => [alert.getAttribute("data-severity"), alert.textContent]);
    expect(shown).toEqual([
      ["warning", `Bitwire lost its connection to the engine before hearing back, so the choices on the Download folder step may or may not have been saved. Check them once Bitwire reconnects.`],
    ]);
    expect(screen.getByRole("button", { name: "Try again" })).toBeTruthy();
  });
});
