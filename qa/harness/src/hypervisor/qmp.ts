import { createConnection, type Socket } from "node:net";

type Pending = { resolve: (value: unknown) => void; reject: (error: Error) => void };

export class QmpError extends Error {}

/** A QEMU Machine Protocol client over a unix socket; one command at a time. */
export class QmpClient {
  private readonly socket: Socket;
  private buffer = "";
  private readonly queue: Pending[] = [];

  private constructor(socket: Socket) {
    this.socket = socket;
    socket.setEncoding("utf8");
    socket.on("data", (chunk: string) => this.receive(chunk));
  }

  static async connect(path: string): Promise<QmpClient> {
    const socket = createConnection(path);
    await new Promise<void>((resolve, reject) => {
      socket.once("connect", resolve);
      socket.once("error", (error) => reject(new QmpError(`connect to QMP ${path}: ${error.message}`)));
    });
    const client = new QmpClient(socket);
    await client.greeting();
    await client.execute("qmp_capabilities");
    return client;
  }

  execute(command: string, args?: Record<string, unknown>): Promise<unknown> {
    const reply = new Promise<unknown>((resolve, reject) => this.queue.push({ resolve, reject }));
    this.socket.write(`${JSON.stringify({ execute: command, arguments: args })}\n`);
    return reply;
  }

  close(): void {
    this.socket.end();
  }

  private greeting(): Promise<unknown> {
    return new Promise<unknown>((resolve, reject) => this.queue.push({ resolve, reject }));
  }

  private receive(chunk: string): void {
    this.buffer += chunk;
    let newline = this.buffer.indexOf("\n");
    while (newline >= 0) {
      const line = this.buffer.slice(0, newline).trim();
      this.buffer = this.buffer.slice(newline + 1);
      if (line) this.dispatch(JSON.parse(line) as Record<string, unknown>);
      newline = this.buffer.indexOf("\n");
    }
  }

  private dispatch(message: Record<string, unknown>): void {
    if ("event" in message) return;
    const pending = this.queue.shift();
    if (!pending) return;
    if ("error" in message) {
      const error = message.error as { desc?: string };
      pending.reject(new QmpError(`QMP command failed: ${error.desc ?? "unknown"}`));
      return;
    }
    pending.resolve(message.return ?? message.QMP);
  }
}
