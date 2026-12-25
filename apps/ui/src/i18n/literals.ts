// Finds text a person reads that the code writes instead of taking from the
// catalogue (A-150 addendum, P-80). It reads each `.ts` and `.tsx` file with
// the TypeScript compiler's own parser, JSX text and everything outside JSX
// alike, and decides each string or template by the two rules in
// `literalRules.ts`: where it sits (a property or prop on PERSON_FACING, an
// argument of a call that shows text) and what it reads as (words).

import { createVirtualFileSystem } from "typescript/unstable/fs";
import { type Node, ScriptKind, type SourceFile } from "typescript/unstable/ast";
import { isJsxText, isTemplateExpression } from "typescript/unstable/ast/is";
import { API } from "typescript/unstable/sync";

import { hasProse, hasWord, isNotText, isPersonFacingPosition, isWording, staticText } from "./literalRules";

/** Where the parser is told the files are. */
const ROOT = "/scan/";

/** Which rule found it: JSX text, the position rule, or the prose rule. */
export type Rule = "jsx" | "position" | "prose";

export interface Literal {
  line: number;
  text: string;
  rule: Rule;
}

export interface Scan {
  /** The files the compiler returned, each read as the kind its extension names. */
  parsed: string[];
  literals: Record<string, Literal[]>;
}

/** The literals in each file, by path. */
export function findLiterals(files: Readonly<Record<string, string>>): Scan {
  const read = readSources(files, literalsIn);
  return { parsed: Object.keys(read), literals: read };
}

/** Parses each file as the kind its extension names and gives `read` the parsed file, while the parser is open; the result by path. */
export function readSources<T>(files: Readonly<Record<string, string>>, read: (file: SourceFile) => T): Record<string, T> {
  const paths = Object.keys(files);
  const api = new API({ cwd: ROOT, fs: createVirtualFileSystem(Object.fromEntries(paths.map((path) => [ROOT + path, files[path] ?? ""]))) });
  try {
    const snapshot = api.updateSnapshot({ openFiles: paths.map((path) => ROOT + path) });
    const sources = paths.flatMap((path) => {
      const file = snapshot.getDefaultProjectForFile(ROOT + path)?.program.getSourceFile(ROOT + path);
      return file === undefined ? [] : [[path, read(checkedKind(file, path))] as const];
    });
    return Object.fromEntries(sources);
  } finally {
    api.close();
  }
}

function checkedKind(file: SourceFile, path: string): SourceFile {
  checkKind(path, file.scriptKind);
  return file;
}

/** A `.tsx` file must come back as TSX and a `.ts` file as TS; any other file is not read. */
export function checkKind(path: string, kind: ScriptKind): void {
  const expected = path.endsWith(".tsx") ? ScriptKind.TSX : path.endsWith(".ts") ? ScriptKind.TS : undefined;
  if (expected === undefined) {
    throw new Error(`Reading ${path}: only .ts and .tsx files are read`);
  }
  if (kind !== expected) {
    throw new Error(`Reading ${path} as ${ScriptKind[expected]}: the compiler returned script kind ${kind}`);
  }
}

function literalsIn(file: SourceFile): Literal[] {
  const found: Literal[] = [];
  const visit = (node: Node): undefined => {
    const shown = isJsxText(node) ? wordingOf(node.text) : shownText(node);
    if (shown !== undefined) {
      found.push({ line: lineOf(file, node), ...shown });
    }
    return node.forEachChild(visit);
  };
  visit(file);
  return found;
}

function wordingOf(text: string): Omit<Literal, "line"> | undefined {
  const trimmed = text.trim();
  return isWording(trimmed) ? { text: trimmed, rule: "jsx" } : undefined;
}

/** The text of a string or template that a person reads, by position or by prose; else undefined. */
function shownText(node: Node): Omit<Literal, "line"> | undefined {
  const text = staticText(node)?.trim();
  if (text === undefined) {
    return undefined;
  }
  if (isPersonFacingPosition(node)) {
    const isTemplate = isTemplateExpression(node);
    return isWording(text) && (!isTemplate || hasWord(text)) ? { text, rule: "position" } : undefined;
  }
  return hasProse(text) && !isNotText(node, text) ? { text, rule: "prose" } : undefined;
}

function lineOf(file: SourceFile, node: Node): number {
  const start = node.getStart(file);
  const offset = Math.max(0, file.text.slice(start).search(/\S/));
  return file.getLineAndCharacterOfPosition(start + offset).line + 1;
}
