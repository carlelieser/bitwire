// Which shipped files reach into the dev-only fake engine, directly or through
// the test support that holds it (A-150 addendum, P-80). The literal check
// leaves `src/preview/` out because the release build holds none of it; this
// is what keeps that true whatever the bundler drops.
//
// Not seen: a specifier built at run time from a variable, `new URL(path,
// import.meta.url)`, and a glob pattern that reaches the folder only through a
// wildcard in an earlier segment. The release build's marker guard
// (`vite.config.ts`) is the backstop for a bundled fake engine.

import { posix } from "node:path";

import { type Node, type SourceFile, SyntaxKind } from "typescript/unstable/ast";
import { isArrayLiteralExpression, isCallExpression, isExportDeclaration, isExternalModuleReference, isIdentifier, isImportDeclaration, isNoSubstitutionTemplateLiteral, isPropertyAccessExpression, isStringLiteral, isTemplateExpression } from "typescript/unstable/ast/is";

import { readSources } from "../i18n/literals";

interface Fence {
  /** What may not be imported: a path under `src`. */
  target: RegExp;
  /** Who may import it, by path. */
  importers: RegExp[];
}

const TESTS = /\.test\.tsx?$/;

/** The preview is for itself, test support, the one fake the tests build, and tests; test support and that fake are for the same and the one harness that builds on them. */
const FENCES: Fence[] = [
  { target: /^src\/preview(\/|$)/, importers: [/^src\/preview\//, /^src\/testing\//, /^src\/request\/fakeApi\.ts$/, TESTS] },
  { target: /^src\/(testing(\/|$)|request\/fakeApi(\.ts)?$)/, importers: [/^src\/preview\//, /^src\/testing\//, /^src\/add\/pluginHarness\.tsx$/, TESTS] },
];

/** The module names a file imports, exports from, `import()`s, `require`s, or globs. */
function moduleNames(file: SourceFile): string[] {
  const names: string[] = [];
  const visit = (node: Node): undefined => {
    names.push(...namesIn(node));
    return node.forEachChild(visit);
  };
  visit(file);
  return names;
}

function namesIn(node: Node): string[] {
  if (isImportDeclaration(node) || isExportDeclaration(node)) {
    return textOf(node.moduleSpecifier);
  }
  if (isExternalModuleReference(node)) {
    return textOf(node.expression);
  }
  if (!isCallExpression(node)) {
    return [];
  }
  const [argument] = node.arguments;
  if (isLoad(node.expression)) {
    return textOf(argument);
  }
  const isGlob = isPropertyAccessExpression(node.expression) && node.expression.name.text === "glob";
  return isGlob && argument !== undefined && isArrayLiteralExpression(argument) ? argument.elements.flatMap((element) => textOf(element)) : isGlob ? textOf(argument) : [];
}

/** The fixed text of a string, plain template or template's start: what the path begins with. */
function textOf(node: Node | undefined): string[] {
  if (node === undefined) {
    return [];
  }
  if (isStringLiteral(node) || isNoSubstitutionTemplateLiteral(node)) {
    return [node.text.replace(/^!/, "")];
  }
  return isTemplateExpression(node) ? [node.head.text] : [];
}

/** The callee of `import("x")` or `require("x")`. */
function isLoad(callee: Node): boolean {
  const isRequire = isIdentifier(callee) && callee.text === "require";
  return isRequire || callee.kind === SyntaxKind.ImportKeyword;
}

/** Each file that imports across a fence it is not allowed through, as `path imports module`. */
export function previewImporters(files: Readonly<Record<string, string>>): string[] {
  const names = readSources(files, moduleNames);
  return Object.entries(names)
    .flatMap(([path, modules]) => modules.filter((name) => crossesFence(path, name)).map((name) => `${path} imports ${name}`))
    .sort();
}

function crossesFence(from: string, name: string): boolean {
  if (!name.startsWith(".")) {
    return false;
  }
  const target = posix.join(posix.dirname(from), name);
  return FENCES.some((fence) => fence.target.test(target) && !fence.importers.some((pattern) => pattern.test(from)));
}
