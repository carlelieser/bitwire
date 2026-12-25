import { screen } from "@solidjs/testing-library";
import { describe, expect, it } from "vitest";

import { PROXY_REFUSAL_NAMES } from "../preview/proxyRefusalScenarios";
import { SCENARIOS } from "../preview/scenario";
import { mountMainWindow, redrawn } from "../testing/mainWindow";
import { settleReads } from "../testing/user";

const SENTENCE = "Your proxy may be the one refusing.";

/** The main window with the pane of `name`'s job open on its alert. */
async function show(name: string) {
  const window = await mountMainWindow(SCENARIOS["proxy-refusal"]);
  const jobs = (await window.engine.jobList({})).jobs;
  window.showJob(jobs.find((entry) => entry.name === name)?.id ?? "");
  await settleReads();
  await redrawn();
  return window;
}

const alert = () => screen.getByRole("alert").textContent ?? "";

describe("the detail pane of a 403 through a manual proxy", () => {
  it("adds the sentence for an http link while the mode is manual (X1)", async () => {
    await show(PROXY_REFUSAL_NAMES.http403);

    expect(alert()).toContain(`The link no longer works. ${SENTENCE}`);
  });

  it("adds none to an https link (X2)", async () => {
    await show(PROXY_REFUSAL_NAMES.https403);
    expect(alert()).not.toContain(SENTENCE);
  });

  it("adds none to a 410 (X6)", async () => {
    await show(PROXY_REFUSAL_NAMES.http410);
    expect(alert()).not.toContain(SENTENCE);
  });

  it("takes the sentence away at once when the mode becomes System or None, and back when it is manual again (X3, X4)", async () => {
    const { engine } = await show(PROXY_REFUSAL_NAMES.http403);

    await engine.settingsPatch({ "proxy.mode": "system" });
    await settleReads();
    expect(alert()).not.toContain(SENTENCE);

    await engine.settingsPatch({ "proxy.mode": "manual" });
    await settleReads();
    expect(alert()).toContain(SENTENCE);

    await engine.settingsPatch({ "proxy.mode": "none" });
    await settleReads();
    expect(alert()).not.toContain(SENTENCE);
  });

  it("reads the mode again from the new connection, so a change made while the engine was away shows (X5)", async () => {
    const { engine, reconnect } = await show(PROXY_REFUSAL_NAMES.http403);
    const read = engine.settingsGet;
    engine.settingsGet = async () => ({ ...(await read()), "proxy.mode": "none" });

    await reconnect();
    await settleReads();
    await redrawn();

    expect(alert()).not.toContain(SENTENCE);
  });
});
