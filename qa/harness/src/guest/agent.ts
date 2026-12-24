import { connect, type Socket } from "node:net";
import { setTimeout as delay } from "node:timers/promises";
import { GuestCommandError } from "./ssh.ts";

type Reply = { return?: unknown; error?: { desc: string } };
type ExecStatus = { exited: boolean; exitcode?: number; "out-data"?: string; "err-data"?: string };

/**
 * Commands in the guest through the QEMU guest agent on a virtio-serial port: the one channel that works while
 * the guest's network link is down (QA-NET-01). Runs each command as the desktop user.
 */
export class GuestAgent {
  private readonly socketPath: string;
  private readonly user: string;

  constructor(socketPath: string, user: string) {
    this.socketPath = socketPath;
    this.user = user;
  }

  async exec(command: string, boundMs = 30_000): Promise<string> {
    const wrapped = `cd /home/${this.user} && runuser -u ${this.user} -- env HOME=/home/${this.user} sh -c '${command.replaceAll("'", "'\\''")}'`;
    const started = (await this.call("guest-exec", { path: "/bin/sh", arg: ["-c", wrapped], "capture-output": true })) as { pid: number };
    const deadline = Date.now() + boundMs;
    for (;;) {
      const status = (await this.call("guest-exec-status", { pid: started.pid })) as ExecStatus;
      if (status.exited) return this.result(command, status);
      if (Date.now() >= deadline) throw new GuestCommandError(`guest agent: ${command} still running after ${boundMs} ms`);
      await delay(100);
    }
  }

  private result(command: string, status: ExecStatus): string {
    const decode = (data?: string) => Buffer.from(data ?? "", "base64").toString("utf8");
    if (status.exitcode !== 0) throw new GuestCommandError(`guest agent: ${command}: exit ${status.exitcode}: ${decode(status["err-data"])}`);
    return decode(status["out-data"]);
  }

  /** One request on a fresh connection, after `guest-sync` so a reply left over from an earlier client is skipped. */
  private async call(command: string, args: object): Promise<unknown> {
    const socket = await new Promise<Socket>((resolve, reject) => {
      const opened = connect(this.socketPath, () => resolve(opened));
      opened.once("error", reject);
    });
    try {
      const token = Math.floor(Math.random() * 1e9);
      const lines = readLines(socket);
      socket.write(`${JSON.stringify({ execute: "guest-sync", arguments: { id: token } })}\n`);
      while ((await lines.next()).value?.return !== token);
      socket.write(`${JSON.stringify({ execute: command, arguments: args })}\n`);
      const reply = (await lines.next()).value;
      if (!reply || reply.error) throw new GuestCommandError(`guest agent: ${command}: ${reply?.error?.desc ?? "no reply"}`);
      return reply.return;
    } finally {
      socket.destroy();
    }
  }
}

async function* readLines(socket: Socket): AsyncGenerator<Reply> {
  let buffer = "";
  for await (const chunk of socket) {
    buffer += String(chunk);
    let newline = buffer.indexOf("\n");
    while (newline >= 0) {
      const line = buffer.slice(0, newline).trim();
      buffer = buffer.slice(newline + 1);
      if (line) yield JSON.parse(line) as Reply;
      newline = buffer.indexOf("\n");
    }
  }
}
