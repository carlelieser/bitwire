import { createServer, type IncomingMessage, type Server, type ServerResponse } from "node:http";
import { appendFileSync } from "node:fs";
import type { Socket } from "node:net";
import { setTimeout as delay } from "node:timers/promises";
import { FIXTURES, type Fixture } from "./catalog.ts";
import { fixtureBytes, fixtureDigest } from "./content.ts";

export type RequestRecord = {
  at: number;
  connection: number;
  method: string;
  path: string;
  range: string | null;
  status: number;
  bytesSent: number;
};

type Range = { start: number; end: number };

const PIECE = 64 * 1024;
const FAIL_FRACTION = 0.3;

/** The QA fixture server: deterministic files, ranges, and the faults the scenarios need; logs every request. */
export class FixtureServer {
  readonly records: RequestRecord[] = [];
  private readonly logPath: string;
  private readonly server: Server;
  private readonly connections = new WeakMap<Socket, number>();
  private nextConnection = 1;
  private sentByPath = new Map<string, number>();
  private isFailing = false;
  private isFailArmed = true;
  private busyAnswered = new Set<string>();

  constructor(logPath: string) {
    this.logPath = logPath;
    this.server = createServer((request, response) => void this.handle(request, response));
    this.server.on("connection", (socket) => this.connections.set(socket, this.nextConnection++));
  }

  /** Listens on the host's loopback (reached by the guest only through its guestfwd); returns the port. */
  listen(port: number): Promise<number> {
    return new Promise((resolve) =>
      this.server.listen(port, "127.0.0.1", () => resolve((this.server.address() as { port: number }).port)),
    );
  }

  close(): Promise<void> {
    this.server.closeAllConnections();
    return new Promise((resolve) => this.server.close(() => resolve()));
  }

  /** Ends the FX-500 failure period; the file is then served normally. */
  stopFailing(): void {
    this.isFailing = false;
    this.isFailArmed = false;
  }

  private async handle(request: IncomingMessage, response: ServerResponse): Promise<void> {
    const path = new URL(request.url ?? "/", "http://fixture").pathname;
    const sidecar = FIXTURES.find((fixture) => `${fixture.path}.sha256` === path && fixture.id === "FX-SIDECAR");
    const fixture = FIXTURES.find((candidate) => candidate.path === path);
    let sent = 0;
    if (sidecar) sent = this.sendText(response, `${fixtureDigest(sidecar.seed, sidecar.size)}  file.iso\n`);
    else if (!fixture || fixture.behaviour.kind === "notFound") this.sendStatus(response, 404);
    else sent = await this.sendFixture(fixture, request, response);
    this.record(request, response.statusCode, sent, path);
  }

  private async sendFixture(fixture: Fixture, request: IncomingMessage, response: ServerResponse): Promise<number> {
    const refusal = this.refusal(fixture);
    if (refusal) {
      response.writeHead(refusal.status, refusal.headers);
      response.end();
      return 0;
    }
    const range = parseRange(request.headers.range, fixture.size);
    response.writeHead(range.partial ? 206 : 200, this.headers(fixture, range));
    if (request.method === "HEAD") {
      response.end();
      return 0;
    }
    return this.stream(fixture, range, response);
  }

  private refusal(fixture: Fixture): { status: number; headers: Record<string, string> } | undefined {
    const behaviour = fixture.behaviour;
    if (behaviour.kind === "busyOnce" && !this.busyAnswered.has(fixture.path)) {
      this.busyAnswered.add(fixture.path);
      return { status: 503, headers: { "Retry-After": String(behaviour.retryAfterSeconds) } };
    }
    if (behaviour.kind === "failWhenSwitched" && this.isFailing) return { status: 500, headers: {} };
    return undefined;
  }

  private headers(fixture: Fixture, range: Range & { partial: boolean }): Record<string, string> {
    const headers: Record<string, string> = {
      "Accept-Ranges": "bytes",
      "Content-Length": String(range.end - range.start),
      "Content-Type": "application/octet-stream",
      ETag: `"qa-${fixture.seed}-${fixture.size}"`,
      "Last-Modified": "Tue, 01 Dec 2026 00:00:00 GMT",
    };
    if (range.partial) headers["Content-Range"] = `bytes ${range.start}-${range.end - 1}/${fixture.size}`;
    const behaviour = fixture.behaviour;
    if (behaviour.kind === "disposition") {
      headers["Content-Disposition"] = `attachment; filename*=UTF-8''${encodeURIComponent(behaviour.filename)}`;
    }
    if (behaviour.kind === "wrongDigest") {
      const wrong = Buffer.from(fixtureDigest(behaviour.wrongSeed, fixture.size), "hex").toString("base64");
      headers["Repr-Digest"] = `sha-256=:${wrong}:`;
    }
    return headers;
  }

  private async stream(fixture: Fixture, range: Range, response: ServerResponse): Promise<number> {
    let sent = 0;
    for (let at = range.start; at < range.end; at += PIECE) {
      if (response.destroyed) break;
      const piece = fixtureBytes(fixture.seed, at, Math.min(range.end, at + PIECE));
      response.write(piece);
      sent += piece.length;
      this.countSent(fixture, piece.length);
      if (fixture.behaviour.kind === "paced") await delay((piece.length / fixture.behaviour.bytesPerSecond) * 1000);
    }
    response.end();
    return sent;
  }

  private countSent(fixture: Fixture, bytes: number): void {
    const total = (this.sentByPath.get(fixture.path) ?? 0) + bytes;
    this.sentByPath.set(fixture.path, total);
    const isPastFailPoint = total >= fixture.size * FAIL_FRACTION;
    if (fixture.behaviour.kind === "failWhenSwitched" && this.isFailArmed && isPastFailPoint) this.isFailing = true;
  }

  private sendText(response: ServerResponse, text: string): number {
    response.writeHead(200, { "Content-Type": "text/plain", "Content-Length": String(Buffer.byteLength(text)) });
    response.end(text);
    return Buffer.byteLength(text);
  }

  private sendStatus(response: ServerResponse, status: number): void {
    response.writeHead(status, { "Content-Length": "0" });
    response.end();
  }

  private record(request: IncomingMessage, status: number, bytesSent: number, path: string): void {
    const entry: RequestRecord = {
      at: Date.now(),
      connection: this.connections.get(request.socket) ?? 0,
      method: request.method ?? "",
      path,
      range: request.headers.range ?? null,
      status,
      bytesSent,
    };
    this.records.push(entry);
    appendFileSync(this.logPath, `${JSON.stringify(entry)}\n`);
  }
}

export function parseRange(header: string | undefined, size: number): Range & { partial: boolean } {
  const match = header ? /^bytes=(\d+)-(\d*)$/.exec(header) : null;
  if (!match) return { start: 0, end: size, partial: false };
  const start = Number(match[1]);
  const end = match[2] ? Math.min(size, Number(match[2]) + 1) : size;
  return { start, end, partial: true };
}
