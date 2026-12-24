// The real gateway over an engine that lists some methods: a part whose
// methods are missing is not drawn (A-103).

import { render, screen } from "@solidjs/testing-library";
import { describe, expect, it, vi } from "vitest";

import { EngineError } from "../../engine/errors";
import { FULL_PLUGIN_METHODS, MAIN_PLUGIN_METHODS } from "../../preview/pluginMethods";
import { person, settle, settleReads } from "../../testing/user";
import { PluginsProvider } from "../context";
import { engineGateway } from "../engineGateway";
import { PluginsSection } from "./PluginsSection";

const NTFY = { id: "ntfy", name: "ntfy", version: "1.0.0", description: "", status: "enabled", isSideloaded: false, hasUi: true, capabilities: [] };

async function showPage(methods: readonly string[], answer: (method: string) => Promise<unknown> = async () => ({})) {
  const link = {
    call: (method: string) => {
      if (method === "plugin.list") {
        return Promise.resolve({ plugins: [NTFY], canSideload: true });
      }
      return method === "plugin.ui" ? Promise.resolve({ id: "ntfy", document: { version: 1 } }) : answer(method);
    },
    listen: () => () => undefined,
  };
  render(() => (
    <PluginsProvider gateway={engineGateway(link, methods)}>
      <PluginsSection choosePackage={async () => null} />
    </PluginsProvider>
  ));
  await settleReads();
  await person().click(screen.getByRole("button", { name: "ntfy" }));
  settle();
}

describe("a plugin's page against an engine", () => {
  it("shows no Settings tab and no Update, while the list and its switch work, without plugin.ui", async () => {
    await showPage(MAIN_PLUGIN_METHODS);

    expect(screen.queryByRole("tab", { name: "Settings" })).toBeNull();
    expect(screen.getAllByRole("tab").map((tab) => tab.textContent)).toEqual(["Permissions", "Activity", "About"]);
    expect(screen.getByRole("switch", { name: "Turn on ntfy" })).toBeTruthy();
  });

  it("shows the Settings tab when the engine lists the plugin methods it needs", async () => {
    await showPage(FULL_PLUGIN_METHODS, async (method) => (method === "plugin.getSettings" ? { values: {} } : {}));

    expect(screen.getByRole("tab", { name: "Settings" })).toBeTruthy();
  });

  it("hides the Activity tab once plugin.logs meets method_not_found, with no error shown", async () => {
    vi.spyOn(console, "warn").mockImplementation(() => undefined);
    const missing = new EngineError({ code: -32601, message: "unknown method plugin.logs", data: { kind: "method_not_found" } });
    await showPage(MAIN_PLUGIN_METHODS, (method) => (method === "plugin.logs" ? Promise.reject(missing) : Promise.resolve({})));
    await person().click(screen.getByRole("tab", { name: "Activity" }));
    await settleReads();

    expect(screen.queryByRole("tab", { name: "Activity" })).toBeNull();
    expect(screen.queryByText(/Couldn't read the activity/)).toBeNull();
  });
});
