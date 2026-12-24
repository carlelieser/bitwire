import { describe, expect, it } from "vitest";

import { EngineApi, type JobView, type RpcCaller } from "../engine/rpc.gen";
import builtinTable from "../../../../api/builtin-categories.json";
import { itemsOf } from "../categories/list";
import { publishedLabel } from "../checksum/published";
import { addInput, automaticCategory, blocksAdding, checking, displayName, type Entry, hasBadChecksum, canUsePublished, isAbsoluteFolder, isPublishedInUse, parseInputs, probed, publishedChecksum, refusedStatus, suggestedName, toAdd, typeLabel } from "./model";
import { submit } from "./submit";

describe("parseInputs", () => {
  it("takes one input per line and lists the lines that aren't inputs", () => {
    const parsed = parseInputs("https://a.example/x.iso\n\n  not a url \nmagnet:?xt=urn:btih:abc\nhttps://a.example/x.iso\n/Users/me/file.torrent");

    expect(parsed.inputs).toEqual(["https://a.example/x.iso", "magnet:?xt=urn:btih:abc", "/Users/me/file.torrent"]);
    expect(parsed.rejected).toEqual(["not a url"]);
  });
});

describe("entries", () => {
  it("unchecks a row whose probe failed", () => {
    expect(probed(checking("https://a.example/x"), { kind: "failed", reason: "404" }).isChecked).toBe(false);
    expect(probed(checking("https://a.example/x"), { kind: "ready", probe: { hasRanges: true } }).isChecked).toBe(true);
  });

  it("names a row from the probe, else from the URL", () => {
    const ready = probed(checking("https://a.example/dl?id=1"), { kind: "ready", probe: { hasRanges: true, suggestedName: "report.pdf" } });

    expect(displayName(ready)).toBe("report.pdf");
    expect(displayName(checking("https://a.example/files/my%20file.zip"))).toBe("my file.zip");
  });

  it("shows the name typed for a row instead of the suggested one", () => {
    const entry = { ...checking("https://a.example/x.iso"), name: " mine.iso " };

    expect(displayName(entry)).toBe("mine.iso");
    expect(displayName({ ...entry, name: "  " })).toBe("x.iso");
  });

  it("finds a checksum the engine would refuse, and ignores a blank one", () => {
    const entry = checking("https://a.example/x.iso");

    expect(hasBadChecksum(entry)).toBe(false);
    expect(["", "  ", "a".repeat(32)].map((checksum) => hasBadChecksum({ ...entry, checksum }))).toEqual([false, false, false]);
    expect(hasBadChecksum({ ...entry, checksum: "abc" })).toBe(true);
  });

  it("holds back adding only for a refused checksum on a row to be added", () => {
    const bad = { ...checking("https://a.example/x.iso"), checksum: "abc" };

    expect(blocksAdding(bad)).toBe(true);
    expect(blocksAdding({ ...bad, isChecked: false })).toBe(false);
    expect(blocksAdding({ ...bad, duplicate: { of: {} as JobView, choice: "skip" } })).toBe(false);
  });

  it("writes MIME types as people read them", () => {
    expect(typeLabel("application/pdf")).toBe("PDF document");
    expect(typeLabel("video/mp4; codecs=avc1")).toBe("MP4 video");
    expect(typeLabel(undefined)).toBe("—");
  });

  it("accepts only full folder paths", () => {
    expect(isAbsoluteFolder("/Users/me/Downloads")).toBe(true);
    expect(isAbsoluteFolder("C:\\Downloads")).toBe(true);
    expect(isAbsoluteFolder("Downloads")).toBe(false);
  });
});

describe("submit", () => {
  function engine(): { caller: RpcCaller; calls: unknown[][] } {
    const calls: unknown[][] = [];
    const job = { id: "j1", queue: "q", name: "x", input: "i", state: "queued", completedBytes: 0, createdAt: 0 };
    return { calls, caller: { call: (...args: unknown[]) => (calls.push(args), Promise.resolve({ jobs: [job] })) } };
  }

  it("adds with the folder when one is given", async () => {
    const { caller, calls } = engine();

    await submit(new EngineApi(caller), { entries: [checking("https://a.example/x")], folder: " /tmp/dl ", isPaused: false });

    expect(calls).toEqual([["job.add", { inputs: ["https://a.example/x"], options: { directory: "/tmp/dl" }, onDuplicate: "skip" }]]);
  });

  it("lets the dialog choose the queue, beside the folder", async () => {
    const { caller, calls } = engine();

    await submit(new EngineApi(caller), { entries: [checking("https://a.example/x")], folder: "/tmp/dl", queue: "q2", isPaused: false });

    expect(calls).toEqual([["job.add", { inputs: ["https://a.example/x"], options: { directory: "/tmp/dl", queue: "q2" }, onDuplicate: "skip" }]]);
  });

  it("leaves out skipped duplicates and tells the engine about the rest", async () => {
    const { caller, calls } = engine();
    const existing = { id: "j0", queue: "q", name: "x", input: "i", state: "complete" as const, completedBytes: 0, createdAt: 0, category: "other", isCategoryChosen: false, conflict: "rename" as const };
    const duplicate = (input: string, choice: "skip" | "add" | "replace") => ({ ...checking(input), duplicate: { of: existing, choice } });
    const entries = [checking("https://a.example/new"), duplicate("https://a.example/s", "skip"), duplicate("https://a.example/a", "add"), duplicate("https://a.example/r", "replace")];

    await submit(new EngineApi(caller), { entries, folder: "", isPaused: false });

    expect(calls.map((call) => call[1])).toEqual([
      { inputs: ["https://a.example/new"], options: {}, onDuplicate: "skip" },
      { inputs: ["https://a.example/r"], options: {}, onDuplicate: "replace" },
      { inputs: ["https://a.example/a"], options: {}, onDuplicate: "add" },
    ]);
    expect(toAdd([checking("https://a.example/s", existing)])).toEqual([]);
  });

  it("sends an entry only for a row with a name or a checksum, trimmed", async () => {
    const { caller, calls } = engine();
    const sum = "a".repeat(64);
    const entries = [
      checking("https://a.example/plain"),
      { ...checking("https://a.example/blank"), name: " ", checksum: "" },
      { ...checking("https://a.example/named"), name: " mine.iso " },
      { ...checking("https://a.example/summed"), checksum: ` sha256:${sum} ` },
      { ...checking("https://a.example/both"), name: "b.iso", checksum: sum },
    ];

    await submit(new EngineApi(caller), { entries, folder: "", isPaused: false });

    expect(calls[0]?.[1]).toEqual({
      inputs: [
        "https://a.example/plain",
        "https://a.example/blank",
        { input: "https://a.example/named", name: "mine.iso" },
        { input: "https://a.example/summed", checksum: `sha256:${sum}` },
        { input: "https://a.example/both", name: "b.iso", checksum: sum },
      ],
      options: {},
      onDuplicate: "skip",
    });
  });

  it("builds the input alone for a row with neither", () => {
    expect(addInput(checking("https://a.example/x"))).toBe("https://a.example/x");
  });

  it("pauses what it added for Add paused", async () => {
    const { caller, calls } = engine();

    await submit(new EngineApi(caller), { entries: [checking("https://a.example/x")], folder: "", isPaused: true });

    expect(calls.map((call) => call[0])).toEqual(["job.add", "job.pause"]);
    expect(calls[1]?.[1]).toEqual({ ids: ["j1"] });
  });

  it("pauses every added job for Add paused, past the views the add lists", async () => {
    const calls: unknown[][] = [];
    const view = { id: "j1", queue: "q", name: "x", input: "i", state: "queued", completedBytes: 0, createdAt: 0 };
    const answers: Record<string, unknown> = {
      "job.add": { jobs: [view], addedCount: 3, ids: ["j1", "j2", "j3"] },
      "job.pause": { jobs: [], changedCount: 3, ids: ["j1", "j2", "j3"] },
    };
    const caller: RpcCaller = { call: (...args: unknown[]) => (calls.push(args), Promise.resolve(answers[args[0] as string])) };
    const entries = ["https://a.example/1", "https://a.example/2", "https://a.example/3"].map((link) => checking(link));

    const added = await submit(new EngineApi(caller), { entries, folder: "", isPaused: true });

    expect(calls[1]).toEqual(["job.pause", { ids: ["j1", "j2", "j3"] }]);
    expect(added.jobs).toEqual([view]);
    expect(added.addedCount).toBe(3);
  });
});

describe("published checksums", () => {
  const PUBLISHED = { checksum: `sha256:${"a".repeat(64)}`, url: "https://a.example/x.iso.sha256" };
  const ready = (entry: Entry): Entry => probed(entry, { kind: "ready", probe: { hasRanges: true, publishedChecksum: PUBLISHED } });

  it("sends the published checksum as found while the field holds it", () => {
    const entry = { ...ready(checking("https://a.example/x.iso")), checksum: PUBLISHED.checksum, usedPublished: PUBLISHED.checksum };

    expect(publishedChecksum(entry)).toEqual(PUBLISHED);
    expect(isPublishedInUse(entry)).toBe(true);
    expect(addInput(entry)).toEqual({ input: "https://a.example/x.iso", publishedChecksum: PUBLISHED.checksum });
  });

  it("sends an edited field as the person's own checksum", () => {
    const edited = `sha256:${"b".repeat(64)}`;
    const entry = { ...ready(checking("https://a.example/x.iso")), checksum: edited, usedPublished: PUBLISHED.checksum };

    expect(isPublishedInUse(entry)).toBe(false);
    expect(addInput(entry)).toEqual({ input: "https://a.example/x.iso", checksum: edited });
  });

  it("offers the published checksum only while the field is empty", () => {
    const entry = ready(checking("https://a.example/x.iso"));
    const typed = `sha256:${"b".repeat(64)}`;

    expect(canUsePublished(entry)).toBe(true);
    expect(canUsePublished({ ...entry, checksum: "  " })).toBe(true);
    expect(canUsePublished({ ...entry, checksum: typed })).toBe(false);
    expect(canUsePublished({ ...entry, checksum: PUBLISHED.checksum, usedPublished: PUBLISHED.checksum })).toBe(false);
    expect(canUsePublished(checking("https://a.example/x.iso"))).toBe(false);
  });

  it("names the algorithm and the file it came from", () => {
    expect(publishedLabel(PUBLISHED)).toBe("SHA-256 from x.iso.sha256");
    expect(publishedLabel({ checksum: "nonsense", url: "https://a.example/SHA256SUMS" })).toBe("Checksum from SHA256SUMS");
  });
});

describe("a row's category", () => {
  const lists = itemsOf(builtinTable.map(({ id, name, extensions }) => ({ id, name, extensions })), [{ id: "anime", name: "Anime", extensions: ["mkv"] }]);
  const row = (input: string) => checking(`https://a.example/${input}`);

  it("is sent as the entry's own category, and the plain input stays plain without one", () => {
    expect(addInput(row("x.iso"))).toBe("https://a.example/x.iso");
    expect(addInput({ ...row("x.iso"), category: "archives" })).toEqual({ input: "https://a.example/x.iso", category: "archives" });
    expect(addInput({ ...row("x.iso"), name: "y.iso", category: "archives" })).toEqual({ input: "https://a.example/x.iso", name: "y.iso", category: "archives" });
  });

  it("holds Download back while the engine's refusal of it stands, on a row to be added", () => {
    const refused = { ...row("x.iso"), categoryRefusal: "No." };

    expect(blocksAdding(refused)).toBe(true);
    expect(blocksAdding({ ...refused, isChecked: false })).toBe(false);
  });

  const ready = (entry: Entry, probe: { suggestedName?: string; mime?: string } = {}): Entry => ({ ...entry, status: { kind: "ready", probe: { hasRanges: true, ...probe } } });

  it("is what the rules give the name shown, and the probe's media type for a name without an extension", () => {
    expect(automaticCategory(ready(row("film.mkv")), lists)).toBe("anime");
    expect(automaticCategory({ ...row("film.mkv"), name: "film.pdf" }, lists)).toBe("documents");
    expect(automaticCategory(ready(row("download")), lists)).toBe("other");
    expect(automaticCategory(ready(row("download"), { mime: "application/pdf" }), lists)).toBe("documents");
    expect(automaticCategory(ready(row("film.mkv"), { mime: "application/pdf" }), lists)).toBe("anime");
  });

  it("follows the name the engine will save the file under, so a link ending in a slash is the fallback name", () => {
    expect(automaticCategory(ready({ ...row("report.pdf"), name: "report.pdf " }), lists)).toBe("documents");
    expect(automaticCategory(ready(row("movie.mkv.")), lists)).toBe("anime");
    expect(automaticCategory(ready(row("files.zip/")), lists)).toBe("other");
    expect(automaticCategory(ready(row("files.zip/"), { mime: "application/pdf" }), lists)).toBe("documents");
  });

  it("is not known while the probe that names the row is running, unless a name was typed", () => {
    expect(automaticCategory(row("film.mkv"), lists)).toBeUndefined();
    expect(automaticCategory({ ...row("film.mkv"), name: "film.pdf" }, lists)).toBe("documents");
  });

  it("keeps the name and type of the last probe that answered when an option is refused", () => {
    const answered = ready(row("download"), { suggestedName: "report.pdf", mime: "application/pdf" });

    expect(automaticCategory({ ...answered, status: refusedStatus(answered) }, lists)).toBe("documents");
    expect(suggestedName({ ...answered, status: refusedStatus(answered) })).toBe("report.pdf");
  });
});
