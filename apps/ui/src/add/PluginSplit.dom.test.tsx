// A batch step whose rows are more than one `job.add` takes (PLUGINS §7.5
// "Sections", FEATURES F-1.5): its section says the rows are several
// batches, and the step runs once for each with the same options.

import { cleanup, screen, within } from "@solidjs/testing-library";
import { afterEach, describe, expect, it } from "vitest";

import { person, settleReads } from "../testing/user";
import { download, MEDIA_DOC, OTHER, open, PACK, PLAIN, plan, RELEASE, RELEASES_DOC, section, sent, view } from "./pluginHarness";
import { SPLIT_NOTE } from "./pluginWords";
import type { Limits } from "./submit";

const BOTH = [view("dev.gh", "GitHub Releases"), view("dev.media", "Media Grabber")];
const DOCS = { "dev.gh": RELEASES_DOC, "dev.media": MEDIA_DOC };
const ROWS = `${RELEASE}\n${OTHER}\n${PLAIN}`;
const limited = (maxRows: number): Limits => ({ maxRows, maxBytes: 1024 * 1024, maxIds: 1_000 });
const shared = () => section("GitHub Releases options for 3 rows");

afterEach(cleanup);

describe("a batch step over more rows than one add takes", () => {
  it("says the rows are several batches, and sends each call the section's options", async () => {
    const opened = await open(ROWS, BOTH, DOCS, { limits: limited(2) });
    await plan(opened, () => [PACK]);

    expect(within(shared()).getByText(`Applies to 3 rows. ${SPLIT_NOTE}`).id).toBe(shared().getAttribute("aria-describedby"));
    await person().click(download());
    await settleReads();

    const calls = sent(opened.calls);
    expect(calls.map((call) => call.inputs.length)).toEqual([2, 1]);
    expect(calls.map((call) => call.options["stepOptions"])).toEqual([{ "plugin:dev.gh/pack": { level: 5 } }, { "plugin:dev.gh/pack": { level: 5 } }]);
  });

  it("says nothing of batches while the rows fit in one call", async () => {
    const opened = await open(ROWS, BOTH, DOCS, { limits: limited(3) });
    await plan(opened, () => [PACK]);

    expect(within(shared()).getByText("Applies to 3 rows")).toBeTruthy();
    expect(screen.queryByText(SPLIT_NOTE, { exact: false })).toBeNull();
  });
});
