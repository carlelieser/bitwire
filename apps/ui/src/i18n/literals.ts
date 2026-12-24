// Finds text a person reads that a screen writes in its code instead of
// taking from the catalogue (A-150 addendum, Q3). It reads each file with the
// TypeScript compiler's own parser, as TSX.

import { createVirtualFileSystem } from "typescript/unstable/fs";
import { type CallExpression, type Node, ScriptKind, type SourceFile } from "typescript/unstable/ast";
import { isCallExpression, isIdentifier, isJsxAttribute, isJsxExpression, isJsxText, isNoSubstitutionTemplateLiteral, isPropertyAccessExpression, isStringLiteral } from "typescript/unstable/ast/is";
import { API } from "typescript/unstable/sync";

/** The attributes a person reads or hears. */
const PERSON_FACING: ReadonlySet<string> = new Set(["title", "aria-label", "aria-description", "placeholder", "alt", "label"]);

/** The shell's calls that show a message, by the position of the argument that holds it. */
const SHELL_MESSAGES: Readonly<Record<string, number>> = { notifyAdded: 1 };

/** Where the parser is told the files are. */
const ROOT = "/scan/";

export interface Literal {
  line: number;
  text: string;
}

/** The literals in each file, by path; every file is read as TSX. */
export function findLiterals(files: Readonly<Record<string, string>>): Record<string, Literal[]> {
  const paths = Object.keys(files);
  const api = new API({ cwd: ROOT, fs: createVirtualFileSystem(Object.fromEntries(paths.map((path) => [ROOT + path, files[path] ?? ""]))) });
  try {
    const snapshot = api.updateSnapshot({ openFiles: paths.map((path) => ROOT + path) });
    return Object.fromEntries(paths.map((path) => [path, literalsIn(sourceFile(snapshot, path))]));
  } finally {
    api.close();
  }
}

function sourceFile(snapshot: ReturnType<API["updateSnapshot"]>, path: string): SourceFile {
  const file = snapshot.getDefaultProjectForFile(ROOT + path)?.program.getSourceFile(ROOT + path);
  if (file?.scriptKind !== ScriptKind.TSX) {
    throw new Error(`Reading ${path} as TSX: the compiler returned ${file === undefined ? "no file" : `script kind ${file.scriptKind}`}`);
  }
  return file;
}

function literalsIn(file: SourceFile): Literal[] {
  const found: Literal[] = [];
  const visit = (node: Node): undefined => {
    const text = literalText(node);
    if (text !== undefined) {
      found.push({ line: lineOf(file, node), text });
    }
    return node.forEachChild(visit);
  };
  visit(file);
  return found;
}

/** The text a person would read in `node`, when it is written there. */
function literalText(node: Node): string | undefined {
  if (isJsxText(node)) {
    return wording(node.text);
  }
  if (isJsxAttribute(node)) {
    const isPersonFacing = isIdentifier(node.name) && PERSON_FACING.has(node.name.text);
    return isPersonFacing ? attributeText(node.initializer) : undefined;
  }
  return isCallExpression(node) ? shellMessage(node) : undefined;
}

function attributeText(value: Node | undefined): string | undefined {
  const literal = value !== undefined && isJsxExpression(value) ? value.expression : value;
  return literal === undefined ? undefined : stringText(literal);
}

function shellMessage(call: CallExpression): string | undefined {
  const callee = call.expression;
  const position = isPropertyAccessExpression(callee) && isIdentifier(callee.name) ? SHELL_MESSAGES[callee.name.text] : undefined;
  const argument = position === undefined ? undefined : call.arguments[position];
  return argument === undefined ? undefined : stringText(argument);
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
