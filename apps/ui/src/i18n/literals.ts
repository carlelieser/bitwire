// Finds text a person reads that a screen writes in its code instead of
// taking from the catalogue (A-150 addendum, Q3). It reads each file with the
// TypeScript compiler's own parser, as TSX. It sees JSX text, a string between
// braces among an element's children, and a string given to an attribute or
// prop on PERSON_FACING, each also as a branch of `?:`, `&&`, `||` or `??`.
// It does not see `.ts` modules or templates with substitutions.

import { createVirtualFileSystem } from "typescript/unstable/fs";
import { type Node, ScriptKind, type SourceFile, SyntaxKind } from "typescript/unstable/ast";
import { isBinaryExpression, isConditionalExpression, isIdentifier, isJsxAttribute, isJsxElement, isJsxExpression, isJsxFragment, isJsxText, isNoSubstitutionTemplateLiteral, isParenthesizedExpression, isStringLiteral } from "typescript/unstable/ast/is";
import { API } from "typescript/unstable/sync";

/** The attribute and prop names whose value a person reads or hears: the one list both use. */
export const PERSON_FACING: ReadonlySet<string> = new Set(["title", "aria-label", "aria-description", "placeholder", "alt", "label", "keep", "confirm", "body", "legend", "hint", "description", "message"]);

/** Operators whose either side may be what is shown. */
const CHOOSING: ReadonlySet<SyntaxKind> = new Set([SyntaxKind.AmpersandAmpersandToken, SyntaxKind.BarBarToken, SyntaxKind.QuestionQuestionToken]);

/** Where the parser is told the files are. */
const ROOT = "/scan/";

export interface Literal {
  line: number;
  text: string;
}

export interface Scan {
  /** The files the compiler returned, each read as TSX. */
  parsed: string[];
  literals: Record<string, Literal[]>;
}

/** The literals in each file, by path. */
export function findLiterals(files: Readonly<Record<string, string>>): Scan {
  const paths = Object.keys(files);
  const api = new API({ cwd: ROOT, fs: createVirtualFileSystem(Object.fromEntries(paths.map((path) => [ROOT + path, files[path] ?? ""]))) });
  try {
    const snapshot = api.updateSnapshot({ openFiles: paths.map((path) => ROOT + path) });
    const sources = paths.flatMap((path) => {
      const file = snapshot.getDefaultProjectForFile(ROOT + path)?.program.getSourceFile(ROOT + path);
      return file === undefined ? [] : [[path, asTsx(file, path)] as const];
    });
    return { parsed: sources.map(([path]) => path), literals: Object.fromEntries(sources.map(([path, file]) => [path, literalsIn(file)])) };
  } finally {
    api.close();
  }
}

function asTsx(file: SourceFile, path: string): SourceFile {
  if (file.scriptKind !== ScriptKind.TSX) {
    throw new Error(`Reading ${path} as TSX: the compiler returned script kind ${file.scriptKind}`);
  }
  return file;
}

function literalsIn(file: SourceFile): Literal[] {
  const found: Literal[] = [];
  const visit = (node: Node): undefined => {
    for (const shown of shownLiterals(node)) {
      const text = isJsxText(shown) ? wording(shown.text) : stringText(shown);
      if (text !== undefined) {
        found.push({ line: lineOf(file, shown), text });
      }
    }
    return node.forEachChild(visit);
  };
  visit(file);
  return found;
}

/** The nodes under `node` whose text, if written there, is put on screen. */
function shownLiterals(node: Node): Node[] {
  if (isJsxElement(node) || isJsxFragment(node)) {
    return node.children.flatMap((child) => (isJsxExpression(child) ? choices(child) : [child]));
  }
  const isPersonFacing = isJsxAttribute(node) && isIdentifier(node.name) && PERSON_FACING.has(node.name.text);
  return isPersonFacing && node.initializer !== undefined ? choices(node.initializer) : [];
}

/** What an expression may show: itself, or each branch it chooses between. */
function choices(node: Node): Node[] {
  if (isJsxExpression(node) || isParenthesizedExpression(node)) {
    return node.expression === undefined ? [] : choices(node.expression);
  }
  if (isConditionalExpression(node)) {
    return [...choices(node.whenTrue), ...choices(node.whenFalse)];
  }
  const isChoosing = isBinaryExpression(node) && CHOOSING.has(node.operatorToken.kind);
  return isChoosing ? [...choices(node.left), ...choices(node.right)] : [node];
}

/** A string literal's or plain template's text, when it holds words. */
function stringText(node: Node): string | undefined {
  return isStringLiteral(node) || isNoSubstitutionTemplateLiteral(node) ? wording(node.text) : undefined;
}

/** Text with a letter in it, unless it is a link. */
function wording(text: string): string | undefined {
  const trimmed = text.trim();
  const isLink = /^[a-z][a-z\d+.-]*:\/\/\S*$/i.test(trimmed);
  return /\p{L}/u.test(trimmed) && !isLink ? trimmed : undefined;
}

function lineOf(file: SourceFile, node: Node): number {
  const start = node.getStart(file);
  const offset = Math.max(0, file.text.slice(start).search(/\S/));
  return file.getLineAndCharacterOfPosition(start + offset).line + 1;
}
