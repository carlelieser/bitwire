// Writes Fluent's parsed messages back as FTL text, so the test locales are
// catalogues of their own, generated from en-US (A-150).

import type { Expression, Literal, Message, NamedArgument, Pattern, PatternElement, SelectExpression, Term } from "@fluent/bundle/esm/ast.js";

const INDENT = "    ";

/** The entries as one FTL text. */
export function writeEntries(entries: readonly (Message | Term)[]): string {
  return entries.map(writeEntry).join("");
}

function writeEntry(entry: Message | Term): string {
  const value = entry.value === null ? "" : ` ${writePattern(entry.value, INDENT)}`;
  const attributes = Object.entries(entry.attributes).map(([name, pattern]) => `\n${INDENT}.${name} = ${writePattern(pattern, INDENT + INDENT)}`);
  return `${entry.id} =${value}${attributes.join("")}\n`;
}

/** A pattern after `=` or a variant key; its later lines carry `indent`. */
function writePattern(pattern: Pattern, indent: string): string {
  const elements: readonly PatternElement[] = typeof pattern === "string" ? [pattern] : pattern;
  return elements.map((element) => (typeof element === "string" ? writeText(element, indent) : writePlaceable(element, indent))).join("");
}

/** Text, with braces escaped and each later line indented; a line may not start with a character FTL reads as syntax. */
function writeText(text: string, indent: string): string {
  const escaped = text.replace(/[{}]/g, (brace) => `{ "${brace}" }`);
  return escaped
    .split("\n")
    .map((line, index) => (index === 0 ? line : `${indent}${line.replace(/^[[*.]/, (mark) => `{ "${mark}" }`)}`))
    .join("\n");
}

function writePlaceable(expression: Expression, indent: string): string {
  return expression.type === "select" ? writeSelect(expression, indent) : `{ ${writeExpression(expression)} }`;
}

function writeSelect(select: SelectExpression, indent: string): string {
  const variants = select.variants.map((variant, index) => {
    const mark = index === select.star ? "*" : " ";
    return `\n${indent}${mark}[${writeLiteral(variant.key, false)}] ${writePattern(variant.value, indent + INDENT)}`;
  });
  return `{ ${writeExpression(select.selector)} ->${variants.join("")}\n${indent}}`;
}

function writeExpression(expression: Expression): string {
  switch (expression.type) {
    case "var":
      return `$${expression.name}`;
    case "mesg":
      return expression.attr === null ? expression.name : `${expression.name}.${expression.attr}`;
    case "term":
      return `-${expression.name}${expression.attr === null ? "" : `.${expression.attr}`}${writeArgs(expression.args)}`;
    case "func":
      return `${expression.name}${writeArgs(expression.args) || "()"}`;
    case "select":
      return writeSelect(expression, INDENT);
    case "str":
    case "num":
      return writeLiteral(expression, true);
  }
}

function writeArgs(args: readonly (Expression | NamedArgument)[]): string {
  if (args.length === 0) {
    return "";
  }
  return `(${args.map((arg) => (arg.type === "narg" ? `${arg.name}: ${writeLiteral(arg.value, true)}` : writeExpression(arg))).join(", ")})`;
}

/** A literal; a string literal is quoted in a placeable and bare as a variant key. */
function writeLiteral(literal: Literal, isQuoted: boolean): string {
  if (literal.type === "num") {
    return literal.value.toFixed(literal.precision);
  }
  return isQuoted ? `"${literal.value.replace(/[\\"]/g, (mark) => `\\${mark}`)}"` : literal.value;
}
