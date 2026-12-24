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

  async jobs(): Promise<JobView[]> {
    return (await this.call<{ jobs: JobView[] }>("job.list", { limit: 1000 })).jobs;
  }

  job(id: string, include: string[] = []): Promise<JobView> {
    return this.call<JobView>("job.get", { id, include });
  }

  settings(): Promise<Record<string, unknown>> {
    return this.call("settings.get");
  }
}
