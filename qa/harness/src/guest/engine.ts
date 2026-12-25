/** Runs a shell command in the guest: SSH normally, the guest agent while the network link is down. */
export type CommandRunner = { exec(command: string): Promise<string> };

/** The engine is not answering (stopped, or restarting); a wait treats it as "not yet". */
export class EngineUnavailableError extends Error {}

export type JobView = {
  id: string;
  name: string;
  state: string;
  completedBytes: number;
  totalBytes?: number;
  directory: string;
  input: string;
  error?: { kind?: string; message?: string } | string;
  [key: string]: unknown;
};

export type QueueView = { id: string; name: string; isDefault: boolean; isPaused: boolean; maxActive: number; [key: string]: unknown };

/** Reads the engine's own view through the guest's read-only reader (`guest/rpc.py`); evidence only. */
export class EngineReader {
  private readonly guest: CommandRunner;
  private readonly script: string;

  constructor(guest: CommandRunner, appDir: string) {
    this.guest = guest;
    this.script = `${appDir}/rpc.py`;
  }

  async call<T>(method: string, params: object = {}): Promise<T> {
    const json = JSON.stringify(params).replaceAll("'", "'\\''");
    const output = await this.guest.exec(`python3 ${this.script} ${method} '${json}'`).catch((error: Error) => {
      throw error.message.includes("engine unreachable") ? new EngineUnavailableError(error.message) : error;
    });
    return JSON.parse(output) as T;
  }

  /** Every job, page by page (`job.list` serves at most 1,000 a page). */
  async jobs(): Promise<JobView[]> {
    const all: JobView[] = [];
    let cursor: string | undefined;
    do {
      const page = await this.call<{ jobs: JobView[]; nextCursor?: string }>("job.list", { limit: 1000, ...(cursor ? { cursor } : {}) });
      all.push(...page.jobs);
      cursor = page.nextCursor;
    } while (cursor);
    return all;
  }

  job(id: string, include: string[] = []): Promise<JobView> {
    return this.call<JobView>("job.get", { id, include });
  }

  /** Every queue, in the engine's order. */
  async queues(): Promise<QueueView[]> {
    return (await this.call<{ queues: QueueView[] }>("queue.list")).queues;
  }

  settings(): Promise<Record<string, unknown>> {
    return this.call("settings.get");
  }
}
