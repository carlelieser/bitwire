// Two rules say a string is text a person reads: POSITION (a PERSON_FACING property or a UI-text call argument) and PROSE (it reads as words, unless it is code).

import { type Node, SyntaxKind } from "typescript/unstable/ast";
import { isBinaryExpression, isCallExpression, isCaseClause, isElementAccessExpression, isEnumMember, isExportDeclaration, isIdentifier, isImportAttribute, isImportDeclaration, isJsxAttribute, isJsxElement, isJsxFragment, isLiteralTypeNode, isModuleDeclaration, isNoSubstitutionTemplateLiteral, isPropertyAccessExpression, isPropertyAssignment, isPropertyDeclaration, isStringLiteral, isTemplateExpression, isComputedPropertyName, isExternalModuleReference } from "typescript/unstable/ast/is";

export const PERSON_FACING: ReadonlySet<string> = new Set([
  "title", "aria-label", "aria-description", "placeholder", "alt", "label", "keep", "confirm", "body", "legend", "hint", "description", "message",
  "text", "defaultName", "summary", "emptyText", "submitLabel",
]);

export const UI_TEXT_CALLS: ReadonlySet<string> = new Set(["notifyAdded", "toast", "removedToast"]);

const CODE_ATTRIBUTES: ReadonlySet<string> = new Set(["className", "class", "data-testid", "triggerClass"]);

const WRAPPERS: ReadonlySet<SyntaxKind> = new Set([
  SyntaxKind.ParenthesizedExpression, SyntaxKind.AsExpression, SyntaxKind.SatisfiesExpression, SyntaxKind.NonNullExpression, SyntaxKind.JsxExpression,
]);

const CHOOSING: ReadonlySet<SyntaxKind> = new Set([SyntaxKind.AmpersandAmpersandToken, SyntaxKind.BarBarToken, SyntaxKind.QuestionQuestionToken]);

const COMPARING: ReadonlySet<SyntaxKind> = new Set([SyntaxKind.EqualsEqualsEqualsToken, SyntaxKind.ExclamationEqualsEqualsToken, SyntaxKind.EqualsEqualsToken, SyntaxKind.ExclamationEqualsToken]);

const FUNCTIONS: ReadonlySet<SyntaxKind> = new Set([SyntaxKind.ArrowFunction, SyntaxKind.FunctionExpression, SyntaxKind.FunctionDeclaration, SyntaxKind.MethodDeclaration]);

const HOLE = "{}";

const WORD = /^[("'“‘]*(\p{L}[\p{L}'’-]*\p{L})[.,;:!?…)"'”’]*$/u;
const CAPITALISED = /^[("'“‘]*\p{Lu}\p{Ll}+[.,;:!?…)"'”’]*$/u;

export function staticText(node: Node): string | undefined {
  if (isStringLiteral(node) || isNoSubstitutionTemplateLiteral(node)) {
    return node.text;
  }
  return isTemplateExpression(node) ? node.head.text + node.templateSpans.map((span) => HOLE + span.literal.text).join("") : undefined;
}

// Also one capitalised word ("Paused").
export function hasProse(text: string): boolean {
  const tokens = text.split(/\s+/).filter((token) => token !== "");
  const words = tokens.filter((token) => WORD.test(token));
  return words.length >= 2 || (words.length === 1 && tokens.some((token) => CAPITALISED.test(token)));
}

export function hasWord(text: string): boolean {
  return /\p{L}{2,}/u.test(text.replaceAll(HOLE, " "));
}

export function isWording(text: string): boolean {
  return /\p{L}/u.test(text) && !/^[a-z][a-z\d+.-]*:\/\/\S*$/i.test(text.trim());
}

function same(a: Node, b: Node): boolean {
  return a.kind === b.kind && a.pos === b.pos && a.end === b.end;
}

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

const URL_TEXT = /^[a-z][a-z\d+.-]*:\/\/\S*$/i;
const PATH_TEXT = /^\/\S*$/;

export function isNotText(node: Node, text: string): boolean {
  const isLink = URL_TEXT.test(text) || PATH_TEXT.test(text);
  const isCode = isKeyOrSpecifier(node) || isCompared(node) || isCodeAttribute(slotOf(node).parent);
  return isLink || isCode || isInsideStyleOrLog(node);
}

// A compared string is never itself shown.
function isCompared(node: Node): boolean {
  const parent = node.parent;
  if (isCaseClause(parent)) {
    return same(parent.expression, node);
  }
  return isBinaryExpression(parent) && COMPARING.has(parent.operatorToken.kind);
}

function isKeyOrSpecifier(node: Node): boolean {
  const parent = node.parent;
  if (isNamedByString(parent)) {
    return same(parent.name, node);
  }
  if (isElementAccessExpression(parent)) {
    return same(parent.argumentExpression, node);
  }
  return isSpecifier(parent) || isCallToLoad(parent);
}

function isNamedByString(parent: Node): parent is Node & { name: Node } {
  const isMember = isPropertyAssignment(parent) || isPropertyDeclaration(parent) || isEnumMember(parent);
  return isMember || isModuleDeclaration(parent);
}

function isSpecifier(parent: Node): boolean {
  const isModuleName = isImportDeclaration(parent) || isExportDeclaration(parent) || isExternalModuleReference(parent);
  const isTypeOrName = isImportAttribute(parent) || isLiteralTypeNode(parent) || isComputedPropertyName(parent);
  return isModuleName || isTypeOrName;
}

function isCallToLoad(parent: Node): boolean {
  const callee = isCallExpression(parent) ? parent.expression : undefined;
  if (callee === undefined) {
    return false;
  }
  const isRequire = isIdentifier(callee) && callee.text === "require";
  return isRequire || callee.kind === SyntaxKind.ImportKeyword;
}

function isCodeAttribute(parent: Node): boolean {
  return isJsxAttribute(parent) && CODE_ATTRIBUTES.has(nameOf(parent.name) ?? "");
}

function isConsoleCall(node: Node): boolean {
  if (!isCallExpression(node) || !isPropertyAccessExpression(node.expression)) {
    return false;
  }
  const receiver = node.expression.expression;
  return isIdentifier(receiver) && receiver.text === "console";
}

function isInsideStyleOrLog(node: Node): boolean {
  for (let up: Node | undefined = node.parent; up !== undefined && !FUNCTIONS.has(up.kind); up = up.parent) {
    const isStyle = isJsxAttribute(up) && nameOf(up.name) === "style";
    if (isStyle || isConsoleCall(up)) {
      return true;
    }
  }
  return false;
}
