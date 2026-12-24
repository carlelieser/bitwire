// The add dialog's running sums against a recount from scratch: random
// sequences of what the dialog does to its rows, from a fixed seed, with every
// sum compared after every step.

import { createRoot, createSignal, untrack } from "solid-js";
import { describe, expect, it } from "vitest";

import builtinTable from "../../../../api/builtin-categories.json";
import { itemsOf, type LiveCategories } from "../categories/list";
import type { JobView } from "../engine/rpc.gen";
import { blocksAdding, checking, type Entry, parseInputs, probed, toAdd } from "./model";
import { createRowStore } from "./rows";
import { sizeShare } from "./space";
import { folderShare } from "./sorted";
import { type Contribution, createTally, sumOf, type Tally } from "./tally";

const SEQUENCES = 200;
const STEPS = 100;
/** Sequences to a test, so that each test is a small share of the whole and none runs long. */
const CHUNK = 5;
const SEED = 0x5eed_7a11;

const NAMES = ["a.pdf", "b.mkv", "c.zip", "d.txt", "e", "f.iso", "g.mkv", "h.pdf"];
const HOSTS = ["one.example", "two.example", "three.example"];
const POOL = HOSTS.flatMap((host) => NAMES.map((name) => `https://${host}/${name}`));
const KEYS = ["toAdd", "blocked", "bytes", "unsized", "unnamed"];
const PREFIXES = ["folder:", "category:"];
const CATEGORY_IDS = ["archives", "documents", "anime", "video"];

/** A small generator of its own, so each run draws the same sequences (mulberry32). */
function random(seed: number) {
  let state = seed >>> 0;
  const next = () => {
    state = (state + 0x6d2b79f5) >>> 0;
    let mixed = Math.imul(state ^ (state >>> 15), 1 | state);
    mixed = (mixed + Math.imul(mixed ^ (mixed >>> 7), 61 | mixed)) ^ mixed;
    return ((mixed ^ (mixed >>> 14)) >>> 0) / 4_294_967_296;
  };
  const below = (count: number) => Math.floor(next() * count);
  const pick = <T>(items: readonly T[]): T => items[below(items.length)] as T;
  return { below, pick, chance: (odds: number) => next() < odds };
}

type Random = ReturnType<typeof random>;

const settings = (isSorting: boolean, downloadFolder: string): LiveCategories => ({
  items: itemsOf(builtinTable.map(({ id, name, extensions }) => ({ id, name, extensions })), [{ id: "anime", name: "Anime", extensions: ["mkv"], folder: "/media/anime" }]),
  isLoaded: true,
  isSorting,
  downloadFolder,
});

const job = { id: "01JOB", state: "completed" } as unknown as JobView;

/** The dialog's rows and both its tallies, with the settings, queue, and plugins they read. */
function dialog() {
  return createRoot((dispose) => {
    const rows = createRowStore();
    const [categories, setCategories] = createSignal(settings(true, "/Users/me/Downloads"));
    const [queue, setQueue] = createSignal("default");
    const [blockedHosts, setBlockedHosts] = createSignal<ReadonlySet<string>>(new Set());
    /** A plugin's blocker, as `plugins.blocker` gives it: it reads the plugin state and the queue. */
    const pluginBlocks = (entry: Entry) => toAdd([entry]).length > 0 && blockedHosts().has(`${new URL(entry.input).host}@${queue()}`);
    const main = (entry: Entry): Contribution => ({ toAdd: toAdd([entry]).length, blocked: blocksAdding(entry) || pluginBlocks(entry) ? 1 : 0, ...sizeShare(entry) });
    const folders = (entry: Entry): Contribution => folderShare(entry, categories());
    const tallies: [Tally, (entry: Entry) => Contribution][] = [
      [createTally(rows, main), main],
      [createTally(rows, folders), folders],
    ];
    return { rows, tallies, setCategories, setQueue, setBlockedHosts, dispose };
  });
}

type Dialog = ReturnType<typeof dialog>;

/** Each thing the dialog does to its rows, picked at random. */
const OPERATIONS: readonly ((dialog: Dialog, chance: Random) => void)[] = [
  /** A paste: lines added to what is typed, repeats kept once, new rows checking. */
  ({ rows }, chance) => {
    const pasted = Array.from({ length: 1 + chance.below(6) }, () => chance.pick(POOL));
    const text = [...untrack(rows.order), ...pasted].join("\n");
    rows.replace(parseInputs(text).inputs, (input) => (chance.chance(0.2) ? { ...checking(input), duplicate: { of: job, choice: "skip" } } : checking(input)));
  },
  /** A probe answers: a size or none, sometimes a failure, sometimes a duplicate found. */
  ({ rows }, chance) => {
    const input = chance.pick(POOL);
    const size = chance.chance(0.3) ? undefined : 1 + chance.below(1_000_000);
    const isFailed = chance.chance(0.15);
    rows.update(input, (entry) => {
      const answered = probed(entry, isFailed ? { kind: "failed", reason: "404 Not Found" } : { kind: "ready", probe: { hasRanges: true, ...(size === undefined ? {} : { size }) } });
      return chance.chance(0.2) ? { ...answered, duplicate: { of: job, choice: chance.pick(["skip", "add", "replace"] as const) } } : answered;
    });
  },
  ({ rows }, chance) => rows.update(chance.pick(POOL), (entry) => ({ ...entry, isChecked: !entry.isChecked })),
  ({ rows }, chance) => rows.update(chance.pick(POOL), (entry) => (entry.duplicate === undefined ? entry : { ...entry, duplicate: { ...entry.duplicate, choice: chance.pick(["skip", "add", "replace"] as const) } })),
  /** A row removed, often while its probe is out. */
  ({ rows }, chance) => {
    const order = untrack(rows.order);
    const checkingRows = order.filter((input) => untrack(() => rows.row(input))?.status.kind === "checking");
    const gone = checkingRows.length > 0 && chance.chance(0.5) ? chance.pick(checkingRows) : chance.pick([...order, "none"]);
    rows.replace(order.filter((input) => input !== gone), (input) => checking(input));
  },
  /** The text replaced by another: some rows kept, some gone, some new. */
  ({ rows }, chance) => rows.replace(parseInputs(POOL.filter(() => chance.chance(0.3)).join("\n")).inputs, (input) => checking(input)),
  /** `updateAll`: a new folder or queue lets go of Overwrite, a Download scrubs the options. */
  ({ rows }, chance) => rows.updateAll((entry) => (chance.chance(0.5) ? { ...entry, isOverwriting: false } : { ...entry, isChecked: chance.chance(0.7) })),
  ({ rows }, chance) => rows.update(chance.pick(POOL), (entry) => ({ ...entry, category: chance.pick(CATEGORY_IDS) })),
  ({ rows }, chance) => rows.update(chance.pick(POOL), (entry) => ({ ...entry, checksum: chance.pick(["", "zz", "d41d8cd98f00b204e9800998ecf8427e"]) })),
  ({ rows }, chance) => rows.update(chance.pick(POOL), (entry) => (chance.chance(0.5) ? { ...entry, status: { kind: "refused" } } : { ...entry, categoryRefusal: "gone" })),
  ({ setCategories }, chance) => setCategories(settings(chance.chance(0.7), chance.pick(["/Users/me/Downloads", "/Volumes/Disk"]))),
  ({ setQueue }, chance) => setQueue(chance.pick(["default", "night"])),
  /** A plugin turned on or off, or its options made valid or not. */
  ({ setBlockedHosts }, chance) => setBlockedHosts(new Set(HOSTS.flatMap((host) => ["default", "night"].map((queue) => `${host}@${queue}`)).filter(() => chance.chance(0.2)))),
];

/** What the rows add up to, counted again from each row. */
function recount(dialog: Dialog) {
  return dialog.tallies.map(([tally, contribution]) => {
    const expected = untrack(() => sumOf(dialog.rows.entries().map(contribution)));
    return {
      amounts: KEYS.map((key) => [key, tally.amount(key), expected.amount(key)]),
      keys: PREFIXES.map((prefix) => [prefix, [...tally.keys(prefix)].sort(), [...expected.keys(prefix)].sort()]),
      prefixed: PREFIXES.flatMap((prefix) => expected.keys(prefix).map((key) => [key, tally.amount(key), expected.amount(key)])),
    };
  });
}

/** Every sum's amount and change count, by tally and key, to see which moved. */
const snapshot = (dialog: Dialog) => dialog.tallies.map(([tally]) => new Map([...KEYS, ...PREFIXES.flatMap((prefix) => tally.keys(prefix))].map((key) => [key, [tally.amount(key), tally.changes(key)] as const])));

/** One sequence of steps from its own seed, every sum compared with a recount after every step. */
function checkSequence(sequence: number) {
  const chance = random(SEED + sequence);
  const opened = dialog();
  for (let step = 0; step < STEPS; step += 1) {
    const before = snapshot(opened);
    chance.pick(OPERATIONS)(opened, chance);
    const counted = recount(opened);
    for (const { amounts, keys, prefixed } of counted) {
      [...amounts, ...prefixed].forEach(([key, kept, recounted]) => expect(kept, `sequence ${sequence}, step ${step}, ${String(key)}`).toBe(recounted));
      keys.forEach(([prefix, kept, recounted]) => expect(kept, `sequence ${sequence}, step ${step}, ${String(prefix)}`).toEqual(recounted));
    }
    opened.tallies.forEach(([tally], index) =>
      before[index]?.forEach(([amount, changes], key) => {
        if (tally.amount(key) !== amount) {
          expect(tally.changes(key), `sequence ${sequence}, step ${step}, changes of ${key}`).toBeGreaterThan(changes);
        }
      }),
    );
  }
  opened.dispose();
}

const CHUNKS = Array.from({ length: SEQUENCES / CHUNK }, (_, chunk) => chunk * CHUNK);

describe("the add dialog's running sums", () => {
  it.each(CHUNKS)("equal a recount from scratch after every step of random sequences %i and the next four", (first) => {
    for (let sequence = first; sequence < first + CHUNK; sequence += 1) {
      checkSequence(sequence);
    }
  });
});
