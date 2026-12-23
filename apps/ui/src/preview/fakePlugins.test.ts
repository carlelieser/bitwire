// The preview's plugins: every document checks as the engine's would, and
// between them they use all of PLUGINS §7. Time is fake.

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import sharedCases from "../../../../api/plugin-ui-cases.json";
import { fieldOf } from "../plugins/decodeFields";
import { checkDescription, checkForm } from "../plugins/decode";
import { effectsOf } from "../plugins/effects";
import type { PluginChangedEvent } from "../plugins/wire";
import { FakeEngine } from "./engine";
import { FakePlugins } from "./fakePlugins";
import { BROKEN, BROKEN_DOC, GITHUB, GITHUB_DOC, hostileDoc, MIRROR_QUESTION, MIRRORS_DOC, NTFY, NTFY_DOC, RELEASE_NOTES, TORRENT } from "./pluginDocs";
import { ACTION_EFFECTS } from "./pluginList";
import { PACKAGE_PATHS, PACKAGES } from "./pluginPackages";
import { SCENARIOS } from "./scenario";
import { readSettings } from "./settingsRead";

const NOW = 1_800_000_000;

beforeEach(() => vi.useFakeTimers());
afterEach(() => vi.useRealTimers());

const DOCUMENTS = [GITHUB_DOC, NTFY_DOC, MIRRORS_DOC, hostileDoc()];
const FIELD_TYPES = ["string", "text", "number", "bool", "select", "multiselect", "list", "map", "secret", "url", "path", "button", "info"];
const OPERATORS = ["==", "!=", "<", ">", "<=", ">=", "=~", "&&", "||", "!", "("];

/** The call's answer once the fake's delay has passed; a refusal is held until then, not left unhandled. */
async function answered<T>(call: Promise<T>): Promise<T> {
  const settled = call.then(
    (value) => ({ isAnswered: true as const, value }),
    (error: unknown) => ({ isAnswered: false as const, error }),
  );
  await vi.runAllTimersAsync();
  const outcome = await settled;
  if (!outcome.isAnswered) {
    throw outcome.error;
  }
  return outcome.value;
}

describe("the preview's plugin documents", () => {
  it("all check, but the one meant to be refused", () => {
    expect(DOCUMENTS.map((document) => checkDescription(document).isValid)).toEqual([true, true, true, true]);
    expect(checkDescription(BROKEN_DOC).isValid).toBe(false);
    expect([checkForm(MIRROR_QUESTION).isValid, checkForm(RELEASE_NOTES).isValid]).toEqual([true, true]);
  });

  it("use every field type, every predicate operator, and every element", () => {
    const fields = DOCUMENTS.flatMap((document) => (checkDescription(document).isValid ? (checkDescription(document) as { value: { settings: { type: string }[] } }).value.settings : []));
    expect(new Set(fields.map((field) => field.type))).toEqual(new Set(FIELD_TYPES));
    const text = JSON.stringify(DOCUMENTS);
    expect(OPERATORS.filter((operator) => !text.includes(operator))).toEqual([]);
    expect(Object.keys(GITHUB_DOC)).toEqual(expect.arrayContaining(["groups", "settings", "columns", "jobPanels", "contextActions", "globalActions", "signInAction"]));
  });

  it("place one action in the tray, which asks before it opens its link", async () => {
    const checked = checkDescription(GITHUB_DOC);
    const placed = checked.isValid ? checked.value.globalActions.filter((action) => action.placement === "tray") : [];
    expect(placed.map((action) => action.label)).toEqual(["Open the releases page"]);
    const answer = await answered(new FakePlugins().invoke({ id: GITHUB, actionId: "open-releases", jobIds: [], values: {} }));
    expect(effectsOf(answer.effects)).toEqual([{ kind: "openUrl", url: "https://github.com/bitwire/bitwire/releases" }]);
  });

  it("answer with every effect between them, and one the client refuses", async () => {
    const plugins = new FakePlugins();
    const special = await Promise.all([answered(plugins.invoke({ id: GITHUB, actionId: "release-notes", jobIds: [], values: {} })), answered(plugins.invoke({ id: GITHUB, actionId: "sign-in", jobIds: [], values: {} })), answered(plugins.invoke({ id: GITHUB, actionId: "show-latest", jobIds: ["gh1"], values: {} }))]);
    const effects = [...Object.values(ACTION_EFFECTS), ...special.map((answer) => answer.effects)].flatMap((list) => effectsOf(list));
    expect(new Set(effects.map((effect) => effect.kind))).toEqual(new Set(["showToast", "copyText", "openUrl", "revealJob", "showForm", "beginSignIn", "refresh", "refused"]));
  });
});

describe("FakePlugins", () => {
  it("lists a plugin in each status, and the broken one's description", async () => {
    const plugins = new FakePlugins();
    const list = await answered(plugins.list());
    expect(new Set(list.plugins.map((plugin) => plugin.status))).toEqual(new Set(["enabled", "disabled", "faulted", "blocklisted"]));
    expect((await answered(plugins.ui(BROKEN))).document).toEqual(BROKEN_DOC);
  });

  it("offers a release's assets for the platform asked with and the version the row's link names", async () => {
    const plugins = new FakePlugins();
    const row = { link: "https://github.com/bitwire/bitwire/releases/download/v2.4.1/bitwire.dmg" };
    const choices = (await answered(plugins.options({ id: GITHUB, fieldId: "asset", surface: "addDialog/releases", row, settings: { platform: "macos" } }))).choices;
    expect(choices.map((choice) => choice.value)).toEqual(["bitwire-2.4.1-universal.dmg", "bitwire-2.4.1-universal.pkg"]);
  });

  it("fails its first option question and its first test, so Retry can be seen", async () => {
    const plugins = new FakePlugins();
    await expect(answered(plugins.options({ id: GITHUB, fieldId: "repo", surface: "settings", settings: { owner: "ada" } }))).rejects.toThrow("rate limiting");
    expect((await answered(plugins.options({ id: GITHUB, fieldId: "repo", surface: "settings", settings: { owner: "ada" } }))).choices[0]).toEqual({ value: "ada/bitwire", label: "ada/bitwire" });
    await expect(answered(plugins.invoke({ id: NTFY, actionId: "test", jobIds: [], values: {} }))).rejects.toThrow("401");
    expect((await answered(plugins.invoke({ id: NTFY, actionId: "test", jobIds: [], values: {} }))).effects).toHaveLength(1);
  });

  it("keeps a saved secret as saved, refuses a taken topic under its field, and says what changed", async () => {
    const plugins = new FakePlugins();
    const heard: PluginChangedEvent[] = [];
    plugins.listen((event) => heard.push(event));
    await answered(plugins.setSettings(NTFY, { topic: "mine", token: "abc" }));
    expect((await answered(plugins.getSettings(NTFY))).values).toMatchObject({ topic: "mine", token: true });
    await expect(answered(plugins.setSettings(NTFY, { topic: "taken" }))).rejects.toMatchObject({ code: 1104, data: { path: "values.topic" } });
    await answered(plugins.disable(GITHUB));
    expect(heard.map((event) => event.change)).toEqual(["settings", "disabled"]);
  });

  it.each(sharedCases.settingsReads)("returns a url setting's origin alone below admin scope, and its user info at none, as the shared cases say: $about", (entry) => {
    const field = fieldOf(entry.field, "field");
    const fields = field === undefined ? [] : [field];
    const removed = "isUserInfoRemoved" in entry && entry.isUserInfoRemoved ? ["f"] : undefined;
    expect([readSettings(fields, { f: entry.saved }, "read"), readSettings(fields, { f: entry.saved }, "admin")]).toEqual([
      { values: { f: entry.read }, ...(removed === undefined ? {} : { userInfoRemoved: removed }) },
      { values: { f: entry.admin }, ...(removed === undefined ? {} : { userInfoRemoved: removed }) },
    ]);
  });

  it("answers a read-scope client with a url's origin and an admin client with the whole address", async () => {
    const [reader, admin] = [new FakePlugins(true, "read"), new FakePlugins(true, "admin")];
    const webhook = "https://ntfy.example/bitwire?auth=tk_1";
    await Promise.all([answered(reader.setSettings(NTFY, { server: webhook })), answered(admin.setSettings(NTFY, { server: webhook }))]);
    const [read, full] = await Promise.all([answered(reader.getSettings(NTFY)), answered(admin.getSettings(NTFY))]);
    expect([read.values["server"], read.values["topic"], full.values["server"]]).toEqual(["https://ntfy.example", "bitwire-downloads", webhook]);
  });

  it("is in the plugins scenario only", () => {
    expect(Object.entries(SCENARIOS).filter(([, scenario]) => "hasPlugins" in scenario && scenario.hasPlugins === true).map(([name]) => name)).toEqual(["plugins"]);
  });

  it("reads each preview package for review, and installs one only by the hash it was reviewed with", async () => {
    const plugins = new FakePlugins();
    const [path] = PACKAGE_PATHS;
    const review = await answered(plugins.inspect(path ?? ""));
    await expect(answered(plugins.install(path ?? "", "0".repeat(64)))).rejects.toThrow("The package changed after it was reviewed");
    await answered(plugins.install(path ?? "", review.packageHash));
    expect((await answered(plugins.list())).plugins.map((plugin) => plugin.id)).toContain(review.plugin.id);
    await expect(answered(plugins.inspect("/tmp/notes.txt"))).rejects.toThrow("is not a Bitwire plugin package");
    expect(new Set([...PACKAGES.values()].map((each) => each.verification))).toEqual(new Set(["verified", "unsigned", "signed"]));
  });

  it("updates only to the version on offer, as the engine refuses any other", async () => {
    const plugins = new FakePlugins();
    await expect(answered(plugins.update(TORRENT, "0.4.9"))).rejects.toThrow("Version 0.4.9 is no longer the update on offer");
    await answered(plugins.update(TORRENT, "0.5.0"));
    const updated = (await answered(plugins.list())).plugins.find((plugin) => plugin.id === TORRENT);
    expect([updated?.version, updated?.update]).toEqual(["0.5.0", undefined]);
  });

  it("finishes each GitHub sign-in, by its own id, only once the browser reached it, and the engine then runs the download it failed", async () => {
    const plugins = new FakePlugins();
    const heard: PluginChangedEvent[] = [];
    plugins.listen((event) => heard.push(event));
    const [begin] = (await answered(plugins.invoke({ id: GITHUB, actionId: "sign-in", jobIds: [], values: {} }))).effects as { url: string }[];
    await vi.runAllTimersAsync();
    expect(heard.filter((event) => event.change === "signIn")).toEqual([]);
    plugins.browserOpened(begin?.url ?? "");
    await vi.runAllTimersAsync();
    expect(heard.filter((event) => event.change === "signIn").map((event) => event.signIn?.signInId)).toEqual([(begin as { signInId?: string } | undefined)?.signInId]);
    const [again] = (await answered(plugins.invoke({ id: GITHUB, actionId: "sign-in", jobIds: [], values: {} }))).effects as { signInId: string }[];
    expect(again?.signInId).not.toBe((begin as { signInId?: string } | undefined)?.signInId);
    const engine = new FakeEngine(SCENARIOS.plugins, NOW);
    const failed = (await engine.jobList()).jobs.find((entry) => entry.error?.kind === "auth_required" && entry.id.startsWith("gh"));
    await engine.jobRetry({ ids: [failed?.id ?? ""] });
    engine.tick(NOW + 1);
    expect((await engine.jobGet({ id: failed?.id ?? "" })).state).not.toBe("failed");
  });
});
