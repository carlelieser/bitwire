// The two rules that say whether a string in the code is text a person reads
// (A-150 addendum, P-80): POSITION (the string is the value of a property on
// PERSON_FACING, or an argument of a call that shows text) and PROSE, the
// catch-all (the string reads as words, wherever it sits, unless it is one of
// the things code writes that are not text for a person).

import { type Node, SyntaxKind } from "typescript/unstable/ast";
import { isCallExpression, isElementAccessExpression, isEnumMember, isExportDeclaration, isIdentifier, isImportAttribute, isImportDeclaration, isJsxAttribute, isJsxElement, isJsxFragment, isLiteralTypeNode, isModuleDeclaration, isNoSubstitutionTemplateLiteral, isPropertyAccessExpression, isPropertyAssignment, isPropertyDeclaration, isStringLiteral, isTemplateExpression, isComputedPropertyName, isExternalModuleReference } from "typescript/unstable/ast/is";

/** The attribute, prop and property names whose value a person reads or hears: the one list all of them use. */
export const PERSON_FACING: ReadonlySet<string> = new Set([
  "title", "aria-label", "aria-description", "placeholder", "alt", "label", "keep", "confirm", "body", "legend", "hint", "description", "message",
  "text", "defaultName", "summary", "emptyText", "submitLabel",
]);

/** Calls whose arguments are shown to a person: the shell's added-links notice and the toast helpers. */
export const UI_TEXT_CALLS: ReadonlySet<string> = new Set(["notifyAdded", "toast", "removedToast"]);

/** JSX attributes whose value is for the code, not for a person. */
const CODE_ATTRIBUTES: ReadonlySet<string> = new Set(["className", "class", "data-testid"]);

/** What only wraps a value, or chooses between values, one of which is shown. */
const WRAPPERS: ReadonlySet<SyntaxKind> = new Set([
  SyntaxKind.ParenthesizedExpression, SyntaxKind.AsExpression, SyntaxKind.SatisfiesExpression, SyntaxKind.NonNullExpression, SyntaxKind.JsxExpression,
]);

const CHOOSING: ReadonlySet<SyntaxKind> = new Set([SyntaxKind.AmpersandAmpersandToken, SyntaxKind.BarBarToken, SyntaxKind.QuestionQuestionToken]);

const FUNCTIONS: ReadonlySet<SyntaxKind> = new Set([SyntaxKind.ArrowFunction, SyntaxKind.FunctionExpression, SyntaxKind.FunctionDeclaration, SyntaxKind.MethodDeclaration]);

/** Marks a substitution in a template's static text. */
const HOLE = "{}";

const WORD = /^[("'“‘]*(\p{L}[\p{L}'’-]*\p{L})[.,;:!?…)"'”’]*$/u;
const CAPITALISED = /^[("'“‘]*\p{Lu}\p{Ll}+[.,;:!?…)"'”’]*$/u;

/** A string literal's, plain template's or template's static text, with a substitution as `{}`; else undefined. */
export function staticText(node: Node): string | undefined {
  if (isStringLiteral(node) || isNoSubstitutionTemplateLiteral(node)) {
    return node.text;
  }
  return isTemplateExpression(node) ? node.head.text + node.templateSpans.map((span) => HOLE + span.literal.text).join("") : undefined;
}

/** Words of two or more letters are separated by a space, or the text is one capitalised word ("Paused"). */
export function hasProse(text: string): boolean {
  const tokens = text.split(/\s+/).filter((token) => token !== "");
  const words = tokens.filter((token) => WORD.test(token));
  return words.length >= 2 || (words.length === 1 && tokens.some((token) => CAPITALISED.test(token)));
}

/** The text holds a word of two or more letters, which a template needs to be text at all. */
export function hasWord(text: string): boolean {
  return /\p{L}{2,}/u.test(text.replaceAll(HOLE, " "));
}

/** The text with a letter in it, unless it is a link. */
export function isWording(text: string): boolean {
  return /\p{L}/u.test(text) && !/^[a-z][a-z\d+.-]*:\/\/\S*$/i.test(text.trim());
}

function same(a: Node, b: Node): boolean {
  return a.kind === b.kind && a.pos === b.pos && a.end === b.end;
}

/** The node standing for `node`'s value as it is placed: past each wrapper and each choice it is a branch of. */
function slotOf(node: Node): Node {
  let slot = node;
  while (isWrapped(slot)) {
    slot = slot.parent;
  }
  return slot;
}

function isWrapped(node: Node): boolean {
  const parent = node.parent;
  if (parent.kind === SyntaxKind.ConditionalExpression) {
    const { whenTrue, whenFalse } = parent as Node & { whenTrue: Node; whenFalse: Node };
    return same(node, whenTrue) || same(node, whenFalse);
  }
  if (parent.kind === SyntaxKind.BinaryExpression) {
    return CHOOSING.has((parent as Node & { operatorToken: Node }).operatorToken.kind);
  }
  return WRAPPERS.has(parent.kind);
}

function nameOf(node: Node): string | undefined {
  return isIdentifier(node) || isStringLiteral(node) ? node.text : undefined;
}

function calleeName(call: Node): string | undefined {
  const callee = (call as Node & { expression: Node }).expression;
  return isPropertyAccessExpression(callee) ? nameOf(callee.name) : nameOf(callee);
}

/** The value of a property or prop on PERSON_FACING, an element's child expression, or an argument of a UI-text call. */
export function isPersonFacingPosition(node: Node): boolean {
  const slot = slotOf(node);
  const parent = slot.parent;
  if (isJsxAttribute(parent)) {
    return PERSON_FACING.has(nameOf(parent.name) ?? "");
  }
  if (isPropertyAssignment(parent)) {
    return same(parent.initializer, slot) && PERSON_FACING.has(nameOf(parent.name) ?? "");
  }
  if (isCallExpression(parent)) {
    return UI_TEXT_CALLS.has(calleeName(parent) ?? "") && parent.arguments.some((argument) => same(argument, slot));
  }
  return isJsxElement(parent) || isJsxFragment(parent);
}

/** Where code puts a string that is not text for a person: a key, a specifier, a type, a class, a test id, a link, CSS, a log line. */
export function isNotText(node: Node, text: string): boolean {
  return /:\/\/|^\//.test(text.trim()) || isKeyOrSpecifier(node) || isCodeAttribute(slotOf(node).parent) || isInsideStyleOrLog(node);
}

function isKeyOrSpecifier(node: Node): boolean {
  const parent = node.parent;
  if (isPropertyAssignment(parent) || isPropertyDeclaration(parent) || isEnumMember(parent) || isModuleDeclaration(parent)) {
    return same(parent.name, node);
  }
  if (isElementAccessExpression(parent)) {
    return same(parent.argumentExpression, node);
  }
  return isSpecifier(parent) || isCallToLoad(parent);
}

function isSpecifier(parent: Node): boolean {
  return isImportDeclaration(parent) || isExportDeclaration(parent) || isImportAttribute(parent) || isExternalModuleReference(parent) || isLiteralTypeNode(parent) || isComputedPropertyName(parent);
}

/** `require("x")` and `import("x")`. */
function isCallToLoad(parent: Node): boolean {
  const callee = isCallExpression(parent) ? parent.expression : undefined;
  return callee !== undefined && (callee.kind === SyntaxKind.ImportKeyword || (isIdentifier(callee) && callee.text === "require"));
}

function isCodeAttribute(parent: Node): boolean {
  return isJsxAttribute(parent) && CODE_ATTRIBUTES.has(nameOf(parent.name) ?? "");
}

/** Within a `style` prop, or an argument of a `console` call, up to the nearest function. */
function isInsideStyleOrLog(node: Node): boolean {
  for (let up: Node | undefined = node.parent; up !== undefined && !FUNCTIONS.has(up.kind); up = up.parent) {
    const isStyle = isJsxAttribute(up) && nameOf(up.name) === "style";
    const isLog = isCallExpression(up) && isPropertyAccessExpression(up.expression) && isIdentifier(up.expression.expression) && up.expression.expression.text === "console";
    if (isStyle || isLog) {
      return true;
    }
  }
  return false;
}
