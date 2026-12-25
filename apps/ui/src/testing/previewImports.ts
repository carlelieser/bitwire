// Which shipped files reach into `src/preview/`, the dev-only fake engine
// (A-150 addendum, P-80): the literal check leaves it out because the release
// build holds none of it, and this is what keeps that true whatever the
// bundler drops.

import { posix } from "node:path";

import { type Node, type SourceFile, SyntaxKind } from "typescript/unstable/ast";
import { isCallExpression, isExportDeclaration, isIdentifier, isImportDeclaration, isStringLiteral } from "typescript/unstable/ast/is";

import { readSources } from "../i18n/literals";

/** Files that may import the preview: the preview itself, test support and the one fake the tests build. */
const MAY_IMPORT = [/^src\/preview\//, /^src\/testing\//, /^src\/request\/fakeApi\.ts$/, /\.test\.tsx?$/];

/** The module names a file imports, exports from, `import()`s or `require`s. */
function moduleNames(file: SourceFile): string[] {
  const names: string[] = [];
  const visit = (node: Node): undefined => {
    const name = nameOf(node);
    if (name !== undefined) {
      names.push(name);
    }
    return node.forEachChild(visit);
  };
  visit(file);
  return names;
}

function nameOf(node: Node): string | undefined {
  if (isImportDeclaration(node) || isExportDeclaration(node)) {
    const specifier = node.moduleSpecifier;
    return specifier !== undefined && isStringLiteral(specifier) ? specifier.text : undefined;
  }
  const [argument] = isCallExpression(node) && isLoad(node.expression) ? node.arguments : [];
  return argument !== undefined && isStringLiteral(argument) ? argument.text : undefined;
}

/** The callee of `import("x")` or `require("x")`. */
function isLoad(callee: Node): boolean {
  const isRequire = isIdentifier(callee) && callee.text === "require";
  return isRequire || callee.kind === SyntaxKind.ImportKeyword;
}

/** Each file that imports from `src/preview/` without being allowed to, as `path imports module`. */
export function previewImporters(files: Readonly<Record<string, string>>): string[] {
  const names = readSources(files, moduleNames);
  return Object.entries(names)
    .filter(([path]) => !MAY_IMPORT.some((pattern) => pattern.test(path)))
    .flatMap(([path, modules]) => modules.filter((name) => reachesPreview(path, name)).map((name) => `${path} imports ${name}`))
    .sort();
}

function reachesPreview(from: string, name: string): boolean {
  return name.startsWith(".") && /^src\/preview(\/|$)/.test(posix.join(posix.dirname(from), name));
}
