// `when` and `visibleWhen` predicates (PLUGINS §7.3), parsed once when a
// document is checked. A predicate that does not parse holds for nothing.

export const MAX_PREDICATE_CHARS = 256;

export type Operator = "==" | "!=" | "<" | "<=" | ">" | ">=" | "=~";

export type Operand = { kind: "field"; path: string } | { kind: "literal"; value: string | number | boolean };

export type PredicateNode =
  | { kind: "or"; items: PredicateNode[] }
  | { kind: "and"; items: PredicateNode[] }
  | { kind: "not"; item: PredicateNode }
  | { kind: "compare"; left: Operand; operator?: Operator; right?: Operand };

/** `node` is absent when the text did not parse: such a predicate never holds. */
export interface Predicate {
  source: string;
  node?: PredicateNode;
}

type Token = { kind: "op"; text: string } | { kind: "operand"; operand: Operand };

const OPERATORS = ["||", "&&", "==", "!=", "<=", ">=", "=~", "<", ">", "!", "(", ")"];
const FIELD = /^[a-z][A-Za-z0-9_.-]*/;
const NUMBER = /^-?\d+(\.\d+)?/;
const SPACE = /^\s+/;

/** The quoted string at the start of `text` and how many characters it took, or `undefined` when it is not closed. */
function quoted(text: string): { value: string; length: number } | undefined {
  let value = "";
  for (let index = 1; index < text.length; index++) {
    const char = text[index];
    if (char === "'") {
      return { value, length: index + 1 };
    }
    if (char === "\\") {
      index += 1;
    }
    value += text[index] ?? "";
  }
  return undefined;
}

function operandToken(text: string): { token: Token; length: number } | undefined {
  if (text.startsWith("'")) {
    const found = quoted(text);
    return found && { token: { kind: "operand", operand: { kind: "literal", value: found.value } }, length: found.length };
  }
  const number = NUMBER.exec(text)?.[0];
  if (number !== undefined) {
    return { token: { kind: "operand", operand: { kind: "literal", value: Number(number) } }, length: number.length };
  }
  const word = FIELD.exec(text)?.[0];
  if (word === undefined) {
    return undefined;
  }
  const operand: Operand = word === "true" || word === "false" ? { kind: "literal", value: word === "true" } : { kind: "field", path: word };
  return { token: { kind: "operand", operand }, length: word.length };
}

function tokenize(source: string): Token[] | undefined {
  const tokens: Token[] = [];
  let rest = source;
  while (rest.length > 0) {
    const space = SPACE.exec(rest)?.[0];
    const operator = space === undefined ? OPERATORS.find((candidate) => rest.startsWith(candidate)) : undefined;
    const found = space !== undefined || operator !== undefined ? undefined : operandToken(rest);
    if (space === undefined && operator === undefined && found === undefined) {
      return undefined;
    }
    if (operator !== undefined) {
      tokens.push({ kind: "op", text: operator });
    } else if (found !== undefined) {
      tokens.push(found.token);
    }
    rest = rest.slice(space?.length ?? operator?.length ?? found?.length ?? rest.length);
  }
  return tokens;
}

const COMPARISONS: ReadonlySet<string> = new Set(["==", "!=", "<", "<=", ">", ">=", "=~"]);

/** A recursive-descent reader over the tokens; each method reads one rule of the grammar. */
class Reader {
  private position = 0;
  constructor(private readonly tokens: Token[]) {}

  get isDone(): boolean {
    return this.position === this.tokens.length;
  }

  private takeOp(text: string): boolean {
    const token = this.tokens[this.position];
    const isMatch = token?.kind === "op" && token.text === text;
    this.position += isMatch ? 1 : 0;
    return isMatch;
  }

  expr(): PredicateNode | undefined {
    return this.chain("||", "or", () => this.and());
  }

  private and(): PredicateNode | undefined {
    return this.chain("&&", "and", () => this.unary());
  }

  private chain(op: string, kind: "or" | "and", next: () => PredicateNode | undefined): PredicateNode | undefined {
    const items = [next()];
    while (this.takeOp(op)) {
      items.push(next());
    }
    if (items.some((item) => item === undefined)) {
      return undefined;
    }
    return items.length === 1 ? items[0] : { kind, items: items as PredicateNode[] };
  }

  private unary(): PredicateNode | undefined {
    if (this.takeOp("!")) {
      const item = this.unary();
      return item && { kind: "not", item };
    }
    if (this.takeOp("(")) {
      const inner = this.expr();
      return inner !== undefined && this.takeOp(")") ? inner : undefined;
    }
    return this.compare();
  }

  private operand(): Operand | undefined {
    const token = this.tokens[this.position];
    if (token?.kind !== "operand") {
      return undefined;
    }
    this.position += 1;
    return token.operand;
  }

  private compare(): PredicateNode | undefined {
    const left = this.operand();
    const token = this.tokens[this.position];
    if (left === undefined || token?.kind !== "op" || !COMPARISONS.has(token.text)) {
      return left && { kind: "compare", left };
    }
    this.position += 1;
    const right = this.operand();
    return right && { kind: "compare", left, operator: token.text as Operator, right };
  }
}

/** The predicate the text stands for; one too long or that breaks the grammar never holds. */
export function parsePredicate(source: string): Predicate {
  const tokens = source.length > MAX_PREDICATE_CHARS ? undefined : tokenize(source);
  if (tokens === undefined || tokens.length === 0) {
    return { source };
  }
  const reader = new Reader(tokens);
  const node = reader.expr();
  return node !== undefined && reader.isDone ? { source, node } : { source };
}
