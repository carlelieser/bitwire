import type { BrowserApi, NativePort } from "../browser/api.ts";
import { decodeHello, decodeReply, encodeRequest } from "./codec.ts";
import {
  HOST_NAME,
  MAX_IN_FLIGHT,
  PROTOCOL_VERSION,
  type EncodeError,
  type HelloInfo,
  type HostError,
  type Outcome,
  type RequestBody,
  type Result,
} from "./protocol.ts";
import { checkProtocol } from "./version.ts";

export type HostFailure =
  | { kind: "host_missing"; reason: string | undefined }
  | { kind: "engine_unreachable" }
  | { kind: "disconnected"; reason: string | undefined }
  | { kind: "incompatible"; fix: "update_bitwire" | "update_extension"; hostProtocol: number }
  | { kind: "host_error"; error: HostError }
  | { kind: "too_many_in_flight" }
  | { kind: "invalid_request"; error: EncodeError }
  | { kind: "protocol_error"; reason: string };

export type Settled = Result<unknown, HostFailure>;

export interface HostSession {
  send(body: RequestBody): Promise<Settled>;
  hello(): Promise<Result<HelloInfo, HostFailure>>;
  close(): void;
}

function fail(error: HostFailure): Result<never, HostFailure> {
  return { ok: false, error };
}

/** The host answers `unreachable` when it found no engine: the download stays in the browser. */
function settle(outcome: Outcome): Settled {
  if (outcome.type === "result") return { ok: true, value: outcome.result };
  if (outcome.error.kind === "unreachable") return fail({ kind: "engine_unreachable" });
  return fail({ kind: "host_error", error: outcome.error });
}

class NativeHostSession implements HostSession {
  private readonly waiting = new Map<number, (settled: Settled) => void>();
  private nextId = 1;
  private hasReplied = false;
  private closedWith: HostFailure | undefined;

  constructor(private readonly port: NativePort) {
    port.onMessage((message) => this.handleMessage(message));
    port.onDisconnect((reason) => this.handleDisconnect(reason));
  }

  send(body: RequestBody): Promise<Settled> {
    if (this.closedWith !== undefined) return Promise.resolve(fail(this.closedWith));
    if (this.waiting.size >= MAX_IN_FLIGHT) return Promise.resolve(fail({ kind: "too_many_in_flight" }));
    const encoded = encodeRequest({ ...body, id: this.nextId });
    if (!encoded.ok) return Promise.resolve(fail({ kind: "invalid_request", error: encoded.error }));
    this.nextId += 1;
    return new Promise((resolve) => {
      this.waiting.set(encoded.value.id, resolve);
      this.port.postMessage(encoded.value);
    });
  }

  async hello(): Promise<Result<HelloInfo, HostFailure>> {
    const settled = await this.send({ type: "hello", protocol: PROTOCOL_VERSION });
    if (!settled.ok) return settled;
    const info = decodeHello(settled.value);
    if (!info.ok) return this.dropPort(info.error.reason);
    const fix = checkProtocol(info.value.protocol);
    if (fix === "match") return info;
    return fail({ kind: "incompatible", fix, hostProtocol: info.value.protocol });
  }

  close(): void {
    this.closeWith({ kind: "disconnected", reason: undefined });
    this.port.disconnect();
  }

  private handleMessage(message: unknown): void {
    const reply = decodeReply(message);
    if (!reply.ok) {
      this.dropPort(reply.error.reason);
      return;
    }
    const resolve = this.waiting.get(reply.value.id);
    if (resolve === undefined) {
      this.dropPort(`reply to unknown request ${reply.value.id}`);
      return;
    }
    this.hasReplied = true;
    this.waiting.delete(reply.value.id);
    resolve(settle(reply.value.outcome));
  }

  /**
   * A port that closes before any reply never reached a host: the browser found none (A-102 A6).
   * Marked for the protocol PR: a host that starts and exits looks the same here; A-127 splits
   * missing from failed by the host's first `hello` and the browser's own error text.
   */
  private handleDisconnect(reason: string | undefined): void {
    this.closeWith(this.hasReplied ? { kind: "disconnected", reason } : { kind: "host_missing", reason });
  }

  private dropPort(reason: string): Result<never, HostFailure> {
    const failure: HostFailure = { kind: "protocol_error", reason };
    this.closeWith(failure);
    this.port.disconnect();
    return fail(failure);
  }

  private closeWith(failure: HostFailure): void {
    this.closedWith ??= failure;
    for (const resolve of this.waiting.values()) resolve(fail(failure));
    this.waiting.clear();
  }
}

/** One port to the native host; the host exits when the port closes (A-102 A6). */
export function openHostSession(api: BrowserApi): HostSession {
  return new NativeHostSession(api.connectNative(HOST_NAME));
}
