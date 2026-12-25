// P-122 in the welcome flow (P3): a step's write whose connection closed
// before the engine answered may or may not have been saved. It says so in a
// warning that names the step; Try again stays, and it never says the
// settings are unchanged or that it couldn't save.

import { screen } from "@solidjs/testing-library";
import { describe, expect, it } from "vitest";

import { LinkError } from "../engine/errors";
import { chooseFolder, openFlow } from "../testing/welcomeFlow";

const isolated = (text: string) => `\u2068${text}\u2069`;

describe("a welcome step's write whose outcome is unknown", () => {
  it("names the step in a warning and keeps Try again", async () => {
    const { engine, press } = await openFlow();
    await press("Get started");
    await chooseFolder();
    engine.settingsPatch = () => Promise.reject(new LinkError({ kind: "closed", cause: "reset", outcome: "unknown" }, { generation: 1, isStale: false }));

    await press("Done");

    const shown = [...document.querySelectorAll(".welcome-refused .bw-inline-alert")].map((alert) => [alert.getAttribute("data-severity"), alert.textContent]);
    expect(shown).toEqual([
      ["warning", `Bitwire lost its connection to the engine before hearing back, so ${isolated("Downloads folder")}'s choices may or may not have been saved. Check them once Bitwire reconnects.`],
    ]);
    expect(screen.getByRole("button", { name: "Try again" })).toBeTruthy();
  });
});
