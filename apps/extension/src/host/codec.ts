import {
  MAX_FRAME_BYTES,
  type DecodeError,
  type EncodeError,
  type HelloInfo,
  type HostError,
  type Outcome,
  type Reply,
  type Request,
  type Result,
} from "./protocol.ts";

const ROUTE = /^(main|(job|add)\/[^/\s]+)$/;

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

function isId(value: unknown): value is number {
  return typeof value === "number" && Number.isSafeInteger(value) && value >= 0;
}

function malformed(reason: string): Result<never, DecodeError> {
  return { ok: false, error: { kind: "malformed", reason } };
}

function frameBytes(request: Request): Result<number, EncodeError> {
  try {
    return { ok: true, value: new TextEncoder().encode(JSON.stringify(request)).length };
  } catch (cause) {
    return { ok: false, error: { kind: "unserializable", reason: String(cause) } };
  }
}

/** Checks a request against the protocol's bounds before the port carries it. */
export function encodeRequest(request: Request): Result<Request, EncodeError> {
  if (!isId(request.id)) return { ok: false, error: { kind: "bad_id", id: request.id } };
  if (request.type === "open" && !ROUTE.test(request.route)) {
    return { ok: false, error: { kind: "bad_route", route: request.route } };
  }
  const size = frameBytes(request);
  if (!size.ok) return size;
  if (size.value > MAX_FRAME_BYTES) return { ok: false, error: { kind: "too_large", bytes: size.value } };
  return { ok: true, value: request };
}

function decodeError(value: unknown): Result<HostError, DecodeError> {
  if (!isRecord(value)) return malformed("error is not an object");
  const { kind, ...details } = value;
  if (typeof kind !== "string" || kind === "") return malformed("error has no kind");
  return { ok: true, value: { kind, details } };
}

function decodeOutcome(body: Record<string, unknown>): Result<Outcome, DecodeError> {
  const hasResult = "result" in body;
  const hasError = "error" in body;
  if (hasResult === hasError) return malformed("a reply holds exactly one of result and error");
  if (hasResult) return { ok: true, value: { type: "result", result: body.result } };
  const error = decodeError(body.error);
  return error.ok ? { ok: true, value: { type: "error", error: error.value } } : error;
}

/** Reads one message the host sent: `{ id, result }` or `{ id, error }`, nothing else. */
export function decodeReply(value: unknown): Result<Reply, DecodeError> {
  if (!isRecord(value)) return malformed("reply is not an object");
  const { id, ...body } = value;
  if (!isId(id)) return malformed("reply has no valid id");
  const unknown = Object.keys(body).filter((key) => key !== "result" && key !== "error");
  if (unknown.length > 0) return malformed(`reply has unknown field ${unknown[0]}`);
  const outcome = decodeOutcome(body);
  return outcome.ok ? { ok: true, value: { id, outcome: outcome.value } } : outcome;
}

export function decodeHello(result: unknown): Result<HelloInfo, DecodeError> {
  if (!isRecord(result)) return malformed("hello result is not an object");
  const { protocol, app, engine } = result;
  if (typeof protocol !== "number" || !Number.isSafeInteger(protocol)) return malformed("hello has no protocol");
  if (typeof app !== "string" || typeof engine !== "string") return malformed("hello has no app or engine");
  return { ok: true, value: { protocol, app, engine } };
}
