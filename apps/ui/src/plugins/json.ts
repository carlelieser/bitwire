// Reading a plugin's JSON, which the client trusts no more than the engine
// did: each reader checks one value's shape and bound, and a value that is
// wrong throws `Malformed` naming where it is.

import { parsePredicate, type Predicate } from "./predicate";
import { shownText, type TextKind } from "./text";

export type JsonObject = Readonly<Record<string, unknown>>;

/** Ids of fields, groups, actions, and metadata keys. */
const ID = /^[A-Za-z0-9][A-Za-z0-9._-]{0,63}$/;

/** An id as documents write them (PLUGINS §7.5): no quote, bracket, or space can be in one. */
export const isId = (value: unknown): value is string => typeof value === "string" && ID.test(value);

/** A choice this client does not know, as `JsonReader.choice` reads it. */
export const UNKNOWN_CHOICE = Symbol("unknown choice");

/** A value that is not what the ui-schema allows; `path` says where it is. */
export class Malformed extends Error {
  constructor(readonly path: string) {
    super(`\`${path}\` is not valid`);
    this.name = "Malformed";
  }
}

export function isObject(value: unknown): value is JsonObject {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

export const isString = (value: unknown): value is string => typeof value === "string";
export const isNumber = (value: unknown): value is number => typeof value === "number" && Number.isFinite(value);
export const isBoolean = (value: unknown): value is boolean => typeof value === "boolean";

/** Entries of a list: at most `max`, each read by `read`, which leaves out one it returns `undefined` for. */
export interface ListBound<T> {
  max: number;
  read: (entry: unknown, path: string) => T | undefined;
}

/** The keys of one JSON object at `path`. */
export class JsonReader {
  readonly object: JsonObject;

  constructor(
    value: unknown,
    readonly path: string,
  ) {
    if (!isObject(value)) {
      throw new Malformed(path);
    }
    this.object = value;
  }

  private at(key: string): unknown {
    return Object.hasOwn(this.object, key) ? this.object[key] : undefined;
  }

  private refuse(key: string): never {
    throw new Malformed(`${this.path}.${key}`);
  }

  has(key: string): boolean {
    return this.at(key) !== undefined;
  }

  /** An optional value of the type `check` accepts. */
  optional<T>(key: string, check: (value: unknown) => value is T): T | undefined {
    const value = this.at(key);
    if (value !== undefined && !check(value)) {
      this.refuse(key);
    }
    return value as T | undefined;
  }

  /** A whole number from 0 to `max`; one past `max` is refused, not held to it (PLUGINS §7.5). */
  count(key: string, max: number): number | undefined {
    const value = this.optional(key, isNumber);
    const isCount = value === undefined || (Number.isInteger(value) && value >= 0 && value <= max);
    return isCount ? value : this.refuse(key);
  }

  id(key: string): string {
    const value = this.at(key);
    return typeof value === "string" && ID.test(value) ? value : this.refuse(key);
  }

  optionalId(key: string): string | undefined {
    return this.has(key) ? this.id(key) : undefined;
  }

  /** A text the client shows, cleaned and cut for its kind. */
  text(key: string, kind: TextKind): string {
    const value = this.at(key);
    return typeof value === "string" ? shownText(value, kind) : this.refuse(key);
  }

  optionalText(key: string, kind: TextKind): string | undefined {
    return this.has(key) ? this.text(key, kind) : undefined;
  }

  predicate(key: string): Predicate | undefined {
    const value = this.optional(key, isString);
    return value === undefined ? undefined : parsePredicate(value);
  }

  /** A value from `allowed`; another string, which a later minor version may define (PLUGINS §10), is `UNKNOWN_CHOICE`. */
  choice<T extends string>(key: string, allowed: readonly T[]): T | typeof UNKNOWN_CHOICE | undefined {
    const value = this.optional(key, isString);
    if (value === undefined) {
      return undefined;
    }
    return allowed.includes(value as T) ? (value as T) : UNKNOWN_CHOICE;
  }

  /** A value from `allowed`, or `fallback` when there is none or it is one this client does not know. */
  choiceOr<T extends string>(key: string, allowed: readonly T[], fallback: T): T {
    const value = this.choice(key, allowed);
    return value === undefined || value === UNKNOWN_CHOICE ? fallback : value;
  }

  /** A missing list is empty; one longer than its bound is refused. */
  list<T>(key: string, bound: ListBound<T>): T[] {
    const value = this.at(key) ?? [];
    if (!Array.isArray(value) || value.length > bound.max) {
      this.refuse(key);
    }
    return value.flatMap((entry, index) => bound.read(entry, `${this.path}.${key}[${index}]`) ?? []);
  }
}

/** How deep the value nests, read without recursion; stops counting past `limit`. */
export function depthOf(value: unknown, limit: number): number {
  let deepest = 0;
  const pending: [unknown, number][] = [[value, 1]];
  for (let next = pending.pop(); next !== undefined; next = pending.pop()) {
    const [item, depth] = next;
    if (typeof item !== "object" || item === null) {
      continue;
    }
    deepest = Math.max(deepest, depth);
    if (deepest > limit) {
      return deepest;
    }
    Object.values(item).forEach((child) => pending.push([child, depth + 1]));
  }
  return deepest;
}
