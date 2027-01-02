// One row's plugin fields: its resolver's answers and its planned steps' options, what they send, and
// what holds Download back.

import { cleanup, screen, within } from "@solidjs/testing-library";
import { afterEach, describe, expect, it } from "vitest";

import type { ErrorData } from "../engine/rpc.gen";
import { EngineError } from "../engine/errors";
import type { Intercept } from "../request/fakeApi";
import { isUnavailable, person, settleReads } from "../testing/user";
import { wholeText } from "../testing/wholeText";
import { choose, describeAll, download, MEDIA_DOC, OTHER, open, plan, plannedWith, RELEASE, RELEASES_DOC, section, sectionCount, sent, TAG, view } from "./pluginHarness";
import { PLAN_DELAY_MS } from "./plan";
import { DESCRIPTION_WAIT_MS } from "./pluginWait";

const GH = [view("dev.gh", "GitHub Releases")];
const DOCS = { "dev.gh": RELEASES_DOC };
const ANSWERS = "GitHub Releases options for v2.iso";

afterEach(cleanup);

describe("a row's plugin fields", () => {
  it("shows the probe's resolver and the planned step, and sends each under its extension's full key", async () => {
    const opened = await open(RELEASE, GH, DOCS);
    const user = person();
    const asked = await plan(opened, () => [TAG]);
    expect(asked.inputs).toEqual([expect.objectContaining({ input: RELEASE })]);
    expect(within(section(ANSWERS)).getByRole("switch", { name: "Disc image only" })).toBeTruthy();

    await choose(user, section(ANSWERS), "Quality", "1080p");
    await user.type(within(screen.getAllByRole("region", { name: ANSWERS })[1] as HTMLElement).getByLabelText(/Label/), "nightly");
    await user.click(download());
    await settleReads();

    expect(sent(opened.calls)[0]?.inputs).toEqual([
      expect.objectContaining({ input: RELEASE, answers: { "plugin:dev.gh/releases": { quality: "1080p" } }, stepOptions: { "plugin:dev.gh/tag": { label: "nightly" } }, suggestedName: "v2.iso" }),
    ]);
  });

  it("shows a field whose predicate reads the row only for the rows it holds for", async () => {
    const opened = await open(RELEASE.replace("v2.iso", "v2.zip"), GH, DOCS);
    await plan(opened);
    expect(within(section("GitHub Releases options for v2.zip")).getByLabelText("Quality")).toBeTruthy();
    expect(within(section("GitHub Releases options for v2.zip")).queryByRole("switch", { name: "Disc image only" })).toBeNull();
  });

  it("asks an option source with its surface and the row's link, once its values settle", async () => {
    const opened = await open(RELEASE, GH, DOCS);
    await plan(opened);
    const first = opened.gated.take("options");
    expect(first.params[0]).toEqual({ id: "dev.gh", fieldId: "asset", surface: "addDialog/releases", row: expect.objectContaining({ link: RELEASE }), settings: { quality: "720p" } });
  });

  it("says a required value is missing only once it is edited or Download is pressed", async () => {
    const opened = await open(RELEASE, GH, DOCS);
    const user = person();
    await plan(opened, () => [TAG]);
    expect(screen.queryByText("Enter a value.")).toBeNull();
    expect(within(screen.getByRole("listitem")).queryByText("Options not valid")).toBeNull();

    await user.click(download());
    await settleReads();
    expect(screen.getByText("Enter a value.")).toBeTruthy();
    expect(within(screen.getByRole("listitem")).getByText("Options not valid")).toBeTruthy();
    expect(sent(opened.calls)).toEqual([]);
  });

  it("disables Download for a value the field refuses and says so in the row", async () => {
    const opened = await open(RELEASE, GH, DOCS);
    const user = person();
    await plan(opened);
    await user.type(within(section(ANSWERS)).getByLabelText("Copies"), "7");
    await settleReads();
    expect(screen.getByText("Enter 3 or less.")).toBeTruthy();
    expect(within(screen.getByRole("listitem")).getByText(wholeText("See GitHub Releases"))).toBeTruthy();
    expect(isUnavailable(download())).toBe(true);
  });

  it("shows the engine's refusal under the row's field until it is edited", async () => {
    const intercept: Intercept = (method) =>
      method === "job.add" ? new EngineError({ code: 1104, message: "Quality 1080p is not offered", data: { kind: "invalid_input", path: 'inputs[0].answers["plugin:dev.gh/releases"]["quality"]' } as ErrorData }) : undefined;
    const opened = await open(RELEASE, GH, DOCS, { intercept });
    const user = person();
    await plan(opened);
    await user.click(download());
    await settleReads();
    expect(within(section(ANSWERS)).getByText("Quality 1080p is not offered")).toBeTruthy();
    expect(within(screen.getByRole("listitem")).getByText("Options refused")).toBeTruthy();
    expect(isUnavailable(download())).toBe(true);

    await choose(user, section(ANSWERS), "Quality", "1080p");
    expect(screen.queryByText("Quality 1080p is not offered")).toBeNull();
    expect(isUnavailable(download())).toBe(false);
  });

  it("probes and plans a row again when the engine refuses a whole set", async () => {
    const intercept: Intercept = (method) =>
      method === "job.add" ? new EngineError({ code: 1104, message: "That resolver no longer comes first", data: { kind: "invalid_input", path: 'inputs[0].answers["plugin:dev.gh/releases"]' } as ErrorData }) : undefined;
    const opened = await open(RELEASE, GH, DOCS, { intercept });
    const user = person();
    await plan(opened);
    const probes = () => opened.calls.filter(([method]) => method === "job.probe").length;
    const before = probes();
    await user.click(download());
    await settleReads();
    expect(probes()).toBe(before + 1);
    await plan(opened);
    expect(screen.queryByText("That resolver no longer comes first")).toBeNull();
  });

  it("adds with Enter from a plugin's text field, as from the dialog's own", async () => {
    const opened = await open(OTHER, [view("dev.media", "Media Grabber")], { "dev.media": MEDIA_DOC });
    const user = person();
    await plan(opened);
    const subtitles = within(section("Media Grabber options for talk.mkv")).getByLabelText("Subtitles");
    await user.clear(subtitles);
    await user.type(subtitles, "de{Enter}");
    await settleReads();
    expect(sent(opened.calls)[0]?.inputs).toEqual([expect.objectContaining({ input: OTHER, answers: { "plugin:dev.media/clips": { subtitles: "de" } } })]);
  });
});

describe("plugins a row names but can't show", () => {
  it("says a plugin that is turned off isn't used, and sends nothing for it", async () => {
    const opened = await open(RELEASE, [view("dev.gh", "GitHub Releases", "disabled")], DOCS);
    const asked = await plan(opened);
    expect(sectionCount()).toBe(0);
    expect(screen.getByText(wholeText("GitHub Releases is turned off, so its options aren't used."))).toBeTruthy();
    await person().click(download());
    await settleReads();
    expect(sent(opened.calls)[0]?.inputs).toEqual([{ input: RELEASE, key: expect.any(String), ...plannedWith(asked, RELEASE) }]);
  });

  it("sends no probed facts when the engine has no plugins, as nothing is planned", async () => {
    const opened = await open(RELEASE, [], {});
    opened.scheduler.advance(PLAN_DELAY_MS);
    await person().click(download());
    await settleReads();
    expect(opened.gated.waiting("planSteps")).toEqual([]);
    expect(sent(opened.calls)[0]?.inputs).toEqual([{ input: RELEASE, key: expect.any(String) }]);
  });

  it("says a running plugin's refused description leaves it at its defaults, and never that it is off", async () => {
    const secret = { version: 1, addDialog: [{ extension: "releases", fields: [{ id: "pw", type: "secret", label: "Password" }] }] };
    const opened = await open(RELEASE, GH, { "dev.gh": secret });
    await plan(opened);
    expect(screen.queryByLabelText("Password")).toBeNull();
    expect(screen.getByText(wholeText("GitHub Releases's options can't be shown, so its defaults are used."))).toBeTruthy();
    expect(screen.queryByText(/is turned off/)).toBeNull();
  });

  it("holds Download for a description still coming, at most 5 s, then says so, and adds on the next press", async () => {
    const opened = await open(RELEASE, GH, DOCS, { held: ["dev.gh"] });
    const user = person();
    const asked = await plan(opened);
    await user.click(download());
    await settleReads();
    opened.scheduler.advance(DESCRIPTION_WAIT_MS - 1);
    await settleReads();
    expect(sent(opened.calls)).toEqual([]);
    opened.scheduler.advance(1);
    await settleReads();
    expect(sent(opened.calls)).toEqual([]);
    expect(screen.getByText(wholeText("GitHub Releases's options haven't loaded, so its defaults will be used."))).toBeTruthy();

    await user.click(download());
    await settleReads();
    expect(sent(opened.calls)[0]?.inputs).toEqual([{ input: RELEASE, key: expect.any(String), ...plannedWith(asked, RELEASE) }]);
  });

  it("stops waiting for a description when the dialog closes", async () => {
    const opened = await open(RELEASE, GH, DOCS, { held: ["dev.gh"] });
    await plan(opened);
    const before = opened.scheduler.pending;
    await person().click(download());
    await settleReads();
    expect(opened.scheduler.pending).toBe(before + 1);
    cleanup();
    expect(opened.scheduler.pending).toBe(0);
  });

  it("adds with the sections a description brings when it comes within the wait", async () => {
    const opened = await open(RELEASE, GH, DOCS, { held: ["dev.gh"] });
    const user = person();
    await plan(opened);
    await user.click(download());
    await settleReads();
    expect(sent(opened.calls)).toEqual([]);
    await describeAll(opened.gated, DOCS);
    expect(sent(opened.calls)[0]?.inputs).toEqual([expect.objectContaining({ input: RELEASE, answers: { "plugin:dev.gh/releases": { quality: "720p" } } })]);
  });
});
