// What a held value belongs to (#533): the stored proxy it was made against.

import { cleanup, render, screen } from "@solidjs/testing-library";
import { describe, expect, it, vi } from "vitest";

import { FakeEngine } from "../../preview/engine";
import { refused } from "../../preview/refusals";
import { SCENARIOS } from "../../preview/scenario";
import { createFakeShell } from "../../preview/shell";
import { FakeTransport } from "../../preview/transport";
import { PENDING_LINE, field, flush, has, holdPatches, open, radio, type, typeSelect } from "../../testing/proxySection";
import { person, settleReads } from "../../testing/user";
import { createClientSettingsFor } from "../apply";
import { SettingsWindow } from "../SettingsWindow";

const HELD = "held.example.com";
const OTHER = "other.example.com";
const PORT_REFUSAL = () => refused({ kind: "invalid_input", field: "proxy.manual.port" }, "proxy.mode is manual without proxy.manual.port");

type Opened = Awaited<ReturnType<typeof open>>;

/** Chooses Manual and SOCKS5, which the window holds while no host and port are saved. */
async function holdSocks5(user: Opened["user"]) {
  await user.click(radio("Manual"));
  await user.click(typeSelect());
  await user.click(screen.getByRole("option", { name: "SOCKS5" }));
  await flush();
}

/** The engine's answer to a change another client sends, as the window gets it. */
const outsideOf = (engine: Opened["engine"]) => vi.mocked(engine.settingsPatch).getMockImplementation() as typeof engine.settingsPatch;

describe("an outside change to the stored proxy", () => {
  it("drops a held Type when only the host is saved, so the Type row shows what is stored and the next edit sends no Type", async () => {
    const { user, engine, patches } = await open();
    await engine.settingsPatch({ "proxy.bypass": ["files.example.com"] });
    await flush();
    await holdSocks5(user);

    await engine.settingsPatch({ "proxy.manual.host": OTHER });
    await flush();

    expect(typeSelect().textContent).toContain("HTTP");
    expect(has("Resolve DNS through proxy")).toBe(false);
    await type(user, "Port", "1080");
    expect(patches.at(-1)).toEqual({ "proxy.manual.port": 1080, "proxy.mode": "manual" });
  });

  it("drops a held host when only the type is saved", async () => {
    const { user, engine } = await open();
    await user.click(radio("Manual"));
    await type(user, "Host", HELD);

    await engine.settingsPatch({ "proxy.manual.type": "https" });
    await flush();

    expect(field("Host").value).toBe("");
    expect(typeSelect().textContent).toContain("HTTPS");
  });

  it("keeps the held host and Type when the change is equal to what they were made against, or is another setting", async () => {
    const { user, engine } = await open();
    await holdSocks5(user);
    await type(user, "Host", HELD);

    await engine.settingsPatch({ "proxy.manual.type": "http" });
    await engine.settingsPatch({ "proxy.bypass": ["files.example.com"] });
    await flush();

    expect(field("Host").value).toBe(HELD);
    expect(typeSelect().textContent).toContain("SOCKS5");
    expect(screen.getByText(PENDING_LINE)).toBeTruthy();
  });

  it("empties a held port when a host is saved, and Enter in it then sends nothing", async () => {
    const { user, engine, patches } = await open();
    await user.click(radio("Manual"));
    await type(user, "Port", "3128");

    await engine.settingsPatch({ "proxy.manual.host": OTHER });
    await flush();

    expect(field("Host").value).toBe(OTHER);
    expect(field("Port").value).toBe("");
    await user.click(field("Port"));
    await user.keyboard("{Enter}");
    await flush();
    expect(patches).toEqual([{ "proxy.manual.host": OTHER }]);
    expect(screen.getByText(PENDING_LINE)).toBeTruthy();
  });
});

describe("a pair the engine refuses", () => {
  it("brings the held values back when the stored proxy is as it was", async () => {
    const { user, engine } = await open();
    const held = holdPatches(engine);
    await user.click(radio("Manual"));
    await type(user, "Host", HELD);
    await type(user, "Port", "3128");

    await held.refuse(0, PORT_REFUSAL());

    expect([field("Host").value, field("Port").value]).toEqual([HELD, "3128"]);
  });

  it("brings back nothing when another client saved a host meanwhile, which stays", async () => {
    const { user, engine } = await open();
    const outside = outsideOf(engine);
    const held = holdPatches(engine);
    await user.click(radio("Manual"));
    await type(user, "Host", HELD);
    await type(user, "Port", "3128");

    await outside({ "proxy.manual.host": OTHER });
    await flush();
    await held.refuse(0, PORT_REFUSAL());

    expect([field("Host").value, field("Port").value]).toEqual([OTHER, ""]);
  });
});

describe("an answer", () => {
  it("clears what its change carried, and a Type chosen while it was out stays", async () => {
    const { user, engine } = await open();
    const held = holdPatches(engine);
    await user.click(radio("Manual"));
    await type(user, "Host", HELD);
    await type(user, "Port", "3128");

    await user.click(typeSelect());
    await user.click(screen.getByRole("option", { name: "SOCKS5" }));
    await flush();
    await held.release(0);

    expect(held.sent[0]).toEqual({ "proxy.manual.host": HELD, "proxy.manual.port": 3128, "proxy.mode": "manual" });
    expect(typeSelect().textContent).toContain("SOCKS5");
  });

  it("leaves no held Type or Resolve DNS to ride along with the next edit", async () => {
    const { user, patches } = await open();
    await holdSocks5(user);
    await user.click(screen.getByRole("switch", { name: "Resolve DNS through proxy" }));
    await type(user, "Host", HELD);
    await type(user, "Port", "1080");

    await type(user, "Host", OTHER);

    expect(patches).toEqual([{ "proxy.manual.host": HELD, "proxy.manual.port": 1080, "proxy.manual.type": "socks5", "proxy.remote_dns": false, "proxy.mode": "manual" }, { "proxy.manual.host": OTHER }]);
  });
});

describe("a held host", () => {
  it("is still in its field when the person chooses System or None and then Manual again", async () => {
    const { user, patches } = await open();
    await user.click(radio("Manual"));
    await type(user, "Host", HELD);

    await user.click(radio("System"));
    await user.click(radio("Manual"));
    expect(field("Host").value).toBe(HELD);
    await user.click(radio("None"));
    await user.click(radio("Manual"));
    await flush();

    expect(field("Host").value).toBe(HELD);
    expect(screen.getByText(PENDING_LINE)).toBeTruthy();
    expect(patches).toEqual([{ "proxy.mode": "none" }]);
  });

  it("is gone when the Settings window is closed, which destroys it, and opened again", async () => {
    const scenario = SCENARIOS.proxies;
    const transport = new FakeTransport(new FakeEngine(scenario, 1_800_000_000), scenario.connection);
    const { shell } = createFakeShell({ desktop: scenario.desktop, leftOver: scenario.leftOver, channel: new BroadcastChannel("proxy-holds"), addText: "", updateResult: scenario.updateResult, openSettings: () => undefined }, []);
    history.replaceState(null, "", "/?section=proxies");
    const show = async () => {
      render(() => {
        const client = createClientSettingsFor(shell);
        return <SettingsWindow transport={transport} shell={shell} client={client} />;
      });
      await settleReads();
    };
    await show();
    await person().click(radio("Manual"));
    await type(person(), "Host", HELD);
    expect(field("Host").value).toBe(HELD);

    cleanup();
    await show();
    await person().click(radio("Manual"));

    expect(field("Host").value).toBe("");
  });
});
