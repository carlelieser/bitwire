import { readdirSync } from "node:fs";
import { fileURLToPath } from "node:url";

import { beforeAll, describe, expect, it } from "vitest";

import { type Allowlist, checkAllowlist } from "./allowlist";
import ALLOWED from "./literals.allowlist.json";
import { FAILING, IGNORED } from "./literals.fixtures";
import { findLiterals, type Literal, type Scan } from "./literals";

/** Every screen file: each non-test `.tsx` under `src`, test support aside. */
const SCREENS = import.meta.glob<string>(["../**/*.tsx", "!../**/*.test.tsx", "!../testing/**"], { query: "?raw", import: "default", eager: true });

const screens = Object.fromEntries(Object.entries(SCREENS).map(([path, text]) => [path.replace(/^\.\.\//, "src/"), text]));

/** The same files, counted on disk without the bundler. */
const onDisk = readdirSync(fileURLToPath(new URL("..", import.meta.url)), { recursive: true, encoding: "utf8" })
  .map((path) => `src/${path.replaceAll("\\", "/")}`)
  .filter((path) => path.endsWith(".tsx") && !path.endsWith(".test.tsx") && !path.startsWith("src/testing/"));

const LIST: Allowlist = { name: "src/i18n/literals.allowlist.json", counted: "strings outside the catalogue", counts: ALLOWED };

const fixture = (name: string) => `fixtures/${name}.tsx`;

/** One file holding every failing form. */
const CANARY = Object.values(FAILING)
  .map(({ source }, index) => source.replace("export const A ", `export const A${index} `))
  .join("\n");

let scan: Scan = { parsed: [], literals: {} };

beforeAll(() => {
  const sources: [string, string][] = [...Object.entries(FAILING).map(([name, { source }]): [string, string] => [name, source]), ...Object.entries(IGNORED)];
  const fixtures = Object.fromEntries(sources.map(([name, source]) => [fixture(name), source]));
  scan = findLiterals({ ...fixtures, [fixture("canary")]: CANARY, ...screens });
});

const lines = (files: Readonly<Record<string, readonly Literal[]>>) => Object.fromEntries(Object.entries(files).map(([file, literals]) => [file, literals.map((literal) => literal.line)]));

describe("the strings a screen writes outside the catalogue", () => {
  it.each(Object.entries(FAILING))("are found in %s", (name, { text }) => {
    expect(scan.literals[fixture(name)]?.map((literal) => literal.text)).toEqual([text]);
  });

  it.each(Object.keys(IGNORED))("leave alone %s", (name) => {
    expect(scan.literals[fixture(name)]).toEqual([]);
  });

  it("are all found in one file that holds every failing form, which the allowlist then fails", () => {
    const texts = Object.values(FAILING).map(({ text }) => text);

    expect(scan.literals[fixture("canary")]?.map((literal) => literal.text)).toEqual(texts);
    expect(checkAllowlist(lines({ "src/canary.tsx": scan.literals[fixture("canary")] ?? [] }), { ...LIST, counts: {} })).toHaveLength(1);
  });

  it("are read from every screen file on disk, each as TSX", () => {
    expect(onDisk.length).toBeGreaterThan(0);
    expect(scan.parsed.filter((path) => path.startsWith("src/")).sort()).toEqual([...onDisk].sort());
    expect(() => findLiterals({ "fixtures/module.ts": "export const kind = 'running';" })).toThrow("Reading fixtures/module.ts as TSX: the compiler returned script kind");
  });

  it("are reported with their line, in a file the allowlist does not name", () => {
    expect(scan.literals[fixture("jsxTextBesideValue")]?.[0]?.line).toBe(2);
    expect(checkAllowlist({ "src/a.tsx": [2, 9] }, { ...LIST, counts: {} })).toEqual(["src/a.tsx: 2 strings outside the catalogue (lines 2, 9), 0 allowed in src/i18n/literals.allowlist.json"]);
  });

  it("may only fall: a count above what is found fails until it is lowered", () => {
    const list = { ...LIST, counts: { "src/a.tsx": 3, "src/gone.tsx": 1 } };

    expect(checkAllowlist({ "src/a.tsx": [4, 8, 9] }, list)).toEqual(["src/gone.tsx: 1 allowed in src/i18n/literals.allowlist.json but 0 found; remove its entry"]);
    expect(checkAllowlist({ "src/a.tsx": [4], "src/gone.tsx": [1] }, list)).toEqual(["src/a.tsx: 3 allowed in src/i18n/literals.allowlist.json but 1 found; lower its count to 1"]);
  });

  it("are listed by file, in order, each with a count above 0", () => {
    expect(checkAllowlist({ "src/a.tsx": [1], "src/b.tsx": [1] }, { ...LIST, counts: { "src/b.tsx": 1, "src/a.tsx": 1 } })).toEqual(["src/i18n/literals.allowlist.json is not sorted by file"]);
    expect(checkAllowlist({}, { ...LIST, counts: { "src/a.tsx": 0 } })).toEqual(["src/a.tsx: 0 in src/i18n/literals.allowlist.json is not a count above 0; remove the entry"]);
  });

  it("stay within the allowlist in every screen file", () => {
    expect(checkAllowlist(lines(Object.fromEntries(Object.keys(screens).map((path) => [path, scan.literals[path] ?? []]))), LIST)).toEqual([]);
  });
});
