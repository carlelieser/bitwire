// What happens to a Type chosen while a send was in flight, once it answers (P-155, #660).

import { screen } from "@solidjs/testing-library";
import { describe, expect, it, vi } from "vitest";

import { refused } from "../../preview/refusals";
import { PENDING_LINE, UNSET_LINE, field, flush, holdPatches, open, radio, type, typeSelect } from "../../testing/proxySection";

const HELD = "held.example.com";
const PORT_REFUSAL = () => refused({ kind: "invalid_input", field: "proxy.manual.port" }, "proxy.mode is manual without proxy.manual.port");
/** The engine names no field for a Type, so the refusal lands on the row of the only key the send held. */
const TYPE_REFUSAL = () => refused({ kind: "invalid_input" }, "the store is read-only.");
const TYPE_REFUSED_TEXT = "Bitwire couldn't save Type: the store is read-only.";
const TYPE_MESSAGE = "proxy.manual.type-message";

type Opened = Awaited<ReturnType<typeof open>>;

/** Chooses Manual and sends Host and Port, which the engine has not answered yet. */
async function sendPair(user: Opened["user"], engine: Opened["engine"]) {
  const held = holdPatches(engine);
  await user.click(radio("Manual"));
  await type(user, "Host", HELD);
  await type(user, "Port", "3128");
  return held;
}

async function chooseSocks5(user: Opened["user"]) {
  await user.click(typeSelect());
  await user.click(screen.getByRole("option", { name: "SOCKS5" }));
  await flush();
}

describe("a Type chosen while the pair is out", () => {
  it("goes out when the pair is answered, and the Type row then shows a type in use", async () => {
    const { user, engine } = await open();
    const held = await sendPair(user, engine);
    await chooseSocks5(user);
    expect(held.sent).toHaveLength(1);

    await held.release(0);
    expect(held.sent[1]).toEqual({ "proxy.manual.type": "socks5" });
    await held.release(1);

    expect(typeSelect().textContent).toContain("SOCKS5");
    expect((await engine.settingsGet())["proxy.manual.type"]).toBe("socks5");
  });

  it("goes out with a Resolve DNS chosen in the same window, as one change", async () => {
    const { user, engine } = await open();
    const held = await sendPair(user, engine);
    await chooseSocks5(user);
    await user.click(screen.getByRole("switch", { name: "Resolve DNS through proxy" }));

    await held.release(0);

    expect(held.sent[1]).toEqual({ "proxy.manual.type": "socks5", "proxy.remote_dns": false });
  });

  it("sends nothing more when none was chosen", async () => {
    const { user, engine } = await open();
    const held = await sendPair(user, engine);

    await held.release(0);

    expect(held.sent).toHaveLength(1);
  });

  it("is sent once, and the Type row keeps it, when the engine refuses it", async () => {
    const { user, engine } = await open();
    const held = await sendPair(user, engine);
    await chooseSocks5(user);

    await held.release(0);
    await held.refuse(1, new Error("refused"));

    expect(held.sent).toHaveLength(2);
    expect(typeSelect().textContent).toContain("HTTP");
  });

  it("shows the engine's refusal under the Type row, as an error, until the Type is changed again (P-159)", async () => {
    const { user, engine } = await open();
    const held = await sendPair(user, engine);
    await chooseSocks5(user);

    await held.release(0);
    await held.refuse(1, TYPE_REFUSAL());

    const shown = document.getElementById(TYPE_MESSAGE);
    expect(shown?.textContent).toBe(TYPE_REFUSED_TEXT);
    expect(shown?.closest(".setting")?.querySelector(".setting-label")?.textContent).toBe("Type");
    expect(typeSelect().textContent).toContain("HTTP");
    await user.click(typeSelect());
    await user.click(screen.getByRole("option", { name: "HTTPS" }));
    await flush();
    expect(screen.queryByText(TYPE_REFUSED_TEXT)).toBeNull();
  });
});

describe("a Type chosen while the pair is out and then refused", () => {
  it("stays held with the pair, which is not sent again, and the pending line stays", async () => {
    const { user, engine } = await open();
    const held = await sendPair(user, engine);
    await chooseSocks5(user);

    await held.refuse(0, PORT_REFUSAL());

    expect(held.sent).toHaveLength(1);
    expect([field("Host").value, field("Port").value]).toEqual([HELD, "3128"]);
    expect(typeSelect().textContent).toContain("SOCKS5");
    expect(screen.getByText(PENDING_LINE)).toBeTruthy();
    expect(screen.queryByText(UNSET_LINE)).toBeNull();
  });

  it("goes out when another client saved the same pair meanwhile, which the refusal then leaves in place", async () => {
    const { user, engine } = await open();
    const outside = vi.mocked(engine.settingsPatch).getMockImplementation() as typeof engine.settingsPatch;
    const held = await sendPair(user, engine);
    await chooseSocks5(user);

    await outside({ "proxy.manual.host": HELD, "proxy.manual.port": 3128 });
    await flush();
    await held.refuse(0, PORT_REFUSAL());

    expect(held.sent[1]).toEqual({ "proxy.manual.type": "socks5" });
  });
});

describe("a Type chosen with the pair not complete", () => {
  it("stays held until the pair is complete, and the pending line stays", async () => {
    const { user, patches } = await open();
    await user.click(radio("Manual"));
    await type(user, "Host", HELD);

    await chooseSocks5(user);

    expect(patches).toEqual([]);
    expect(typeSelect().textContent).toContain("SOCKS5");
    expect(screen.getByText(PENDING_LINE)).toBeTruthy();
  });
});

describe("the line under Host and Port", () => {
  it("is P-130's when the saved mode is Manual and the host and port are unset", async () => {
    await open("proxies-variable-manual");

    expect(screen.getByText(UNSET_LINE)).toBeTruthy();
    expect(screen.queryByText(PENDING_LINE)).toBeNull();
    expect(field("Port").getAttribute("aria-describedby")).toContain("proxy.manual.port-message");
  });

  it("is P-130's when only the port is unset, and goes when it is saved", async () => {
    const { user } = await open("proxies-variable-host");

    expect(screen.getByText(UNSET_LINE)).toBeTruthy();
    expect(screen.queryByText(PENDING_LINE)).toBeNull();
    await type(user, "Port", "3128");

    expect(screen.queryByText(UNSET_LINE)).toBeNull();
  });

  it("is the pending line when Manual is only chosen in the window", async () => {
    const { user } = await open();

    await user.click(radio("Manual"));

    expect(screen.getByText(PENDING_LINE)).toBeTruthy();
    expect(screen.queryByText(UNSET_LINE)).toBeNull();
  });

  it("is gone once the port is saved", async () => {
    const { user } = await open("proxies-variable-manual");
    await type(user, "Host", HELD);
    await type(user, "Port", "3128");

    expect(screen.queryByText(UNSET_LINE)).toBeNull();
  });
});

describe("a Host or Port left by a click while its send is out", () => {
  it("sends the pair once", async () => {
    const { user, engine } = await open();
    const held = await sendPair(user, engine);

    await user.click(field("Host"));
    await user.click(typeSelect());
    await user.keyboard("{Escape}");
    await held.release(0);

    expect(held.sent).toHaveLength(1);
  });
});
