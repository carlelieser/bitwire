import type { Socket } from "node:net";

/** Reads exact byte counts from a socket's stream, in order. */
export class ByteReader {
  private chunks: Buffer[] = [];
  private held = 0;
  private waiter: (() => void) | undefined;
  private failure: Error | undefined;

  constructor(socket: Socket) {
    socket.on("data", (data: Buffer) => this.accept(data));
    socket.on("error", (error) => this.fail(error));
    socket.on("close", () => this.fail(new Error("connection closed")));
  }

  /** Resolves with exactly `count` bytes; rejects once the connection has ended without them. */
  async read(count: number): Promise<Buffer> {
    while (this.held < count) {
      if (this.failure) throw this.failure;
      await new Promise<void>((resolve) => (this.waiter = resolve));
    }
    const all = Buffer.concat(this.chunks);
    this.chunks = [all.subarray(count)];
    this.held -= count;
    return all.subarray(0, count);
  }

  private accept(data: Buffer): void {
    this.chunks.push(data);
    this.held += data.length;
    this.wake();
  }

  private fail(error: Error): void {
    this.failure ??= error;
    this.wake();
  }

  private wake(): void {
    const waiter = this.waiter;
    this.waiter = undefined;
    waiter?.();
  }
}
