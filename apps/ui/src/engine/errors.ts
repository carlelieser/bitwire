// Failed engine calls as values (ARCHITECTURE §9.3). The engine's message is
// shown as it was sent; the UI words a case only from its code and data
// (FEATURES §5 "Engine errors").

import type { ErrorData, RpcError } from "./rpc.gen";

/** Why a call never got the engine's answer, as the shell says it. */
export type LinkFailure = { kind: "notConnected" } | { kind: "closed"; cause: string } | { kind: "badReply"; cause: string };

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
  }
}

/** The call never reached the engine, or its answer never came back. */
export class LinkError extends Error {
  readonly failure: LinkFailure;

  constructor(failure: LinkFailure) {
    super(linkText(failure));
    this.name = "LinkError";
    this.failure = failure;
  }
}

function isCallFailure(value: unknown): value is CallFailure {
  return typeof value === "object" && value !== null && typeof Reflect.get(value, "kind") === "string";
}

/** The error a rejected `engine_call` stands for; anything else is passed on as it is. */
export function callError(rejection: unknown): unknown {
  if (!isCallFailure(rejection)) {
    return rejection;
  }
  return rejection.kind === "engine" ? new EngineError(rejection.error) : new LinkError(rejection);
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

/** For a spec's "{reason}." that ends a sentence: a reason that already ends with a period gets no second one. */
export function endSentence(text: string): string {
  return text.endsWith(".") ? text : `${text}.`;
}
