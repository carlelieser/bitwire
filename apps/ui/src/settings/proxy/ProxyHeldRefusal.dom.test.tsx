// A held Resolve DNS change that the engine refuses shows its reason on its own row (P-165, #709).
// Type is the other control held behind the pair's send (P-159); a Type and a Resolve DNS held together are refused as one change.

import { screen } from "@solidjs/testing-library";
import { describe, expect, it, vi } from "vitest";

import { refused } from "../../preview/refusals";
import { flush, holdPatches, open, radio, type, typeSelect } from "../../testing/proxySection";

const HELD = "held.example.com";
const REFUSAL = () => refused({ kind: "invalid_input" }, "the store is read-only.");
const DNS_REFUSED_TEXT = "Bitwire couldn't save Resolve DNS through proxy: the store is read-only.";
const TYPE_REFUSED_TEXT = "Bitwire couldn't save Type: the store is read-only.";
const DNS_MESSAGE = "proxy.remote_dns-message";
const TYPE_MESSAGE = "proxy.manual.type-message";

type Opened = Awaited<ReturnType<typeof open>>;

const dnsSwitch = () => screen.getByRole("switch", { name: "Resolve DNS through proxy" }) as HTMLInputElement;
const labelOf = (id: string) => document.getElementById(id)?.closest(".setting")?.querySelector(".setting-label")?.textContent;

/** Another client has stored SOCKS5, so Resolve DNS is shown; Manual is chosen and the pair is sent, which the engine has not answered. */
async function sendPairWithSocks5(user: Opened["user"], engine: Opened["engine"]) {
  const outside = vi.mocked(engine.settingsPatch).getMockImplementation() as typeof engine.settingsPatch;
  await outside({ "proxy.manual.type": "socks5" });
  await flush();
  const held = holdPatches(engine);
  await user.click(radio("Manual"));
  await type(user, "Host", HELD);
  await type(user, "Port", "3128");
  return held;
}

/** Turns Resolve DNS off while the pair is out, and lets the pair be answered so the held change goes out. */
async function sendHeldDns(user: Opened["user"], engine: Opened["engine"]) {
  const held = await sendPairWithSocks5(user, engine);
  await user.click(dnsSwitch());
  expect(held.sent).toHaveLength(1);
  await held.release(0);
  expect(held.sent[1]).toEqual({ "proxy.remote_dns": false });
  return held;
}

describe("a Resolve DNS change held behind the pair's send", () => {
  it("reverts when refused, and shows the reason under its own row as an error", async () => {
    const { user, engine } = await open();
    const held = await sendHeldDns(user, engine);

    await held.refuse(1, REFUSAL());

    expect(dnsSwitch().checked).toBe(true);
    const shown = document.getElementById(DNS_MESSAGE);
    expect(shown?.textContent).toBe(DNS_REFUSED_TEXT);
    expect(labelOf(DNS_MESSAGE)).toBe("Resolve DNS through proxy");
    expect(shown?.closest(".setting-control")?.querySelector("[role=alert]")).toBe(shown);
  });

  it("clears the reason on the next change in its row", async () => {
    const { user, engine } = await open();
    const held = await sendHeldDns(user, engine);
    await held.refuse(1, REFUSAL());

    await user.click(dnsSwitch());
    await flush();

    expect(screen.queryByText(DNS_REFUSED_TEXT)).toBeNull();
  });

  it("shows no message and keeps the value when the engine accepts it", async () => {
    const { user, engine } = await open();
    const held = await sendHeldDns(user, engine);

    await held.release(1);

    expect(screen.queryByText(DNS_REFUSED_TEXT)).toBeNull();
    expect(document.getElementById(DNS_MESSAGE)).toBeNull();
    expect(dnsSwitch().checked).toBe(false);
    expect((await engine.settingsGet())["proxy.remote_dns"]).toBe(false);
  });

  it("does not put the reason under Type, which it did not change", async () => {
    const { user, engine } = await open();
    const held = await sendHeldDns(user, engine);

    await held.refuse(1, REFUSAL());

    expect(document.getElementById(TYPE_MESSAGE)).toBeNull();
  });
});

describe("a Type and a Resolve DNS held together and refused as one change", () => {
  async function refuseBoth() {
    const { user, engine } = await open();
    const held = holdPatches(engine);
    await user.click(radio("Manual"));
    await type(user, "Host", HELD);
    await type(user, "Port", "3128");
    await user.click(typeSelect());
    await user.click(screen.getByRole("option", { name: "SOCKS5" }));
    await flush();
    await user.click(dnsSwitch());
    await held.release(0);
    expect(held.sent[1]).toEqual({ "proxy.manual.type": "socks5", "proxy.remote_dns": false });
    await held.refuse(1, REFUSAL());
    return user;
  }

  it("shows the reason under each row", async () => {
    await refuseBoth();

    expect(document.getElementById(TYPE_MESSAGE)?.textContent).toBe(TYPE_REFUSED_TEXT);
    expect(document.getElementById(DNS_MESSAGE)?.textContent).toBe(DNS_REFUSED_TEXT);
  });

  it("clears each row's reason on that row's next change, and leaves the other's", async () => {
    const user = await refuseBoth();

    await user.click(typeSelect());
    await user.click(screen.getByRole("option", { name: "HTTPS" }));
    await flush();

    expect(document.getElementById(TYPE_MESSAGE)).toBeNull();
    expect(document.getElementById(DNS_MESSAGE)?.textContent).toBe(DNS_REFUSED_TEXT);
  });
});
