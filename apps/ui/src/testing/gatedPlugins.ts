// A plugin gateway whose every call waits until the test answers it, so a
// test decides the order answers arrive in.

import type { JobView, ProbeResult } from "../engine/rpc.gen";
import type { PluginGateway } from "../plugins/gateway";
import type { PluginPart } from "../plugins/parts";
import type { JobPluginFields, PluginChangedEvent, ProbePluginFields } from "../plugins/wire";

export interface GatedCall {
  method: string;
  params: unknown[];
  answer: (value?: unknown) => void;
  refuse: (error: unknown) => void;
}

type Method = Exclude<keyof PluginGateway, "isAvailable" | "has" | "jobFields" | "probeFields" | "listen">;

const METHODS: readonly Method[] = ["list", "ui", "options", "invoke", "getSettings", "setSettings", "enable", "disable", "uninstall", "grant", "revoke", "update", "inspect", "install", "logs", "run", "answer", "planSteps"];

export class GatedPlugins {
  readonly calls: GatedCall[] = [];
  /** Parts the engine does not serve. */
  readonly absent = new Set<PluginPart>();
  private readonly listeners = new Set<(event: PluginChangedEvent) => void>();
  fields: (job: JobView) => JobPluginFields = () => ({});
  probed: (probe: ProbeResult) => ProbePluginFields = () => ({});

  /** The gateway the code under test is given. */
  readonly gateway: PluginGateway;

  constructor() {
    const gated = Object.fromEntries(METHODS.map((method) => [method, (...params: unknown[]) => this.gate(method, params)]));
    this.gateway = {
      ...(gated as Pick<PluginGateway, Method>),
      isAvailable: true,
      has: (part) => !this.absent.has(part),
      jobFields: (job) => this.fields(job),
      probeFields: (probe) => this.probed(probe),
      listen: (listener) => {
        this.listeners.add(listener);
        return () => this.listeners.delete(listener);
      },
    };
  }

  private gate(method: string, params: unknown[]): Promise<unknown> {
    return new Promise((resolve, reject) => this.calls.push({ method, params, answer: resolve, refuse: reject }));
  }

  /** The calls of `method` not yet answered or refused, oldest first. */
  waiting(method: string): GatedCall[] {
    return this.calls.filter((call) => call.method === method);
  }

  /** Takes the oldest call of `method`; fails the test when there is none. */
  take(method: string): GatedCall {
    const index = this.calls.findIndex((call) => call.method === method);
    if (index < 0) {
      throw new Error(`no ${method} call is waiting; calls: ${this.calls.map((call) => call.method).join(", ") || "none"}`);
    }
    return this.calls.splice(index, 1)[0] as GatedCall;
  }

  /** Delivers a `plugin.changed`. */
  emit(event: PluginChangedEvent): void {
    this.listeners.forEach((listener) => listener(event));
  }

  get listening(): number {
    return this.listeners.size;
  }
}

/** Lets promise callbacks that are ready run. */
export async function flush(): Promise<void> {
  for (let turn = 0; turn < 10; turn++) {
    await Promise.resolve();
  }
}
