// What a window's surfaces read plugins from. Order is decided by the gated
// gateway's answers.

import { render } from "@solidjs/testing-library";
import { describe, expect, it } from "vitest";

import { GatedPlugins } from "../testing/gatedPlugins";
import { ManualScheduler } from "../testing/manualScheduler";
import { settleReads } from "../testing/user";
import { type Plugins, PluginsProvider, usePlugins } from "./context";
import { engineGateway } from "./engineGateway";

function Reader(props: { onRead: (plugins: Plugins | undefined) => void }) {
  props.onRead(usePlugins());
  return null;
}

describe("PluginsProvider", () => {
  it("has no plugins with the engine's gateway, and calls nothing", async () => {
    let read: Plugins | undefined;
    render(() => (
      <PluginsProvider>
        <Reader onRead={(plugins) => (read = plugins)} />
      </PluginsProvider>
    ));
    await settleReads();
    expect(read?.gateway.isAvailable).toBe(false);
    expect(read?.view()).toEqual({ kind: "unavailable" });
    expect(read?.entries()).toEqual([]);
  });

  it("follows a gateway's list while the window is open, and stops after", async () => {
    const plugins = new GatedPlugins();
    let read: Plugins | undefined;
    const { unmount } = render(() => (
      <PluginsProvider gateway={plugins.gateway} scheduler={new ManualScheduler()}>
        <Reader onRead={(found) => (read = found)} />
      </PluginsProvider>
    ));
    expect(read?.view()).toEqual({ kind: "loading" });
    plugins.take("list").answer({ plugins: [], canSideload: false });
    await settleReads();
    expect(read?.view()).toEqual({ kind: "loaded", entries: [], canSideload: false });
    unmount();
    expect(plugins.listening).toBe(0);
  });

  it("is absent outside a provider", () => {
    let read: Plugins | undefined = undefined;
    render(() => <Reader onRead={(found) => (read = found)} />);
    expect(read).toBeUndefined();
  });
});

describe("engineGateway", () => {
  it("reports no plugins, no job fields, and names the method it lacks", async () => {
    const gateway = engineGateway();
    expect(gateway.isAvailable).toBe(false);
    expect(gateway.jobFields({} as never)).toEqual({});
    gateway.listen(() => undefined)();
    await expect(gateway.list()).rejects.toThrow("plugin.list is not in this engine's API yet");
    await expect(gateway.answer("j1", {})).rejects.toThrow("job.answer");
  });
});
