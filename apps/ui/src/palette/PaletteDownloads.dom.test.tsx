import { render, screen } from "@solidjs/testing-library";
import { describe, expect, it } from "vitest";

import type { JobView } from "../engine/rpc.gen";
import { DEFAULTS } from "../settings/client";
import { person, settle, settleReads } from "../testing/user";
import type { Actions, PaletteContext } from "./commands";
import { PaletteHost } from "./PaletteHost";

const job = (id: string, name: string) => ({ id, name }) as JobView;

/** Reads wait until the test answers them, newest last. */
function pendingReads() {
  const reads: { query: string; answer: (jobs: JobView[]) => void }[] = [];
  const findDownloads: Actions["findDownloads"] = (query) => new Promise((resolve) => reads.push({ query, answer: resolve }));
  return { reads, findDownloads };
}

function mountPalette(findDownloads: Actions["findDownloads"]) {
  const none = () => Promise.resolve();
  const actions: Actions = {
    jobAction: () => undefined,
    setSpeedLimit: none,
    showJob: () => undefined,
    showView: () => undefined,
    openSettings: none,
    add: () => undefined,
    searchDownloads: () => undefined,
    findDownloads,
    pauseAll: none,
    resumeAll: none,
    patchSettings: () => undefined,
    restartEngine: () => undefined,
    checkForUpdates: none,
  };
  const context: PaletteContext = { isDimmed: false, isMac: true, selection: [], queueNames: new Map(), categoryNames: new Map(), counts: null, settings: DEFAULTS, speedLimit: { current: null, presets: [] }, actions };
  render(() => <PaletteHost context={() => context} />);
}

const options = () => screen.queryAllByRole("option").map((option) => option.textContent);

async function typeInPalette(text: string) {
  const user = person();
  await user.keyboard("{Meta>}k{/Meta}");
  settle();
  await user.keyboard(text);
  return user;
}

describe("the palette's downloads", () => {
  it("shows the answer for the text typed last, and never one for an older text", async () => {
    const { reads, findDownloads } = pendingReads();
    mountPalette(findDownloads);
    await typeInPalette("ub");

    expect(reads.map((read) => read.query)).toEqual(["u", "ub"]);
    reads[1]?.answer([job("new", "ub-new.iso")]);
    await settleReads();
    reads[0]?.answer([job("old", "u-old.iso")]);
    await settleReads();

    expect(options()).toContain("ub-new.iso");
    expect(options()).not.toContain("u-old.iso");
  });

  it("shows no row of an older text while the newer text's read is out", async () => {
    const { reads, findDownloads } = pendingReads();
    mountPalette(findDownloads);
    const user = await typeInPalette("u");
    reads[0]?.answer([job("old", "u-old.iso")]);
    await settleReads();
    expect(options()).toContain("u-old.iso");

    await user.keyboard("b");

    expect(options()).not.toContain("u-old.iso");
  });

  it("lists no download for an empty query and reads nothing", async () => {
    const { reads, findDownloads } = pendingReads();
    mountPalette(findDownloads);
    await typeInPalette(" ");

    expect(reads).toEqual([]);
  });
});
