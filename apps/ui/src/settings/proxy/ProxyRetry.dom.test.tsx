// A refused Host, Port, or Bypass (P-157, P-161): a busy engine is asked again
// with no edit; a change a newer one replaced keeps what was typed with an
// information message and is sent on Enter (Host, Port) or ⌘Enter / Ctrl+Enter
// (Bypass), never on leaving the field, and Esc takes the value in force.

import { afterEach, describe, expect, it, vi } from "vitest";

import { EngineError } from "../../engine/errors";
import { field, flush, open, type } from "../../testing/proxySection";

const busy = () => new EngineError({ code: 1501, message: "the engine is busy", data: { kind: "busy" } });
const superseded = () => new EngineError({ code: 1502, message: "replaced by a newer change", data: { kind: "superseded" } });
const messageOf = (name: string) => document.getElementById(`${name}-message`);

const ROWS = [
  { name: "Host", key: "proxy.manual.host", id: "proxy.manual.host", typed: "typed.example.com", elsewhere: "elsewhere.example.com", sent: "typed.example.com" },
  { name: "Port", key: "proxy.manual.port", id: "proxy.manual.port", typed: "8080", elsewhere: "9090", sent: 8080 },
] as const;

async function refusedWith(row: (typeof ROWS)[number], error: Error) {
  const session = await open("proxies-manual");
  const inForce = field(row.name).value;
  vi.mocked(session.engine.settingsPatch).mockRejectedValueOnce(error);
  await type(session.user, row.name, row.typed);
  return { ...session, inForce };
}

describe.each(ROWS)("a $name the engine was too busy to save (P-161)", (row) => {
  it("keeps the text with the reason, and sends it again on Enter with no edit", async () => {
    const { user, patches } = await refusedWith(row, busy());
    expect(field(row.name).value).toBe(row.typed);
    expect(messageOf(row.id)?.dataset.severity).toBe("danger");
    expect(messageOf(row.id)?.textContent).toContain("the engine is busy");

    await user.keyboard("{Enter}");
    await flush();

    expect(patches).toHaveLength(1);
    expect(patches[0]).toEqual({ [row.key]: row.sent });
    expect(messageOf(row.id)?.textContent ?? "").not.toContain("busy");
  });

  it("sends it again on leaving the field", async () => {
    const { user, patches } = await refusedWith(row, busy());

    await user.tab();
    await flush();

    expect(patches).toHaveLength(1);
  });

  it("takes the value in force on Esc", async () => {
    const { user, patches, inForce } = await refusedWith(row, busy());

    await user.keyboard("{Escape}");
    await user.tab();
    await flush();

    expect(field(row.name).value).toBe(inForce);
    expect(patches).toHaveLength(0);
  });
});

/** The person is typing in `row` when another client changes it, and the engine then answers theirs as replaced. */
async function replacedWhileTyping(row: (typeof ROWS)[number]) {
  const session = await open("proxies-manual");
  await session.user.clear(field(row.name));
  await session.user.type(field(row.name), row.typed);
  await session.engine.settingsPatch({ [row.key]: row.name === "Port" ? Number(row.elsewhere) : row.elsewhere });
  await flush();
  vi.mocked(session.engine.settingsPatch).mockRejectedValueOnce(superseded());
  await session.user.keyboard("{Enter}");
  await flush();
  return session;
}

describe.each(ROWS)("a $name another client changed while it was being edited (P-161)", (row) => {
  it("keeps the typed text with an information message that names the value that arrived", async () => {
    await replacedWhileTyping(row);

    expect(field(row.name).value).toBe(row.typed);
    expect(messageOf(row.id)?.dataset.severity).toBe("info");
    expect(messageOf(row.id)?.textContent).toBe(`This setting was changed elsewhere to ${row.elsewhere} while you were editing. Press Enter to save yours instead.`);
  });

  it("sends the typed text on Enter", async () => {
    const { user, patches } = await replacedWhileTyping(row);
    const before = patches.length;

    await user.keyboard("{Enter}");
    await flush();

    expect(patches).toHaveLength(before + 1);
    expect(patches.at(-1)).toEqual({ [row.key]: row.sent });
  });

  it("sends nothing on leaving the field", async () => {
    const { user, patches } = await replacedWhileTyping(row);
    const before = patches.length;

    await user.tab();
    await flush();

    expect(patches).toHaveLength(before);
    expect(field(row.name).value).toBe(row.typed);
  });

  it("takes the value in force on Esc", async () => {
    const { user } = await replacedWhileTyping(row);

    await user.keyboard("{Escape}");
    await flush();

    expect(field(row.name).value).toBe(row.elsewhere);
    expect(messageOf(row.id)).toBeNull();
  });
});

const PLATFORMS = [
  { platform: "MacIntel", key: "⌘Enter", press: "{Meta>}{Enter}{/Meta}" },
  { platform: "Win32", key: "Ctrl+Enter", press: "{Control>}{Enter}{/Control}" },
] as const;

afterEach(() => vi.restoreAllMocks());

async function bypassWith(platform: string, error: Error) {
  vi.spyOn(navigator, "platform", "get").mockReturnValue(platform);
  const session = await open("proxies-manual");
  await session.user.clear(field("Bypass"));
  await session.user.type(field("Bypass"), "typed.example.com");
  vi.mocked(session.engine.settingsPatch).mockRejectedValueOnce(error);
  await session.user.tab();
  await flush();
  return session;
}

describe.each(PLATFORMS)("a Bypass list refused on $platform", ({ platform, key }) => {
  it("sends a busy refusal again on leaving the field", async () => {
    const { user, patches } = await bypassWith(platform, busy());
    expect(messageOf("proxy.bypass")?.textContent).toContain("the engine is busy");

    await user.click(field("Bypass"));
    await user.tab();
    await flush();
    expect(patches).toHaveLength(1);
  });

  it("says a replaced change was changed elsewhere, with the key and no value", async () => {
    await bypassWith(platform, superseded());

    expect(messageOf("proxy.bypass")?.dataset.severity).toBe("info");
    expect(messageOf("proxy.bypass")?.textContent).toBe(`This setting was changed elsewhere while you were editing. Press ${key} to save yours instead.`);
    expect(field("Bypass").value).toBe("typed.example.com");
  });

  it("sends nothing on leaving the field, and takes the value in force on Esc", async () => {
    const { user, patches } = await bypassWith(platform, superseded());

    await user.click(field("Bypass"));
    await user.tab();
    await flush();
    expect(patches).toHaveLength(0);

    await user.click(field("Bypass"));
    await user.keyboard("{Escape}");
    await flush();
    expect(field("Bypass").value).not.toBe("typed.example.com");
    expect(messageOf("proxy.bypass")?.textContent).not.toContain("changed elsewhere");
    expect(patches).toHaveLength(0);
  });
});

describe.each(PLATFORMS)("a replaced Bypass list on $platform", ({ platform, press }) => {
  it("is sent by the key and by no other", async () => {
    const { user, patches } = await bypassWith(platform, superseded());
    const before = patches.length;

    await user.click(field("Bypass"));
    await user.keyboard(press);
    await flush();

    expect(patches).toHaveLength(before + 1);
    expect(patches.at(-1)).toEqual({ "proxy.bypass": ["typed.example.com"] });
  });

  it("is not sent by the other platform's key", async () => {
    const other = PLATFORMS.find((candidate) => candidate.platform !== platform);
    const { user, patches } = await bypassWith(platform, superseded());
    const before = patches.length;

    await user.click(field("Bypass"));
    await user.keyboard(other?.press ?? "");
    await flush();

    expect(patches).toHaveLength(before);
  });
});
