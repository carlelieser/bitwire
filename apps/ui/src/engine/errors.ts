// Failed engine calls as values (ARCHITECTURE §9.3, FEATURES §5 "Engine errors").

import { message, Sentence, type Words } from "../i18n";
import type { ErrorData, RpcError } from "./rpc.gen";

export type LinkFailure =
  | { kind: "notConnected" }
  /** `outcome` is "unknown" when the call may have been carried out before the connection went. */
  | { kind: "closed"; cause: string; outcome?: "unknown" }
  | { kind: "badReply"; cause: string }
  | { kind: "timeout"; cause: string }
  | { kind: "tooLarge"; bytes: number; limit: number };

const MEBIBYTE = 1024 * 1024;

function mebibytes(bytes: number): string {
  return `${(bytes / MEBIBYTE).toFixed(1)} MiB`;
}

/** What the shell's `engine_call` rejects with. */
export type CallFailure = { kind: "engine"; error: RpcError } | LinkFailure;

export class EngineError extends Error {
  readonly code: number;
  readonly data: ErrorData | undefined;

  constructor(error: RpcError) {
    super(error.message);
    this.name = "EngineError";
    this.code = error.code;
    this.data = error.data;
  }
}

function linkText(failure: LinkFailure): string {
  switch (failure.kind) {
    case "notConnected":
      return message("engine-link-not-connected");
    case "closed":
      return message("engine-link-closed", { cause: failure.cause });
    case "badReply":
      return message("engine-link-bad-reply", { cause: failure.cause });
    case "timeout":
      return message("engine-link-timeout", { cause: failure.cause });
    case "tooLarge":
      return message("engine-link-too-large", { bytes: mebibytes(failure.bytes), limit: mebibytes(failure.limit) });
  }
}

/** The connection a failed call was sent on, as the shell numbers them (ARCHITECTURE §10.1). */
export interface SentOn {
  generation: number;
  /** The window has heard of a newer connection: the call was lost with its own, and says nothing of the one the window has now. */
  isStale: boolean;
}

const UNNUMBERED: SentOn = { generation: 0, isStale: false };

export class LinkError extends Error {
  readonly failure: LinkFailure;
  readonly generation: number;
  readonly isStale: boolean;
  /** The engine may have done what the call asked, so never say it failed. */
  readonly isOutcomeUnknown: boolean;

  constructor(failure: LinkFailure, sentOn: SentOn = UNNUMBERED) {
    super(linkText(failure));
    this.name = "LinkError";
    this.failure = failure;
    this.generation = sentOn.generation;
    this.isStale = sentOn.isStale;
    this.isOutcomeUnknown = failure.kind === "closed" && failure.outcome === "unknown";
  }
}

export function unknownOutcome(): string {
  return message("engine-unknown-outcome");
}

export function isOutcomeUnknown(error: unknown): boolean {
  return error instanceof LinkError && error.isOutcomeUnknown;
}

/** Typed from the call's failure, never recognised by its text. */
export interface Refusal {
  text: Words;
  /** The engine may have made the change before the connection closed: a warning, not a failure. */
  isUnknown: boolean;
  /** The refusal was not of the value sent (engine away, store failure), so sending it again can work. */
  canRetry: boolean;
  /** A newer change of the same setting replaced this one; the field offers the typed value on Enter. */
  isSuperseded?: boolean;
}

export type Problem = Words | Refusal;

function isRefusal(problem: Problem): problem is Refusal {
  return typeof problem === "object" && !(problem instanceof Sentence);
}

export function problemText(problem: Problem): Words {
  return isRefusal(problem) ? problem.text : problem;
}

export function isUnknownProblem(problem: Problem): boolean {
  return isRefusal(problem) && problem.isUnknown;
}

/** Refusals that judge no value: the store failed or the engine was busy. */
const RETRY_KINDS: ReadonlySet<string> = new Set(["storage", "internal", "busy"]);

function isNotOfValue(error: unknown): boolean {
  if (error instanceof EngineError) {
    return error.data !== undefined && RETRY_KINDS.has(error.data.kind);
  }
  return error instanceof LinkError;
}

function isSuperseded(error: unknown): boolean {
  return error instanceof EngineError && error.data?.kind === "superseded";
}

export function refusalOf(error: unknown, text: Words): Refusal {
  const isUnknown = isOutcomeUnknown(error);
  const refusal: Refusal = { text: isUnknown ? unknownOutcome() : text, isUnknown, canRetry: isNotOfValue(error) };
  return isSuperseded(error) ? { ...refusal, isSuperseded: true } : refusal;
}

export function isSupersededProblem(problem: Problem): boolean {
  return isRefusal(problem) && problem.isSuperseded === true;
}

/** A call lost with an older connection says nothing of the current one (#373). */
export function isStale(error: unknown): boolean {
  return error instanceof LinkError && error.isStale;
}

function field(value: unknown, key: string): unknown {
  return typeof value === "object" && value !== null ? Reflect.get(value, key) : undefined;
}

function isRpcError(value: unknown): value is RpcError {
  return typeof field(value, "code") === "number" && typeof field(value, "message") === "string";
}

function isEngineFailure(value: unknown): value is { kind: "engine"; error: RpcError } {
  return field(value, "kind") === "engine" && isRpcError(field(value, "error"));
}

const WITH_CAUSE: ReadonlySet<unknown> = new Set(["closed", "badReply", "timeout"]);

function isTooLarge(value: unknown): boolean {
  const hasSizes = typeof field(value, "bytes") === "number" && typeof field(value, "limit") === "number";
  return field(value, "kind") === "tooLarge" && hasSizes;
}

function isLinkFailure(value: unknown): value is LinkFailure {
  const kind = field(value, "kind");
  const hasCause = WITH_CAUSE.has(kind) && typeof field(value, "cause") === "string";
  return kind === "notConnected" || hasCause || isTooLarge(value);
}

function sentOn(rejection: unknown, newest: number): SentOn {
  const told = field(rejection, "generation");
  const generation = typeof told === "number" ? told : newest;
  return { generation, isStale: generation < newest };
}

/** Text and errors from Tauri itself pass through; any other value is a reply that made no sense. */
export function callError(rejection: unknown, newest = 0): unknown {
  if (isEngineFailure(rejection)) {
    return new EngineError(rejection.error);
  }
  if (isLinkFailure(rejection)) {
    return new LinkError(rejection, sentOn(rejection, newest));
  }
  if (typeof rejection === "string" || rejection instanceof Error) {
    return rejection;
  }
  return new LinkError({ kind: "badReply", cause: String(JSON.stringify(rejection)) }, sentOn(rejection, newest));
}

export function engineData(error: unknown): ErrorData | undefined {
  return error instanceof EngineError ? error.data : undefined;
}

export function reasonOf(error: unknown): string {
  const text = typeof error === "string" ? error : error instanceof Error ? error.message : "";
  return text.length > 0 ? text : message("engine-no-reason");
}

/** For a message that ends in "{ $reason }." itself, so a translator can move the period. */
export function withoutStop(text: string): string {
  return text.endsWith(".") ? text.slice(0, -1) : text;
}

export function endSentence(text: string): string {
  return text.endsWith(".") ? text : `${text}.`;
}
