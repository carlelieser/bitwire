// The content is rebuilt when the method list changes: that means a different
// engine, whose plugins and settings must be read afresh. A reconnect to the
// same engine keeps it (#441).

import { type Accessor, createMemo, For, type JSX, splitProps } from "solid-js";

import type { Connection } from "../engine/connection";
import { PluginsProvider, type PluginsProviderProps } from "./context";
import type { PluginGateway } from "./gateway";

export type PluginsFor = (methods: readonly string[]) => PluginGateway;

/** The methods the engine listed when last connected, as one key. */
export function createListedMethods(connection: Accessor<Connection>): Accessor<string> {
  return createMemo<string>((previous) => {
    const current = connection();
    return current.kind === "connected" ? current.info.methods.join(",") : previous;
  }, "");
}

export interface EnginePluginsProps extends Omit<PluginsProviderProps, "gateway" | "children"> {
  listed: Accessor<string>;
  /** Plugins the window is given as they are. */
  plugins?: PluginGateway | undefined;
  /** Without either, the window shows no plugins. */
  pluginsFor?: PluginsFor | undefined;
  children: JSX.Element;
}

export function EnginePlugins(props: EnginePluginsProps) {
  const [own, rest] = splitProps(props, ["listed", "plugins", "pluginsFor", "children"]);
  const gatewayFor = (key: string) => own.plugins ?? own.pluginsFor?.(key === "" ? [] : key.split(","));
  return (
    <For each={[own.listed()]}>
      {(key) => (
        <PluginsProvider gateway={gatewayFor(key)} {...rest}>
          {own.children}
        </PluginsProvider>
      )}
    </For>
  );
}
