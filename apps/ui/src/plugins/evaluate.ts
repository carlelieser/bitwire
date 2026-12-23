// What a predicate says about one job, a selection, and a form's settings
// (PLUGINS §7.3). A field that is unknown, or a comparison of two kinds of
// value, is false.

import type { Operand, Predicate, PredicateNode } from "./predicate";

type Value = string | number | boolean | undefined;

/** A job as predicates see it: names as `job.<field>` reads them. */
export interface JobFacts {
  /** None for an add dialog's row, which is no job yet. */
  state?: string;
  pausedReason?: string;
  host?: string;
  scheme?: string;
  ext?: string;
  mime?: string;
  size?: number;
  queue: string;
  category?: string;
  adapter?: string;
  error?: string;
  resources?: number;
  tags: readonly string[];
  /** The plugin's own metadata only. */
  meta: Readonly<Record<string, string>>;
}

/** What `settings.<id>` reads: a secret reads as `''` when none is saved or typed, else `'saved'`. */
export type PredicateSettings = Readonly<Record<string, string | number | boolean>>;

export interface PredicateScope {
  job?: JobFacts;
  selectionCount?: number;
  settings?: PredicateSettings;
}

const JOB_FIELDS: Readonly<Record<string, (job: JobFacts) => Value>> = {
  state: (job) => job.state,
  paused_reason: (job) => job.pausedReason,
  host: (job) => job.host,
  scheme: (job) => job.scheme,
  ext: (job) => job.ext,
  mime: (job) => job.mime,
  size: (job) => job.size,
  queue: (job) => job.queue,
  category: (job) => job.category,
  adapter: (job) => job.adapter,
  error: (job) => job.error,
  resources: (job) => job.resources,
};

function jobField(job: JobFacts | undefined, rest: string): Value {
  if (job === undefined) {
    return undefined;
  }
  if (rest.startsWith("tag.")) {
    return job.tags.includes(rest.slice("tag.".length));
  }
  if (rest.startsWith("meta.")) {
    return Object.hasOwn(job.meta, rest.slice("meta.".length)) ? job.meta[rest.slice("meta.".length)] : undefined;
  }
  return Object.hasOwn(JOB_FIELDS, rest) ? JOB_FIELDS[rest]?.(job) : undefined;
}

function settingField(settings: PredicateSettings | undefined, id: string): Value {
  return settings !== undefined && Object.hasOwn(settings, id) ? settings[id] : undefined;
}

function valueOf(operand: Operand, scope: PredicateScope): Value {
  if (operand.kind === "literal") {
    return operand.value;
  }
  const [root = "", ...rest] = operand.path.split(".");
  const tail = rest.join(".");
  if (root === "job") {
    return jobField(scope.job, tail);
  }
  if (root === "settings") {
    return settingField(scope.settings, tail);
  }
  return operand.path === "selection.count" ? scope.selectionCount : undefined;
}

/** `*` any run of characters, `?` one; the whole text must match. */
export function globMatches(text: string, pattern: string): boolean {
  const chars = [...text];
  const marks = [...pattern];
  let at = 0;
  let mark = 0;
  let star = -1;
  let resume = 0;
  while (at < chars.length) {
    if (marks[mark] === "*") {
      star = mark;
      resume = at;
      mark += 1;
    } else if (mark < marks.length && (marks[mark] === "?" || marks[mark] === chars[at])) {
      at += 1;
      mark += 1;
    } else if (star >= 0) {
      mark = star + 1;
      resume += 1;
      at = resume;
    } else {
      return false;
    }
  }
  return marks.slice(mark).every((rest) => rest === "*");
}

function compare(left: Value, operator: string, right: Value): boolean {
  if (left === undefined || right === undefined || typeof left !== typeof right) {
    return false;
  }
  switch (operator) {
    case "==":
      return left === right;
    case "!=":
      return left !== right;
    case "=~":
      return typeof left === "string" && globMatches(left, right as string);
  }
  if (typeof left !== "number") {
    return false;
  }
  const difference = left - (right as number);
  return { "<": difference < 0, "<=": difference <= 0, ">": difference > 0, ">=": difference >= 0 }[operator] ?? false;
}

function holdsNode(node: PredicateNode, scope: PredicateScope): boolean {
  switch (node.kind) {
    case "or":
      return node.items.some((item) => holdsNode(item, scope));
    case "and":
      return node.items.every((item) => holdsNode(item, scope));
    case "not":
      return !holdsNode(node.item, scope);
    case "compare": {
      const left = valueOf(node.left, scope);
      return node.operator === undefined || node.right === undefined ? left === true : compare(left, node.operator, valueOf(node.right, scope));
    }
  }
}

/** Whether the predicate holds; one that did not parse never does. */
export function holds(predicate: Predicate, scope: PredicateScope): boolean {
  return predicate.node !== undefined && holdsNode(predicate.node, scope);
}

/** An element with no predicate is always shown; one with a predicate is shown when it holds for every selected job (PLUGINS §7.3). */
export function isShownFor(predicate: Predicate | undefined, jobs: readonly JobFacts[], settings?: PredicateSettings): boolean {
  if (predicate === undefined) {
    return true;
  }
  const selectionCount = jobs.length;
  return jobs.length > 0 && jobs.every((job) => holds(predicate, { job, selectionCount, ...(settings === undefined ? {} : { settings }) }));
}
