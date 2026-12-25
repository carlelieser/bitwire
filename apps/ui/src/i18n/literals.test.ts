import { readdirSync } from "node:fs";
import { fileURLToPath } from "node:url";

import { ScriptKind } from "typescript/unstable/ast";
import { beforeAll, describe, expect, it } from "vitest";

import { type Allowlist, checkAllowlist } from "./allowlist";
import ALLOWED from "./literals.allowlist.json";
import { FAILING, FAILING_BESIDE_COMPARED, IGNORED } from "./literals.fixtures";
import { checkKind, findLiterals, type Literal, type Scan } from "./literals";
import { isScannedJson, isScannedSource, jsonWordingLines } from "./literalSources";

/** Every file the check reads, by path under the app. */
const SOURCES = import.meta.glob<string>(["../**/*.ts", "../**/*.tsx", "../**/*.json"], { query: "?raw", import: "default", eager: true });

/** The bundler writes a file beside this one as `./name`, and the rest as `../folder/name`. */
const files = Object.fromEntries(Object.entries(SOURCES).map(([path, text]) => [path.replace(/^\.\.\//, "src/").replace(/^\.\//, "src/i18n/"), text]));
const sources = Object.fromEntries(Object.entries(files).filter(([path]) => isScannedSource(path)));
const wordings = Object.fromEntries(Object.entries(files).filter(([path]) => isScannedJson(path)));

/** The same files, listed on disk without the bundler. */
const onDisk = readdirSync(fileURLToPath(new URL("..", import.meta.url)), { recursive: true, encoding: "utf8" }).map((path) => `src/${path.replaceAll("\\", "/")}`);

const LIST: Allowlist = {
  name: "src/i18n/literals.allowlist.json",
  counted: "strings outside the catalogue",
  counts: ALLOWED,
  fix: "Put each string in the catalogue (apps/ui/README.md, Strings and the catalogue); never raise a count or add a file to the allowlist",
};

const extension = (name: string) => (FAILING[name]?.ext ?? "tsx");
const fixture = (name: string, ext = extension(name)) => `fixtures/${name}.${ext}`;

/** One file per kind holding every failing form of that kind. */
const canary = (ext: "ts" | "tsx") =>
  Object.values(FAILING)
    .filter((failing) => (failing.ext ?? "tsx") === ext)
    .map(({ source }, index) => source.replace("export const A ", `export const A${index} `))
    .join("\n");

let scan: Scan = { parsed: [], literals: {} };

beforeAll(() => {
  const found = Object.entries(FAILING).map(([name, { source }]): [string, string] => [fixture(name), source]);
  const ignored = Object.entries(IGNORED).map(([name, source]): [string, string] => [fixture(name, "tsx"), source]);
  const beside = Object.entries(FAILING_BESIDE_COMPARED).map(([name, { source }]): [string, string] => [fixture(name, "ts"), source]);
  scan = findLiterals({ ...Object.fromEntries([...found, ...ignored, ...beside]), "fixtures/canary.tsx": canary("tsx"), "fixtures/canary.ts": canary("ts"), ...sources });
});

const lines = (found: Readonly<Record<string, readonly Literal[]>>) => Object.fromEntries(Object.entries(found).map(([file, literals]) => [file, literals.map((literal) => literal.line)]));

/** Everything the check counts in the real files: source literals, and the wording entries of JSON files. */
const counted = () => ({ ...lines(Object.fromEntries(Object.keys(sources).map((path) => [path, scan.literals[path] ?? []]))), ...Object.fromEntries(Object.entries(wordings).map(([path, text]) => [path, jsonWordingLines(text)])) });

describe("the strings the code writes outside the catalogue", () => {
  it.each(Object.entries(FAILING))("are found in %s", (name, { text }) => {
    expect(scan.literals[fixture(name)]?.map((literal) => literal.text)).toEqual([text]);
  });

  it.each(Object.entries(FAILING_BESIDE_COMPARED))("are found beside a compared string only, in %s", (name, { texts }) => {
    expect(scan.literals[fixture(name, "ts")]?.map((literal) => literal.text)).toEqual(texts);
  });

  it.each(Object.keys(IGNORED))("leave alone %s", (name) => {
    expect(scan.literals[fixture(name, "tsx")]).toEqual([]);
  });

  it.each(["ts", "tsx"] as const)("are all found in one .%s file that holds every failing form, which the allowlist then fails", (ext) => {
    const texts = Object.values(FAILING).filter((failing) => (failing.ext ?? "tsx") === ext).map(({ text }) => text);
    const found = scan.literals[`fixtures/canary.${ext}`] ?? [];

    expect(found.map((literal) => literal.text)).toEqual(texts);
    expect(checkAllowlist(lines({ [`src/canary.${ext}`]: found }), { ...LIST, counts: {} })).toHaveLength(1);
  });

  it("are read from every .ts and .tsx file on disk, each as the kind its name says", () => {
    const expected = onDisk.filter((path) => isScannedSource(path));

    expect(expected.length).toBeGreaterThan(0);
    expect(scan.parsed.filter((path) => path.startsWith("src/")).sort()).toEqual([...expected].sort());
    expect(() => checkKind("a.ts", ScriptKind.TSX)).toThrow("Reading a.ts as TS: the compiler returned script kind");
    expect(() => checkKind("a.tsx", ScriptKind.TS)).toThrow("Reading a.tsx as TSX: the compiler returned script kind");
    expect(() => checkKind("a.js", ScriptKind.JS)).toThrow("only .ts and .tsx files are read");
  });

  it("leave out tests, their support, the check itself and the preview, and nothing else", () => {
    const skipped = onDisk.filter((path) => /\.tsx?$/.test(path) && !isScannedSource(path));
    const isTestFile = (path: string) => /\.test\.tsx?$|^src\/testing\/|^src\/preview\//.test(path);

    expect(skipped.filter((path) => !isTestFile(path)).sort()).toEqual([
      "src/add/pluginHarness.tsx",
      "src/i18n/allowlist.ts",
      "src/i18n/literalRules.ts",
      "src/i18n/literalSources.ts",
      "src/i18n/literals.fixtures.ts",
      "src/i18n/literals.ts",
    ]);
    expect(isScannedSource("src/add/other.tsx")).toBe(true);
    expect(isScannedSource("src/anywhere/other.fixtures.ts")).toBe(true);
    expect(isScannedSource("src/i18n/literals.fixtures.ts")).toBe(false);
    expect(readdirSync(fileURLToPath(new URL("..", import.meta.url)), { recursive: true, encoding: "utf8" }).filter((path) => path.endsWith(".json") && isScannedJson(`src/${path}`)).map((path) => `src/${path}`).sort()).toEqual(Object.keys(wordings).sort());
  });

  it("are reported with their line, in a file the allowlist does not name", () => {
    expect(scan.literals[fixture("jsxTextBesideValue")]?.[0]?.line).toBe(2);
    expect(checkAllowlist({ "src/a.tsx": [2, 9] }, { ...LIST, counts: {} })).toEqual(["src/a.tsx: 2 strings outside the catalogue (lines 2, 9), 0 allowed in src/i18n/literals.allowlist.json. " + LIST.fix]);
  });

  it("are counted in a JSON wording file by entry", () => {
    expect(jsonWordingLines('{\n  "a": "keychain unavailable",\n  "b": 3,\n  "c": "no free name"\n}')).toEqual([2, 4]);
    expect(wordings["src/jobs/failureDetails.json"]).toBeDefined();
    expect(counted()["src/jobs/failureDetails.json"]?.length).toBe(ALLOWED["src/jobs/failureDetails.json" as keyof typeof ALLOWED]);
  });

  it("may only fall: a count above what is found fails until it is lowered", () => {
    const list = { ...LIST, counts: { "src/a.tsx": 3, "src/gone.ts": 1 } };

    expect(checkAllowlist({ "src/a.tsx": [4, 8, 9] }, list)).toEqual(["src/gone.ts: 1 allowed in src/i18n/literals.allowlist.json but 0 found; remove its entry"]);
    expect(checkAllowlist({ "src/a.tsx": [4], "src/gone.ts": [1] }, list)).toEqual(["src/a.tsx: 3 allowed in src/i18n/literals.allowlist.json but 1 found; lower its count to 1"]);
  });

  it("are listed by file, in order, each with a count above 0", () => {
    expect(checkAllowlist({ "src/a.tsx": [1], "src/b.tsx": [1] }, { ...LIST, counts: { "src/b.tsx": 1, "src/a.tsx": 1 } })).toEqual(["src/i18n/literals.allowlist.json is not sorted by file"]);
    expect(checkAllowlist({}, { ...LIST, counts: { "src/a.tsx": 0 } })).toEqual(["src/a.tsx: 0 in src/i18n/literals.allowlist.json is not a count above 0; remove the entry"]);
  });

  it("stay within the allowlist in every file", () => {
    expect(checkAllowlist(counted(), LIST)).toEqual([]);
  });
});
