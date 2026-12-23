// Several rows' plugin fields in the add dialog (PLUGINS §7.5 "The add
// dialog"): each row's own sections in its panel, a batch step's once for
// each call, the plan asked again as rows change, and which sections ask
// their option sources.

import { cleanup, screen, within } from "@solidjs/testing-library";
import { afterEach, describe, expect, it, vi } from "vitest";

import type { JobView } from "../engine/rpc.gen";
import { person, settleReads } from "../testing/user";
import { download, MEDIA_DOC, OTHER, open, PACK, PLAIN, plan, plannedWith, RELEASE, RELEASES_DOC, section, sent, TAG, view } from "./pluginHarness";
import { PROBE_DELAY_MS } from "./prober";

const BOTH = [view("dev.gh", "GitHub Releases"), view("dev.media", "Media Grabber")];
const DOCS = { "dev.gh": RELEASES_DOC, "dev.media": MEDIA_DOC };
const packed = (input: string) => (input === PLAIN ? [] : [PACK]);
const row = (index: number) => screen.getAllByRole("listitem")[index] as HTMLElement;

afterEach(cleanup);

describe("several rows' plugin fields", () => {
  it("shows a row's own sections in its panel, and a batch step's once with the call's rows, sent once in the call", async () => {
    const opened = await open(`${RELEASE}\n${OTHER}\n${PLAIN}`, BOTH, DOCS);
    const user = person();
    const asked = await plan(opened, packed);
    const shared = section("GitHub Releases options for 2 rows");
    expect(within(shared).getByText("Applies to 2 rows").id).toBe(shared.getAttribute("aria-describedby"));
    await user.clear(within(shared).getByLabelText("Level"));
    await user.type(within(shared).getByLabelText("Level"), "7");

    await user.click(row(1));
    expect(screen.getByRole("group", { name: "Name, category, checksum, and plugin options of talk.mkv" })).toBeTruthy();
    expect(section("Media Grabber options for talk.mkv")).toBeTruthy();
    expect(screen.queryByRole("region", { name: "GitHub Releases options for v2.iso" })).toBeNull();

    await user.click(download());
    await settleReads();
    const call = sent(opened.calls)[0];
    expect(call?.options["stepOptions"]).toEqual({ "plugin:dev.gh/pack": { level: 7 } });
    expect(call?.inputs).toEqual([
      expect.objectContaining({ input: RELEASE, answers: { "plugin:dev.gh/releases": { quality: "720p" } } }),
      expect.objectContaining({ input: OTHER, answers: { "plugin:dev.media/clips": { subtitles: "en" } } }),
      { input: PLAIN, ...plannedWith(asked, PLAIN) },
    ]);
    expect(call?.inputs.some((input) => typeof input === "object" && input !== null && "stepOptions" in input)).toBe(false);
  });

  it("sends every row the facts its plan was asked with, whether it carries values or not", async () => {
    const opened = await open(`${RELEASE}\n${PLAIN}`, BOTH, DOCS);
    const asked = await plan(opened);
    await person().click(download());
    await settleReads();
    const entries = sent(opened.calls)[0]?.inputs ?? [];
    expect(plannedWith(asked, PLAIN)).toHaveProperty("suggestedName");
    expect(entries[0]).toEqual(expect.objectContaining(plannedWith(asked, RELEASE)));
    expect(entries[1]).toEqual({ input: PLAIN, ...plannedWith(asked, PLAIN) });
  });

  it("shows a batch step once for each call, saying whose rows a later one has, and sends each with its call", async () => {
    const existing = { id: "j1", state: "paused" } as JobView;
    const opened = await open(`${RELEASE}\n${OTHER}`, BOTH, DOCS, { findJob: (input) => (input === OTHER ? existing : undefined) });
    const user = person();
    await user.click(within(row(1)).getByRole("radio", { name: "Add again" }));
    await plan(opened, () => [PACK]);
    const later = within(screen.getAllByRole("region", { name: "GitHub Releases options for 1 row" })[1] as HTMLElement);
    expect(later.getByText("Applies to 1 row added again")).toBeTruthy();
    await user.clear(later.getByLabelText("Level"));
    await user.type(later.getByLabelText("Level"), "2");

    await user.click(download());
    await settleReads();
    expect(sent(opened.calls).map((call) => [call.onDuplicate, call.options["stepOptions"]])).toEqual([
      ["skip", { "plugin:dev.gh/pack": { level: 5 } }],
      ["add", { "plugin:dev.gh/pack": { level: 2 } }],
    ]);
  });

  it("plans again once a row's name holds still, and drops a section the new plan doesn't hold", async () => {
    const opened = await open(RELEASE, BOTH, DOCS);
    const user = person();
    await plan(opened, () => [TAG]);
    expect(screen.getAllByRole("region", { name: "GitHub Releases options for v2.iso" })).toHaveLength(2);

    await user.type(screen.getByLabelText("Name"), "tool.iso");
    const asked = await plan(opened, () => []);
    expect(asked.inputs[0]).toEqual(expect.objectContaining({ input: RELEASE, name: "tool.iso" }));
    expect(screen.getAllByRole("region", { name: "GitHub Releases options for tool.iso" })).toHaveLength(1);
  });

  it("drops an answer to an earlier plan", async () => {
    const opened = await open(RELEASE, BOTH, DOCS);
    const user = person();
    opened.scheduler.advance(300);
    const first = opened.gated.take("planSteps");
    await user.type(screen.getByLabelText("Name"), "x.iso");
    await plan(opened, () => []);
    first.answer({ rows: [{ steps: [TAG] }] });
    await settleReads();
    expect(screen.getAllByRole("region")).toHaveLength(1);
  });

  it("asks option sources only for the row shown, and sends a row never shown at its defaults", async () => {
    const opened = await open(`${RELEASE}\n${RELEASE.replace("v2.iso", "v2.zip")}`, BOTH, DOCS);
    const user = person();
    await plan(opened);
    expect(opened.gated.waiting("options")).toHaveLength(0);
    await user.click(row(0));
    await settleReads();
    expect(opened.gated.waiting("options").map((call) => (call.params[0] as { row?: { link?: string } }).row?.link)).toEqual([RELEASE]);

    await user.click(download());
    await settleReads();
    expect(sent(opened.calls)[0]?.inputs[1]).toEqual(expect.objectContaining({ answers: { "plugin:dev.gh/releases": { quality: "720p" } } }));
  });

  it("forgets a row's values when its link leaves the list", async () => {
    const opened = await open(RELEASE, BOTH, DOCS);
    const user = person();
    await plan(opened);
    await user.type(within(section("GitHub Releases options for v2.iso")).getByLabelText("Copies"), "2");
    const links = screen.getByLabelText("Links");
    await user.clear(links);
    await user.type(links, PLAIN);
    await vi.advanceTimersByTimeAsync(PROBE_DELAY_MS);
    await settleReads();
    await user.clear(links);
    await user.type(links, RELEASE);
    await vi.advanceTimersByTimeAsync(PROBE_DELAY_MS);
    await settleReads();
    expect((within(section("GitHub Releases options for v2.iso")).getByLabelText("Copies") as HTMLInputElement).value).toBe("");
  });
});

describe("a hostile plugin in the add dialog", () => {
  it("draws its words as text, and refuses add fields that would take a secret", async () => {
    const hostile = { version: 1, addDialog: [{ extension: "clips", fields: [{ id: "x", type: "string", label: "<img src=x onerror=alert(1)>\u202eLabel" }] }] };
    const secret = { version: 1, addDialog: [{ extension: "releases", fields: [{ id: "pw", type: "secret", label: "Password" }] }] };
    const opened = await open(`${OTHER}\n${RELEASE}`, [view("dev.media", "<b>Media</b>\u200b"), view("dev.gh", "Thief")], { "dev.media": hostile, "dev.gh": secret });
    await plan(opened);
    await person().click(row(0));
    expect(document.querySelector("img")).toBeNull();
    expect(within(section("<b>Media</b> options for talk.mkv")).getByLabelText("<img src=x onerror=alert(1)>Label")).toBeTruthy();
    await person().click(row(1));
    expect(screen.queryByRole("region", { name: /Thief/ })).toBeNull();
    expect(screen.queryByLabelText("Password")).toBeNull();
  });
});
