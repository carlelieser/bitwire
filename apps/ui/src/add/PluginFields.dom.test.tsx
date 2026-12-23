// The add dialog's plugin fields (PLUGINS §7.5 "The add dialog"). The gated
// gateway decides when the list, each description, and each option source
// answer; option sources wait on the manual scheduler; the probe is the fake
// engine's, and the probe's plugin fields come from the test.

import { cleanup, render, screen, within } from "@solidjs/testing-library";
import { describe, expect, it } from "vitest";

import type { ErrorData, JobView, ProbeResult } from "../engine/rpc.gen";
import { EngineError } from "../engine/errors";
import { PluginsProvider } from "../plugins/context";
import type { PluginView, ProbePluginFields } from "../plugins/wire";
import { fakeApi, type Intercept } from "../request/fakeApi";
import { GatedPlugins } from "../testing/gatedPlugins";
import { ManualScheduler } from "../testing/manualScheduler";
import { person, settleReads } from "../testing/user";
import { AddDialog } from "./AddDialog";

const RELEASE = "https://github.com/acme/tool/releases/tag/v2.iso";
const OTHER = "https://media.example/clips/talk.mkv";
const PLAIN = "https://files.example/plain.zip";

const view = (id: string, name: string, status: PluginView["status"] = "enabled"): PluginView => ({ id, name, version: "1", description: "", status, isSideloaded: false, hasUi: true, capabilities: [] });

const RELEASES_DOC = {
  version: 1,
  addDialog: [
    {
      extension: "releases",
      fields: [
        { id: "quality", type: "select", label: "Quality", options: ["1080p", "720p"], default: "720p" },
        { id: "asset", type: "select", label: "Asset", optionsFrom: "assets" },
        { id: "count", type: "number", label: "Copies", min: 1, max: 3 },
        { id: "disc", type: "bool", label: "Disc image only", visibleWhen: "job.ext == 'iso'" },
      ],
    },
  ],
  stepOptions: [{ extension: "pack", fields: [{ id: "level", type: "number", label: "Level", min: 0, max: 9, default: 5 }] }],
};

const MEDIA_DOC = { version: 1, addDialog: [{ extension: "clips", fields: [{ id: "subtitles", type: "string", label: "Subtitles", default: "en" }] }] };

const PROBED: Readonly<Record<string, ProbePluginFields>> = {
  "v2.iso": { plugin: { id: "gh", extension: "releases" }, steps: [{ pluginId: "gh", extension: "pack", scope: "batch" }] },
  "v2.zip": { plugin: { id: "gh", extension: "releases" } },
  "talk.mkv": { plugin: { id: "media", extension: "clips" }, steps: [{ pluginId: "gh", extension: "pack", scope: "batch" }] },
};

interface Opened {
  gated: GatedPlugins;
  scheduler: ManualScheduler;
  calls: [string, unknown][];
  added: JobView[][];
}

async function open(initial: string, plugins: PluginView[], docs: Record<string, unknown>, intercept?: Intercept): Promise<Opened> {
  const gated = new GatedPlugins();
  gated.probed = (probe: ProbeResult) => PROBED[probe.suggestedName ?? ""] ?? {};
  const scheduler = new ManualScheduler();
  const { api, calls, transport } = await fakeApi("all", intercept);
  const added: JobView[][] = [];
  render(() => (
    <PluginsProvider gateway={gated.gateway} scheduler={scheduler}>
      <AddDialog api={api} transport={transport} initial={initial} findJob={() => undefined} sizeBase={1000} isMac={false} onClose={() => undefined} onAdded={(jobs) => added.push(jobs)} chooseFolder={async () => null} />
    </PluginsProvider>
  ));
  gated.take("list").answer({ plugins, canSideload: false });
  await settleReads();
  while (gated.waiting("ui").length > 0) {
    const call = gated.take("ui");
    const id = call.params[0] as string;
    call.answer({ id, document: docs[id] });
    gated.take("getSettings").answer({ values: {} });
  }
  await settleReads();
  return { gated, scheduler, calls, added };
}

const download = () => screen.getByRole("button", { name: "Download" }) as HTMLButtonElement;
const sent = (calls: [string, unknown][]) => calls.filter(([method]) => method === "job.add").map(([, params]) => params as { inputs: unknown[] });
/** The plugin's first section: a row's own, which comes before any its batch steps share. */
const section = (plugin: string) => screen.getAllByRole("region", { name: `From ${plugin}` })[0] as HTMLElement;
const lastSection = (plugin: string) => screen.getAllByRole("region", { name: `From ${plugin}` }).at(-1) as HTMLElement;

async function choose(user: ReturnType<typeof person>, region: HTMLElement, label: string, choice: string) {
  await user.click(within(region).getByLabelText(label));
  await user.click(screen.getByRole("option", { name: choice }));
  await settleReads();
}

async function choicesOf(user: ReturnType<typeof person>, region: HTMLElement, label: string): Promise<string[]> {
  await user.click(within(region).getByLabelText(label));
  const names = within(screen.getByRole("listbox")).getAllByRole("option").map((option) => option.textContent ?? "");
  await user.keyboard("{Escape}");
  return names;
}

describe("plugin fields in the add dialog", () => {
  it("shows a row's resolver fields under the plugin's name and sends their values with the add", async () => {
    const { calls } = await open(RELEASE, [view("gh", "GitHub Releases")], { gh: RELEASES_DOC });
    const user = person();
    const fields = section("GitHub Releases");
    expect(within(fields).getByLabelText("Quality")).toBeTruthy();
    expect(within(fields).getByRole("switch", { name: "Disc image only" })).toBeTruthy();

    await choose(user, fields, "Quality", "1080p");
    await user.click(download());
    await settleReads();

    expect(sent(calls)[0]?.inputs).toEqual([{ input: RELEASE, answers: { gh: { quality: "1080p" } }, stepOptions: { "plugin:gh/pack": { level: 5 } } }]);
  });

  it("shows a field whose predicate reads the row only for the rows it holds for", async () => {
    await open(RELEASE.replace("v2.iso", "v2.zip"), [view("gh", "GitHub Releases")], { gh: RELEASES_DOC });
    expect(within(section("GitHub Releases")).getByLabelText("Quality")).toBeTruthy();
    expect(within(section("GitHub Releases")).queryByRole("switch", { name: "Disc image only" })).toBeNull();
  });

  it("asks an option source once its values settle, and drops an answer to an older question", async () => {
    const { gated, scheduler } = await open(RELEASE, [view("gh", "GitHub Releases")], { gh: RELEASES_DOC });
    const user = person();
    const first = gated.take("options");
    expect(first.params[0]).toEqual({ id: "gh", fieldId: "asset", settings: { quality: "720p" } });

    await choose(user, section("GitHub Releases"), "Quality", "1080p");
    expect(gated.waiting("options")).toHaveLength(0);
    scheduler.advance(299);
    expect(gated.waiting("options")).toHaveLength(0);
    scheduler.advance(1);
    const second = gated.take("options");
    expect(second.params[0]).toEqual({ id: "gh", fieldId: "asset", settings: { quality: "1080p" } });
    first.answer({ choices: [{ value: "old.iso", label: "Old" }] });
    await settleReads();
    expect(within(section("GitHub Releases")).getByText("Loading choices…")).toBeTruthy();
    second.answer({ choices: [{ value: "new.iso", label: "New" }] });
    await settleReads();
    expect(await choicesOf(user, section("GitHub Releases"), "Asset")).toEqual(["Choose…", "New"]);
  });

  it("disables Download for a value the field refuses and says so in the row", async () => {
    const { calls } = await open(RELEASE, [view("gh", "GitHub Releases")], { gh: RELEASES_DOC });
    const user = person();
    await user.type(within(section("GitHub Releases")).getByLabelText("Copies"), "7");
    await settleReads();
    expect(screen.getByText("Enter 3 or less.")).toBeTruthy();
    expect(within(screen.getByRole("listitem")).getByText("Options not valid")).toBeTruthy();
    expect(within(screen.getByRole("listitem")).getByText("See GitHub Releases")).toBeTruthy();
    expect(download().disabled).toBe(true);
    await user.keyboard("{Enter}");
    expect(sent(calls)).toEqual([]);
  });

  it("shows the engine's refusal under the row's field until it is edited", async () => {
    const refuse: Intercept = (method) =>
      method === "job.add" ? new EngineError({ code: 1104, message: "Quality 1080p is not offered for this release", data: { kind: "invalid_input", path: 'inputs[0].answers["gh"]["quality"]' } as ErrorData }) : undefined;
    const { added } = await open(RELEASE, [view("gh", "GitHub Releases")], { gh: RELEASES_DOC }, refuse);
    const user = person();
    await user.click(download());
    await settleReads();
    expect(within(section("GitHub Releases")).getByText("Quality 1080p is not offered for this release")).toBeTruthy();
    expect(within(screen.getByRole("listitem")).getByText("Options refused")).toBeTruthy();
    expect(download().disabled).toBe(true);
    expect(screen.queryByRole("button", { name: "Retry" })).toBeNull();

    await choose(user, section("GitHub Releases"), "Quality", "1080p");
    expect(screen.queryByText("Quality 1080p is not offered for this release")).toBeNull();
    expect(download().disabled).toBe(false);
    expect(added).toEqual([]);
  });

  it("shows each row's own plugin in its panel and a batch step's fields once for every row that runs it", async () => {
    const { calls } = await open(`${RELEASE}\n${OTHER}\n${PLAIN}`, [view("gh", "GitHub Releases"), view("media", "Media Grabber")], { gh: RELEASES_DOC, media: MEDIA_DOC });
    const user = person();
    const shared = lastSection("GitHub Releases");
    expect(within(shared).getByText("Applies to 2 rows")).toBeTruthy();
    await user.clear(within(shared).getByLabelText("Level"));
    await user.type(within(shared).getByLabelText("Level"), "7");

    await user.click(screen.getAllByRole("listitem")[1] as HTMLElement);
    expect(screen.getByRole("region", { name: "From Media Grabber" })).toBeTruthy();
    expect(screen.getAllByRole("region", { name: "From GitHub Releases" })).toHaveLength(1);

    await user.click(download());
    await settleReads();
    expect(sent(calls)[0]?.inputs).toEqual([
      { input: RELEASE, answers: { gh: { quality: "720p" } }, stepOptions: { "plugin:gh/pack": { level: 7 } } },
      { input: OTHER, answers: { media: { subtitles: "en" } }, stepOptions: { "plugin:gh/pack": { level: 7 } } },
      PLAIN,
    ]);
  });

  it("shows nothing of a plugin that is turned off, says so in the row, and sends nothing for it", async () => {
    const { calls } = await open(RELEASE, [view("gh", "GitHub Releases", "disabled")], { gh: RELEASES_DOC });
    const user = person();
    expect(screen.queryByRole("region")).toBeNull();
    expect(screen.getByText("GitHub Releases is turned off, so its options aren't used.")).toBeTruthy();
    await user.click(download());
    await settleReads();
    expect(sent(calls)[0]?.inputs).toEqual([RELEASE]);
  });

  it("adds with Enter from a plugin's text field, as from the dialog's own", async () => {
    const { calls } = await open(OTHER, [view("media", "Media Grabber")], { media: MEDIA_DOC });
    const user = person();
    const subtitles = within(section("Media Grabber")).getByLabelText("Subtitles");
    await user.clear(subtitles);
    await user.type(subtitles, "de{Enter}");
    await settleReads();
    expect(sent(calls)[0]?.inputs).toEqual([{ input: OTHER, answers: { media: { subtitles: "de" } } }]);
  });
});

describe("the add dialog without plugins", () => {
  async function shown(withProvider: boolean) {
    const { api, calls, transport } = await fakeApi("all");
    const dialog = () => <AddDialog api={api} transport={transport} initial={`${RELEASE}\n${PLAIN}`} findJob={() => undefined} sizeBase={1000} isMac={false} onClose={() => undefined} onAdded={() => undefined} chooseFolder={async () => null} />;
    render(() => (withProvider ? <PluginsProvider>{dialog()}</PluginsProvider> : dialog()));
    await settleReads();
    const user = person();
    await user.click(screen.getAllByRole("listitem")[0] as HTMLElement);
    // The component library numbers its ids per page, so they are left out.
    const page = document.body.innerHTML.replace(/cl-\d+/g, "cl");
    await user.click(download());
    await settleReads();
    cleanup();
    return { page, sent: sent(calls) };
  }

  it("is the dialog a window without plugins draws, and adds the same", async () => {
    const engine = await shown(true);
    const none = await shown(false);
    expect(engine.page).toBe(none.page);
    expect(engine.page).not.toContain("add-plugin");
    expect(engine.sent).toEqual([{ inputs: [RELEASE, PLAIN], options: { queue: "q-default" }, onDuplicate: "skip" }]);
    expect(none.sent).toEqual(engine.sent);
  });
});

describe("a hostile plugin in the add dialog", () => {
  it("draws its words as text, and refuses add fields that would take a secret", async () => {
    const hostile = { version: 1, addDialog: [{ extension: "clips", fields: [{ id: "x", type: "string", label: "<img src=x onerror=alert(1)>\u202eLabel" }] }] };
    const secret = { version: 1, addDialog: [{ extension: "releases", fields: [{ id: "pw", type: "secret", label: "Password" }] }] };
    await open(`${OTHER}\n${RELEASE}`, [view("media", "<b>Media</b>\u200b"), view("gh", "Thief")], { media: hostile, gh: secret });
    await person().click(screen.getAllByRole("listitem")[0] as HTMLElement);
    expect(document.querySelector("img")).toBeNull();
    const fields = screen.getByRole("region", { name: "From <b>Media</b>" });
    expect(within(fields).getByLabelText("<img src=x onerror=alert(1)>Label")).toBeTruthy();
    await person().click(screen.getAllByRole("listitem")[1] as HTMLElement);
    expect(screen.queryByRole("region", { name: "From Thief" })).toBeNull();
    expect(screen.queryByLabelText("Password")).toBeNull();
  });
});
