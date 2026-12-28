import { describe, expect, it } from "vitest";

import { ToastQueue } from "../components/toasts";
import type { Refusal } from "../engine/errors";
import { EngineApi, type JobView, type SettingsView } from "../engine/rpc.gen";
import { clearCompleted, countCompleted, downloads, resetAll, restore, revealDataFolder, type Stores } from "./actions";
import { search, sections, sectionsFor } from "./catalog";
import { applyTo, createClientSettings, DEFAULTS, parseClientSettings, ROW_HEIGHTS } from "./client";
import { FakeEngine } from "../preview/engine";
import { SCENARIOS } from "../preview/scenario";
import { createDraft } from "./draft";
import { shared } from "../design/tokens";
import { remoteChangeChoices, segmentSizes, wholeNumber } from "./values";

function memory(text: string | null = null) {
  let stored = text;
  return { getItem: () => stored, setItem: (_key: string, value: string) => void (stored = value) };
}

describe("client settings", () => {
  it("keeps what makes sense and defaults the rest", () => {
    expect(parseClientSettings('{"theme":"dark","density":"huge"}')).toEqual({ ...DEFAULTS, theme: "dark" });
    expect(parseClientSettings("not json")).toEqual(DEFAULTS);
    expect(parseClientSettings("null")).toEqual(DEFAULTS);
  });

  it("skips the add dialog only when the stored value is true", () => {
    expect(DEFAULTS.skipAddDialog).toBe(false);
    expect(parseClientSettings('{"skipAddDialog":true}').skipAddDialog).toBe(true);
    expect(parseClientSettings('{"skipAddDialog":"yes"}').skipAddDialog).toBe(false);
  });

  it("stores a change, tells other windows, and reads theirs", () => {
    const storage = memory();
    let announced = 0;
    const here = createClientSettings({ storage, announce: () => (announced += 1) });
    const there = createClientSettings({ storage, announce: () => undefined });

    here.patch({ theme: "dark" });
    there.reload();

    expect(announced).toBe(1);
    expect(there.settings()).toEqual({ ...DEFAULTS, theme: "dark" });
  });

  it("leaves the theme to the system unless one is chosen", () => {
    const dataset: DOMStringMap = { theme: "dark" };

    applyTo(dataset, DEFAULTS);
    expect(dataset.theme).toBeUndefined();
    applyTo(dataset, { ...DEFAULTS, theme: "light", density: "compact" });
    expect(dataset).toEqual({ theme: "light", density: "compact" });
  });

  it("uses the row heights the stylesheet does", () => {
    expect(`${ROW_HEIGHTS.comfortable}px`).toBe(shared["row-comfortable"]);
    expect(`${ROW_HEIGHTS.compact}px`).toBe(shared["row-compact"]);
  });
});

describe("values", () => {
  it("takes whole numbers in range only", () => {
    expect(wholeNumber(" 32 ", 1, 32)).toEqual({ value: 32 });
    for (const text of ["", "0", "33", "2.5", "1e1", "-1", "many"]) {
      expect(wholeNumber(text, 1, 32)).toEqual({ problem: "Enter a whole number from 1 to 32." });
    }
  });

  it("names each reaction to a changed file as the spec does", () => {
    expect(remoteChangeChoices()).toEqual([
      { value: "restart", label: "Restart" },
      { value: "fail", label: "Fail" },
      { value: "trust", label: "Keep going" },
    ]);
  });

  it("offers a segment size set elsewhere beside its own", () => {
    expect(segmentSizes("1MiB").map((size) => size.label)).toEqual(["256 KiB", "512 KiB", "1 MiB", "4 MiB", "16 MiB"]);
    expect(segmentSizes("2MiB")[0]).toEqual({ value: "2MiB", label: "2 MiB" });
  });
});

describe("search", () => {
  it("finds settings by their label and sections by theirs", () => {
    expect(search(sections(), "")).toEqual(sections());
    expect(search(sections(), "retries").map((section) => [section.id, Object.keys(section.settings)])).toEqual([["connections", ["maxAttempts"]]]);
    expect(Object.keys(search(sections(), "appear")[0]?.settings ?? {})).toEqual(["theme", "density"]);
    expect(search(sections(), "zzz")).toEqual([]);
    expect(search(sections(), "categor").map((section) => [section.id, Object.keys(section.settings)])).toEqual([
      ["general", ["sortByCategory"]],
      ["categories", ["builtin", "user"]],
    ]);
  });

  it("lists the connection limits in the order of the spec", () => {
    const connections = sections().find((section) => section.id === "connections");
    expect(connections?.settings).toEqual({
      perJob: "Per download",
      perHost: "Per server",
      total: "Total",
      minSegment: "Smallest segment",
      readTimeout: "Silent server timeout",
      stallAfter: "Show stalled after",
      maxAttempts: "Retries per source",
      maxAfter: "Longest requested wait",
    });
    expect(search(sections(), "per server").map((section) => Object.keys(section.settings))).toEqual([["perHost"]]);
  });

  it("finds the changed-file setting under Advanced", () => {
    const found = search(sections(), "file changes");
    expect(found.map((section) => [section.id, Object.keys(section.settings)])).toEqual([["advanced", ["onRemoteChange"]]]);
    expect(found[0]?.settings.onRemoteChange).toBe("If the server's file changes");
  });
});

describe("sections", () => {
  it("offers the menu bar and Dock settings on macOS only", () => {
    expect(Object.keys(sectionsFor("MacIntel")[0]?.settings ?? {})).toEqual(["folder", "sortByCategory", "skipAddDialog", "clipboard", "updateCheck", "updateChannel", "updateNow", "showSpeed", "alwaysInDock"]);
    expect(Object.keys(sectionsFor("Win32")[0]?.settings ?? {})).toEqual(["folder", "sortByCategory", "skipAddDialog", "clipboard", "updateCheck", "updateChannel", "updateNow"]);
  });
});

describe("draft", () => {
  const refusing = (text: string): Refusal => ({ text, isUnknown: false, canRetry: false });

  function field(refusal?: Refusal) {
    let value = 8;
    const sent: number[] = [];
    const send = (next: number) => {
      sent.push(next);
      value = refusal === undefined ? next : value;
      return Promise.resolve(refusal);
    };
    return { sent, draft: createDraft({ current: () => String(value), check: (text) => wholeNumber(text, 1, 32), send }) };
  }

  it("sends a valid text once", async () => {
    const { draft, sent } = field();

    draft.edit("4");
    await draft.commit("4");
    await draft.commit("4");

    expect(sent).toEqual([4]);
    expect(draft.text()).toBe("4");
  });

  it("keeps an invalid text on screen and sends nothing", async () => {
    const { draft, sent } = field();

    await draft.commit("99");

    expect(sent).toEqual([]);
    expect(draft.text()).toBe("99");
    expect(draft.problem()).toBe("Enter a whole number from 1 to 32.");
    draft.clear();
    expect([draft.text(), draft.problem()]).toEqual(["8", undefined]);
  });

  it("keeps what was typed with the reason when the engine refuses, until it is edited", async () => {
    const { draft } = field(refusing("The engine said no."));

    await draft.commit("4");

    expect(draft.text()).toBe("4");
    expect(draft.problem()).toEqual(refusing("The engine said no."));
    draft.edit("5");
    expect(draft.problem()).toBeUndefined();
  });

  it("restores the value in effect on clear after a refusal", async () => {
    const { draft } = field(refusing("The engine said no."));
    await draft.commit("4");

    draft.clear();

    expect([draft.text(), draft.problem()]).toEqual(["8", undefined]);
  });
});

describe("actions", () => {
  function stores(refusal?: string, locked: (keyof SettingsView)[] = []) {
    const resets: unknown[] = [];
    const client = createClientSettings({ storage: memory('{"theme":"dark"}'), announce: () => undefined });
    const engine = { reset: (keys?: (keyof SettingsView)[]) => (resets.push(keys), Promise.resolve(refusal)), isPolicyLocked: (key: keyof SettingsView) => locked.includes(key) };
    return { resets, client, stores: { client, engine } as unknown as Stores };
  }

  it("restores a section's own settings", async () => {
    const subject = stores();

    await restore(subject.stores, "advanced");
    expect(subject.resets).toEqual([["storage.preallocate", "resume.on_remote_change", "tls.insecure_hosts", "engine.idle_exit"]]);
    expect(subject.client.settings().theme).toBe("dark");
    await restore(subject.stores, "appearance");
    expect(subject.resets).toHaveLength(1);
    expect(subject.client.settings()).toEqual(DEFAULTS);
  });

  it("restores a section without the keys the managed policy locks, which the engine would refuse by name", async () => {
    const subject = stores(undefined, ["update.check", "storage.default_dir"]);

    await restore(subject.stores, "general");

    expect(subject.resets).toEqual([["storage.sort_by_category", "clipboard.enabled", "clipboard.extensions", "update.channel"]]);
  });

  it("restores both category lists with the Categories section, and sorting by category with General", async () => {
    const subject = stores();

    await restore(subject.stores, "categories");

    expect(subject.resets).toEqual([["categories.builtin", "categories.user"]]);
  });

  it("restores the file-conflict policy, the checksum discovery switch, and how long history is kept with the Downloads section", async () => {
    const subject = stores();

    await restore(subject.stores, "downloads");

    expect(subject.resets).toEqual([["storage.conflict", "checksum.sidecar_discovery", "history.retention"]]);
  });

  it("restores every connection setting together", async () => {
    const subject = stores();

    await restore(subject.stores, "connections");

    expect(subject.resets).toEqual([
      [
        "connections.per_job",
        "connections.per_host",
        "connections.global",
        "connections.min_segment",
        "connections.read_timeout",
        "connections.stall_after",
        "retry.max_attempts",
        "retry.max_after",
      ],
    ]);
  });

  it("restores both kinds of settings in a section that mixes them", async () => {
    const subject = stores();
    subject.client.patch({ showSpeed: true });

    await restore(subject.stores, "general");

    expect(subject.resets).toEqual([["storage.default_dir", "storage.sort_by_category", "clipboard.enabled", "clipboard.extensions", "update.check", "update.channel"]]);
    expect(subject.client.settings()).toEqual({ ...DEFAULTS, theme: "dark" });
  });

  it("resets nothing here when the engine refuses to reset", async () => {
    const refused = stores("no");
    expect(await resetAll(refused.stores)).toBe("no");
    expect(refused.client.settings().theme).toBe("dark");

    const done = stores();
    await resetAll(done.stores);
    expect(done.resets).toEqual([undefined]);
    expect(done.client.settings()).toEqual(DEFAULTS);
  });

  it("leaves the categories as they are when everything is reset", async () => {
    const engine = new FakeEngine(SCENARIOS.empty, 1_800_000_000);
    const isos = { id: "isos", name: "ISOs", extensions: ["iso"] };
    await engine.settingsPatch({ "categories.user": [isos], "connections.per_job": 3 });
    const client = createClientSettings({ storage: memory(), announce: () => undefined });
    const reset = async (keys?: (keyof SettingsView)[]) => void (await engine.settingsReset(keys === undefined ? {} : { keys }));

    await resetAll({ client, engine: { reset } } as unknown as Stores);

    const view = await engine.settingsGet();
    expect(view["connections.per_job"]).not.toBe(3);
    expect(view["categories.user"]).toEqual([isos]);
  });

  it("counts and clears finished downloads without touching their files", async () => {
    const calls: unknown[][] = [];
    const jobs = [{ state: "complete" }, { state: "paused" }, { state: "complete" }] as JobView[];
    const api = new EngineApi({
      call: (method, params) => (calls.push([method, params]), Promise.resolve(method === "job.list" ? { jobs } : { removedCount: 2, ids: ["a", "b"], trashedCount: 0, skippedCount: 0 })),
    });

    expect(await countCompleted(api)).toBe(2);
    expect(await clearCompleted(api, new ToastQueue())).toBe(2);
    expect(calls.at(-1)).toEqual(["job.remove", { filter: { state: "complete" } }]);
    expect(downloads(1, "completed ")).toBe("1 completed download");
    expect(downloads(2)).toBe("2 downloads");
  });
});

describe("revealDataFolder", () => {
  it("reports nothing when the shell shows the folder", async () => {
    let revealed = 0;
    const shell = { revealDataFolder: () => Promise.resolve(void revealed++) };

    expect(await revealDataFolder(shell)).toBeUndefined();
    expect(revealed).toBe(1);
  });

  it("says why the shell could not show it", async () => {
    const shell = { revealDataFolder: () => Promise.reject("Bitwire can't show the data folder: no file manager.") };

    expect(await revealDataFolder(shell)).toBe("Bitwire can't show the data folder: no file manager.");
  });
});

describe("clearCompleted toast", () => {
  it("says how many downloads were cleared in a toast", async () => {
    const queue = new ToastQueue();
    const api = new EngineApi({ call: () => Promise.resolve({ removedCount: 3, ids: ["a", "b", "c"], trashedCount: 0, skippedCount: 0 }) });

    await clearCompleted(api, queue);

    expect(queue.items.map((toast) => toast.message)).toEqual(["Cleared 3 downloads."]);
  });

  it("offers Undo when the engine can take the clearing back", async () => {
    const queue = new ToastQueue();
    const calls: string[] = [];
    const call = (method: string) => {
      calls.push(method);
      return Promise.resolve(method === "job.remove" ? { removedCount: 1, ids: ["a"], trashedCount: 0, skippedCount: 0, undo: "u1" } : { jobs: [], restoredCount: 0, filesNotRestored: [], filesNotRestoredCount: 0 });
    };
    await clearCompleted(new EngineApi({ call }), queue);
    queue.items[0]?.action?.onClick();

    expect(queue.items[0]?.action?.label).toBe("Undo");
    expect(calls).toEqual(["job.remove", "job.restore"]);
  });

  it("uses the singular and the zero count in the toast", async () => {
    const queue = new ToastQueue();
    await clearCompleted(new EngineApi({ call: () => Promise.resolve({ removedCount: 1, ids: ["a"], trashedCount: 0, skippedCount: 0 }) }), queue);
    await clearCompleted(new EngineApi({ call: () => Promise.resolve({ removedCount: 0, ids: [], trashedCount: 0, skippedCount: 0 }) }), queue);

    expect(queue.items.map((toast) => toast.message)).toEqual(["Cleared 1 download.", "Cleared 0 downloads."]);
  });

  it("shows no toast and passes the failure on when clearing fails", async () => {
    const queue = new ToastQueue();
    const api = new EngineApi({ call: () => Promise.reject(new Error("Engine unavailable.")) });

    await expect(clearCompleted(api, queue)).rejects.toThrow("Engine unavailable.");
    expect(queue.items).toEqual([]);
  });
});
