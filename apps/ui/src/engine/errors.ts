// Failed engine calls as values (ARCHITECTURE §9.3). The engine's message is
// shown as it was sent; the UI words a case only from its code and data
// (FEATURES §5 "Engine errors").

import { message, Sentence, type Words } from "../i18n";
import type { ErrorData, RpcError } from "./rpc.gen";

/** Why a call never got the engine's answer, as the shell says it. */
export type LinkFailure =
  | { kind: "notConnected" }
  /** `outcome` is "unknown" when the call may have been carried out before the connection went (P-122). */
  | { kind: "closed"; cause: string; outcome?: "unknown" }
  | { kind: "badReply"; cause: string }
  /** The call is larger than one message holds; it was not sent, and the connection stays. */
  | { kind: "tooLarge"; bytes: number; limit: number };

const MEBIBYTE = 1024 * 1024;

/** `bytes` in MiB to one decimal, as the shell writes them. */
function mebibytes(bytes: number): string {
  return `${(bytes / MEBIBYTE).toFixed(1)} MiB`;
}

/** What the shell's `engine_call` rejects with. */
export type CallFailure = { kind: "engine"; error: RpcError } | LinkFailure;

/** The engine refused the call. */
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

/** The UI's words for a call that never got the engine's answer. */
function linkText(failure: LinkFailure): string {
  switch (failure.kind) {
    case "notConnected":
      return "Bitwire isn't connected to the engine.";
    case "closed":
      return `The engine connection closed: ${failure.cause}.`;
    case "badReply":
      return `The engine's reply made no sense: ${failure.cause}.`;
    case "tooLarge":
      return `This is too much to send to the engine at once: ${mebibytes(failure.bytes)}, more than the ${mebibytes(failure.limit)} it takes.`;
  }
}

/** The connection a failed call was sent on, as the shell numbers them (ARCHITECTURE §10.1). */
export interface SentOn {
  generation: number;
  /** The window has heard of a newer connection: the call was lost with its own, and says nothing of the one the window has now. */
  isStale: boolean;
}

const UNNUMBERED: SentOn = { generation: 0, isStale: false };

/** The call never reached the engine, or its answer never came back. */
export class LinkError extends Error {
  readonly failure: LinkFailure;
  readonly generation: number;
  readonly isStale: boolean;
  /** The engine may have done what the call asked before the connection closed (P-122): never say it failed. */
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

/** P-122's words for such a call where nothing more is said of it: it can't tell whether that worked. */
export function unknownOutcome(): string {
  return message("engine-unknown-outcome");
}

/** Whether `error` is a call the engine may have carried out before its connection closed (P-122). */
export function isOutcomeUnknown(error: unknown): boolean {
  return error instanceof LinkError && error.isOutcomeUnknown;
}

/** Why a change was not made, in words, as the call's failure typed: never recognised by its text. */
export interface Refusal {
  text: Words;
  /** The engine may have made the change before the connection closed (P-122): the text is P-122's, and it is a warning, not a failure. */
  isUnknown: boolean;
  /** The refusal was not of the value sent (the engine away, an unknown outcome, a store failure), so sending it again can work (P-157). */
  canRetry: boolean;
  /** A newer change of the same setting replaced this one (P-161): it is never sent again, and the field offers the typed value on Enter. */
  isSuperseded?: boolean;
}

/** What says why something was not done: a plain failure in words, or a typed refusal. */
export type Problem = Words | Refusal;

/** Whether a problem is a typed refusal, not words alone. */
function isRefusal(problem: Problem): problem is Refusal {
  return typeof problem === "object" && !(problem instanceof Sentence);
}

/** The words of a problem. */
export function problemText(problem: Problem): Words {
  return isRefusal(problem) ? problem.text : problem;
}

/** Whether a problem is a change the engine may have made before the connection closed. */
export function isUnknownProblem(problem: Problem): boolean {
  return isRefusal(problem) && problem.isUnknown;
}

/** The kinds of engine refusal that judge no value: the store failed or the engine was busy (P-161). */
const RETRY_KINDS: ReadonlySet<string> = new Set(["storage", "internal", "busy"]);

/** Whether sending the same value again can work: the engine was away, busy or its store failed, and no engine judged the value. */
function isNotOfValue(error: unknown): boolean {
  if (error instanceof EngineError) {
    return error.data !== undefined && RETRY_KINDS.has(error.data.kind);
  }
  return error instanceof LinkError;
}

function isSuperseded(error: unknown): boolean {
  return error instanceof EngineError && error.data?.kind === "superseded";
}

/** `error` as a refusal with `text`, which an unknown outcome replaces with P-122's words. */
export function refusalOf(error: unknown, text: Words): Refusal {
  const isUnknown = isOutcomeUnknown(error);
  const refusal: Refusal = { text: isUnknown ? unknownOutcome() : text, isUnknown, canRetry: isNotOfValue(error) };
  return isSuperseded(error) ? { ...refusal, isSuperseded: true } : refusal;
}

/** Whether a problem is a change a newer one replaced, which the field answers with an information message. */
export function isSupersededProblem(problem: Problem): boolean {
  return isRefusal(problem) && problem.isSuperseded === true;
}

/** Whether `error` is a call lost with an older connection than the newest the window has heard of: it says nothing of the one the window has now (#373). */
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

/** The kinds of link failure that carry a cause. */
const WITH_CAUSE: ReadonlySet<unknown> = new Set(["closed", "badReply"]);

function isTooLarge(value: unknown): boolean {
  const hasSizes = typeof field(value, "bytes") === "number" && typeof field(value, "limit") === "number";
  return field(value, "kind") === "tooLarge" && hasSizes;
}

function isLinkFailure(value: unknown): value is LinkFailure {
  const kind = field(value, "kind");
  const hasCause = WITH_CAUSE.has(kind) && typeof field(value, "cause") === "string";
  return kind === "notConnected" || hasCause || isTooLarge(value);
}

/** The generation the shell says the call was sent on, `newest` when it says none, and whether a newer one is known. */
function sentOn(rejection: unknown, newest: number): SentOn {
  const told = field(rejection, "generation");
  const generation = typeof told === "number" ? told : newest;
  return { generation, isStale: generation < newest };
}

/**
 * The error a rejected `engine_call` stands for, given the newest connection
 * the window has heard of. Text and errors from Tauri itself are passed on as
 * they are; any other value is a reply that made no sense.
 */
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

/** The engine's error data, when `error` is a refusal by the engine. */
export function engineData(error: unknown): ErrorData | undefined {
  return error instanceof EngineError ? error.data : undefined;
}

const NO_REASON = "The engine gave no reason.";

/**
 * The text for a `{reason}`: the engine's or the shell's message exactly as
 * written, or the UI's words for a lost connection.
 */
export function reasonOf(error: unknown): string {
  const text = typeof error === "string" ? error : error instanceof Error ? error.message : "";
  return text.length > 0 ? text : NO_REASON;
}

/** For a message that ends in "{ $reason }." itself, so a translator can move the period: the reason with one closing period taken off, so that the message's period is the only one. */
export function withoutStop(text: string): string {
  return text.endsWith(".") ? text.slice(0, -1) : text;
}

/** For a spec's "{reason}." that ends a sentence: a reason that already ends with a period gets no second one. */
export function endSentence(text: string): string {
  return text.endsWith(".") ? text : `${text}.`;
}
