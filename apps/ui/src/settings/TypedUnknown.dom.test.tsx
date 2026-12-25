// P-122 in Settings, for every kind of row (#543): a change whose connection
// closed before the engine answered is a typed outcome, so its row warns that
// it may or may not have been saved; a refusal that only reads the same is no
// such outcome and stays a failure.

import { render, screen } from "@solidjs/testing-library";
import { describe, expect, it, vi } from "vitest";

import { LinkError, unknownOutcome } from "../engine/errors";
import { FakeEngine } from "../preview/engine";
import { refused } from "../preview/refusals";
import { SCENARIOS } from "../preview/scenario";
import { FakeTransport } from "../preview/transport";
import { settingsOf } from "../testing/engineSettings";
import { flush as proxyFlush, open as openProxies, type } from "../testing/proxySection";
import { flush as keepFlush, open as openKeep, pick } from "../testing/keepHistorySession";
import { flush, openSection } from "../testing/settingsSection";
import { person } from "../testing/user";
import { wholeText } from "../testing/wholeText";
import { EngineSwitchSetting, FolderSetting } from "./EngineFields";

const lost = () => new LinkError({ kind: "closed", cause: "reset", outcome: "unknown" }, { generation: 1, isStale: false });
const saidFor = (label: string) => `Bitwire lost its connection to the engine before hearing back, so ${label} may or may not have been saved. Check it once Bitwire reconnects.`;

/** The warning or failure a row shows, by what it says. */
function shown(text: string) {
  const element = screen.getByText(wholeText(text)).closest("[data-severity]");
  return (element as HTMLElement | null)?.dataset.severity;
}

/** A settings store over the fake engine whose settings changes are lost with the connection. */
async function lostStore() {
  const transport = new FakeTransport(new FakeEngine(SCENARIOS.all, 1_800_000_000), { kind: "up" });
  await transport.connect();
  const settings = settingsOf(transport);
  const call = transport.call.bind(transport);
  vi.spyOn(transport, "call").mockImplementation((method, params) => (method === "settings.patch" ? Promise.reject(lost()) : call(method, params)));
  await vi.advanceTimersByTimeAsync(0);
  return settings;
}

describe("a row whose change has an unknown outcome", () => {
  it("is a number field", async () => {
    const { user, engine } = await openSection("connections");
    vi.spyOn(engine, "settingsPatch").mockRejectedValueOnce(lost());

    await user.click(screen.getByRole("spinbutton", { name: "Per download" }));
    await user.keyboard("{ArrowUp}{Enter}");
    await flush();

    expect(shown(saidFor("Per download"))).toBe("warning");
  });

  it("is a select", async () => {
    const { user, engine } = await openSection("advanced");
    vi.spyOn(engine, "settingsPatch").mockRejectedValueOnce(lost());

    await user.click(screen.getByRole("button", { name: /^If the server's file changes/ }));
    await user.click(screen.getByRole("option", { name: "Fail" }));
    await flush();

    expect(shown(saidFor("If the server's file changes"))).toBe("warning");
  });

  it("is a switch", async () => {
    const settings = await lostStore();
    render(() => <EngineSwitchSetting engine={settings} setting="storage.sort_by_category" label="Sort into category folders" />);

    await person().click(screen.getByRole("switch", { name: "Sort into category folders" }));
    await vi.advanceTimersByTimeAsync(0);

    expect(shown(saidFor("Sort into category folders"))).toBe("warning");
  });

  it("is the download folder", async () => {
    const settings = await lostStore();
    render(() => <FolderSetting engine={settings} label="Download folder" chooseFolder={async () => null} />);
    const user = person();

    await user.clear(screen.getByLabelText("Download folder"));
    await user.type(screen.getByLabelText("Download folder"), "/downloads/new{Enter}");
    await vi.advanceTimersByTimeAsync(0);

    expect(shown(saidFor("Download folder"))).toBe("warning");
  });

  it("is Keep history", async () => {
    const session = await openKeep("history-retention-stored");
    session.patch.mockRejectedValueOnce(lost());

    await pick(session, "Forever");
    await keepFlush();

    expect(shown(saidFor("Keep history"))).toBe("warning");
  });

  it("is a proxy field", async () => {
    const { user, engine } = await openProxies("proxies-manual");
    vi.spyOn(engine, "settingsPatch").mockRejectedValueOnce(lost());

    await type(user, "Host", "other.example.com");
    await proxyFlush();

    expect(shown(saidFor("Host"))).toBe("warning");
  });
});

describe("a refusal that only reads like the unknown outcome", () => {
  it("stays a failure on a settings row, as the engine's own words", async () => {
    const { user, engine } = await openSection("connections");
    vi.spyOn(engine, "settingsPatch").mockRejectedValueOnce(refused({ kind: "invalid_input", path: "connections.per_job" }, unknownOutcome()));

    await user.click(screen.getByRole("spinbutton", { name: "Per download" }));
    await user.keyboard("{ArrowUp}{Enter}");
    await flush();

    expect(shown(`Bitwire couldn't save Per download: ${unknownOutcome().slice(0, -1)}.`)).toBe("danger");
  });
});
