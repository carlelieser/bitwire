// The desktop app's plugin gateway: the engine's `plugin.*` calls, for the
// methods `api.hello` listed (A-103). A part whose methods are not all
// listed is not shown; a call that still meets `method_not_found` hides its
// parts and says so once on the console.

import { createSignal } from "solid-js";

import { EngineError } from "../engine/errors";
import { EngineApi } from "../engine/rpc.gen";
import type { EngineTransport } from "../engine/transport";
import type { PluginGateway } from "./gateway";
import { isServed, type PluginPart, partsUsing } from "./parts";
import type { PluginChangedEvent, PluginInvokeParams, PluginInvokeResult, PluginOptionsParams, PluginOptionsResult, PluginSettingsResult, PluginUiResult } from "./wire";

const METHOD_NOT_FOUND = -32601;

function absent(method: string): () => Promise<never> {
  return () => Promise.reject(new Error(`${method} is not served by this engine, so no plugin call can be made`));
}

/** What the gateway needs of the transport: the calls and the notifications. */
type Link = Pick<EngineTransport, "call" | "listen">;

/** The parts the engine did not serve after all; reading it in a view follows changes. */
function createHidden() {
  const [hidden, setHidden] = createSignal<ReadonlySet<PluginPart>>(new Set());
  const warned = new Set<string>();
  return {
    isHidden: (part: PluginPart) => hidden().has(part),
    /** Hides the parts that call `method`; the first time for a method it says so on the console. */
    hide: (method: string) => {
      setHidden((parts) => new Set([...parts, ...partsUsing(method)]));
      if (!warned.has(method)) {
        warned.add(method);
        console.warn(`The engine does not serve ${method}; the plugin parts that need it are hidden.`);
      }
    },
  };
}

/** The plugin calls the engine has; `methods` is what `api.hello` listed. */
export function engineGateway(link: Link, methods: readonly string[]): PluginGateway {
  const api = new EngineApi({ call: (method, params) => link.call(method, params) });
  const served = new Set(methods);
  const hidden = createHidden();
  const has = (part: PluginPart) => isServed(served, part) && !hidden.isHidden(part);
  /** A call the engine no longer answers hides its parts and never settles: nothing is shown for it. Every caller sits inside a `has(part)` guard, so the busy state it leaves is never drawn. */
  const guarded = <Value,>(method: string, call: () => Promise<Value>): Promise<Value> =>
    call().catch((error: unknown) => {
      if (error instanceof EngineError && error.code === METHOD_NOT_FOUND) {
        hidden.hide(method);
        return new Promise<Value>(() => undefined);
      }
      throw error;
    });
  const send = <Value,>(method: string, params: object) => link.call(method, params) as Promise<Value>;
  const guard = <Args extends unknown[], Value>(method: string, call: (...args: Args) => Promise<Value>) => (...args: Args) => guarded(method, () => call(...args));
  return {
    get isAvailable() {
      return has("list");
    },
    has,
    list: guard("plugin.list", () => api.pluginList()),
    inspect: guard("plugin.inspect", (path: string) => api.pluginInspect({ path })),
    install: guard("plugin.install", (path: string, packageHash: string) => api.pluginInstall({ path, packageHash }).then(() => undefined)),
    uninstall: guard("plugin.uninstall", (id: string, keepCredentials: boolean) => api.pluginUninstall({ id, keepCredentials }).then(() => undefined)),
    enable: guard("plugin.enable", (id: string) => api.pluginEnable({ id }).then(() => undefined)),
    disable: guard("plugin.disable", (id: string) => api.pluginDisable({ id }).then(() => undefined)),
    grant: guard("plugin.grant", (id, capability) => api.pluginGrant({ id, capability }).then(() => undefined)),
    revoke: guard("plugin.revoke", (id, capability) => api.pluginRevoke({ id, capability }).then(() => undefined)),
    logs: guard("plugin.logs", (id: string) => api.pluginLogs({ id })),
    ui: guard("plugin.ui", (id: string) => send<PluginUiResult>("plugin.ui", { id })),
    options: guard("plugin.options", (params: PluginOptionsParams) => send<PluginOptionsResult>("plugin.options", params)),
    invoke: guard("plugin.invoke", (params: PluginInvokeParams) => send<PluginInvokeResult>("plugin.invoke", params)),
    getSettings: guard("plugin.getSettings", (id: string) => send<PluginSettingsResult>("plugin.getSettings", { id })),
    setSettings: guard("plugin.setSettings", (id: string, values: Record<string, unknown>) => send<void>("plugin.setSettings", { id, values }).then(() => undefined)),
    update: guard("plugin.update", (id: string, version: string) => send<void>("plugin.update", { id, version }).then(() => undefined)),
    run: guard("plugin.run", (id: string, task: string) => send<void>("plugin.run", { id, task }).then(() => undefined)),
    answer: absent("job.answer"),
    jobFields: () => ({}),
    probeFields: () => ({}),
    planSteps: absent("job.planSteps"),
    listen: (listener) =>
      link.listen((notification) => {
        if (notification.method === "plugin.changed") {
          listener(notification.params as PluginChangedEvent);
        }
      }),
  };
}

/** No plugins: every surface reads `isAvailable` first and stays as it was. */
export function noGateway(): PluginGateway {
  return engineGateway({ call: (method) => absent(method)(), listen: () => () => undefined }, []);
}
