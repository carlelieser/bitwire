import { render, screen, within } from "@solidjs/testing-library";
import { createRoot } from "solid-js";
import { describe, expect, it, vi } from "vitest";

import { EngineApi } from "../engine/rpc.gen";
import type { EngineConnection } from "../engine/session";
import { FakeEngine } from "../preview/engine";
import { type ScenarioName, SCENARIOS } from "../preview/scenario";
import { FakeTransport } from "../preview/transport";
import type { Shell } from "../shell";
import { person } from "../testing/user";
import { SECTIONS } from "./catalog";
import { createClientSettings } from "./client";
import { createEngineSettings } from "./engine";
import { SectionContent } from "./SectionContent";

const NOW = 1_800_000_000;
const LABEL = "Keep history";
const flush = () => vi.advanceTimersByTimeAsync(0);

async function open(scenario: ScenarioName) {
  const engine = new FakeEngine(SCENARIOS[scenario], NOW);
  const transport = new FakeTransport(engine, { kind: "up" });
  await transport.connect();
  const api = new EngineApi(transport);
  const settings = createRoot(() => createEngineSettings(api, transport, () => true));
  const client = createRoot(() => createClientSettings({ storage: localStorage, announce: () => undefined }));
  const section = SECTIONS.find((candidate) => candidate.id === "downloads");
  if (section === undefined) {
    throw new Error("The settings catalog has no Downloads section.");
  }
  const connection = { isConnected: () => true } as unknown as EngineConnection;
  await flush();
  render(() => <SectionContent api={api} engine={settings} client={client} shell={{} as Shell} connection={connection} dataDir={undefined} section={section} />);
  await flush();
  return { user: person(), engine, patch: vi.spyOn(engine, "settingsPatch"), count: vi.spyOn(engine, "historyCountExpired") };
}

const trigger = () => screen.getByRole("button", { name: new RegExp(`^${LABEL}`) });
const field = (name: "Days to keep" | "Downloads to keep") => screen.getByRole("spinbutton", { name }) as HTMLInputElement;
const asked = () => screen.queryByRole("alertdialog");
const kept = async (engine: FakeEngine) => (await engine.settingsGet())["history.retention"];

type Session = Awaited<ReturnType<typeof open>>;

async function pick(session: Session, choice: "Forever" | "Days…" | "Items…") {
  await session.user.click(trigger());
  await session.user.click(screen.getByRole("option", { name: choice }));
  await flush();
}

async function enter(session: Session, name: "Days to keep" | "Downloads to keep", text: string) {
  await session.user.clear(field(name));
  await session.user.type(field(name), `${text}{Enter}`);
  await flush();
}

describe("the Keep history setting", () => {
  it("offers Forever, Days…, and Items…, and starts at what the engine holds", async () => {
    const { user } = await open("history-retention");
    expect(trigger().textContent).toContain("Forever");
    expect(screen.queryByRole("spinbutton")).toBeNull();

    await user.click(trigger());

    expect(within(screen.getByRole("listbox")).getAllByRole("option").map((option) => option.textContent)).toEqual(["Forever", "Days…", "Items…"]);
  });

  it("shows the number of a stored value in its field, in the unit it was kept in", async () => {
    await open("history-retention-stored");

    expect(trigger().textContent).toContain("Days…");
    expect(field("Days to keep").value).toBe("400");
  });

  it("sends nothing when Days… is picked until a number is entered", async () => {
    const session = await open("history-retention");

    await pick(session, "Days…");

    expect(field("Days to keep").value).toBe("");
    expect(session.patch).not.toHaveBeenCalled();
    expect(session.count).not.toHaveBeenCalled();
    expect(await kept(session.engine)).toBe("forever");
  });

  it("sets a value at once, asking nothing, when it would remove no download", async () => {
    const session = await open("history-retention");
    await pick(session, "Items…");

    await enter(session, "Downloads to keep", "500");

    expect(asked()).toBeNull();
    expect(await kept(session.engine)).toBe("500 items");
    expect(session.count).toHaveBeenCalledWith({ retention: "500 items" });
  });

  it("asks first when a value would remove downloads, with the engine's count, and sets nothing yet", async () => {
    const session = await open("history-retention");
    await pick(session, "Days…");

    await enter(session, "Days to keep", "30");

    const dialog = within(asked() as HTMLElement);
    expect(dialog.getByText("7 downloads will be removed from history. The files stay.")).toBeTruthy();
    expect(session.patch).not.toHaveBeenCalled();
    expect(await kept(session.engine)).toBe("forever");
  });

  it("words one download in the singular", async () => {
    const session = await open("history-retention-stored");

    await enter(session, "Days to keep", "399");

    expect(within(asked() as HTMLElement).getByText("1 download will be removed from history. The file stays.")).toBeTruthy();
  });

  it("leaves the value unchanged and sends no patch when the safe button is pressed", async () => {
    const session = await open("history-retention");
    await pick(session, "Days…");
    await enter(session, "Days to keep", "30");

    await session.user.click(screen.getByRole("button", { name: "Keep current setting" }));
    await flush();

    expect(asked()).toBeNull();
    expect(session.patch).not.toHaveBeenCalled();
    expect(await kept(session.engine)).toBe("forever");
    expect(trigger().textContent).toContain("Forever");
    expect(screen.queryByRole("spinbutton")).toBeNull();
  });

  it("leaves the value unchanged when the dialog is dismissed with Escape", async () => {
    const session = await open("history-retention");
    await pick(session, "Items…");
    await enter(session, "Downloads to keep", "5");

    await session.user.keyboard("{Escape}");
    await flush();

    expect(asked()).toBeNull();
    expect(session.patch).not.toHaveBeenCalled();
    expect(await kept(session.engine)).toBe("forever");
  });

  it("removes once Remove is pressed, and the field shows the value as the engine keeps it", async () => {
    const session = await open("history-retention");
    await pick(session, "Days…");
    await enter(session, "Days to keep", "30");

    await session.user.click(screen.getByRole("button", { name: "Remove from history" }));
    await flush();

    expect(await kept(session.engine)).toBe("30d");
    expect(session.patch).toHaveBeenCalledWith({ "history.retention": "30d" });
    expect(asked()).toBeNull();
    expect(field("Days to keep").value).toBe("30");
  });

  it("is answered by keyboard: the safe button has the focus, and Enter keeps", async () => {
    const session = await open("history-retention");
    await pick(session, "Days…");
    await enter(session, "Days to keep", "30");
    expect(document.activeElement?.textContent).toBe("Keep current setting");

    await session.user.keyboard("{Enter}");
    await flush();

    expect(session.patch).not.toHaveBeenCalled();
    expect(await kept(session.engine)).toBe("forever");
  });

  it("asks once, though leaving the field for the dialog could send the number again", async () => {
    const session = await open("history-retention");
    await pick(session, "Days…");

    await enter(session, "Days to keep", "30");

    expect(session.count).toHaveBeenCalledTimes(1);
  });

  it("changes the unit of a stored number at once, asking only when that removes downloads", async () => {
    const session = await open("history-retention-stored");

    await pick(session, "Items…");

    expect(session.count).toHaveBeenCalledWith({ retention: "400 items" });
    expect(await kept(session.engine)).toBe("400 items");
    expect(field("Downloads to keep").value).toBe("400");
  });

  it("sets Forever at once, without asking the engine for a count", async () => {
    const session = await open("history-retention-stored");

    await pick(session, "Forever");

    expect(await kept(session.engine)).toBe("forever");
    expect(session.count).not.toHaveBeenCalled();
    expect(asked()).toBeNull();
  });
});

describe("the Keep history confirmation's question", () => {
  const title = () => within(asked() as HTMLElement).getByRole("heading").textContent;

  it.each([
    ["Days…", "Days to keep", "30", "Remove downloads older than 30 days from history?"],
    ["Days…", "Days to keep", "1", "Remove downloads older than 1 day from history?"],
    ["Items…", "Downloads to keep", "5", "Remove all but the last 5 downloads from history?"],
    ["Items…", "Downloads to keep", "1", "Remove all but the last download from history?"],
  ] as const)("names what %s %s %s removes", async (choice, name, text, expected) => {
    const session = await open("history-retention");
    await pick(session, choice);

    await enter(session, name, text);

    expect(title()).toBe(expected);
  });

  it("is the same when only removals still to come are asked about", async () => {
    const session = await open("history-retention-clock");
    await pick(session, "Days…");

    await enter(session, "Days to keep", "401");

    expect(title()).toBe("Remove downloads older than 401 days from history?");
  });

  it("offers Keep current setting, which is focused, and Remove from history", async () => {
    const session = await open("history-retention");
    await pick(session, "Days…");

    await enter(session, "Days to keep", "30");

    const buttons = within(asked() as HTMLElement).getAllByRole("button").map((button) => button.textContent);
    expect(buttons).toEqual(["Keep current setting", "Remove from history"]);
    expect(document.activeElement?.textContent).toBe("Keep current setting");
  });
});

describe("the Keep history confirmation while the engine watches the clock", () => {
  it("adds a second sentence for what goes once the clock is confirmed", async () => {
    const session = await open("history-retention-clock");
    await pick(session, "Days…");

    await enter(session, "Days to keep", "30");

    expect(within(asked() as HTMLElement).getByText("7 downloads will be removed from history. The files stay. 3 more will be removed once Bitwire has confirmed this computer's clock, after about 20 minutes of running.")).toBeTruthy();
  });

  it("says none go now when only the clock's count is pending, and still asks", async () => {
    const session = await open("history-retention-clock");
    await pick(session, "Days…");

    await enter(session, "Days to keep", "400");

    expect(within(asked() as HTMLElement).getByText("No downloads are removed now. 3 will be removed once Bitwire has confirmed this computer's clock, after about 20 minutes of running. The files stay.")).toBeTruthy();
  });
});

describe("a refused Keep history value", () => {
  it.each([
    ["notACount", "Days to keep", "1.5", "Enter a whole number."],
    ["tooSmall", "Days to keep", "0", "Enter a number of days from 1 to 36,500."],
    ["tooLarge", "Days to keep", "36501", "Enter a number of days from 1 to 36,500."],
    ["tooLarge", "Downloads to keep", "1000001", "Enter a number of downloads from 1 to 1,000,000."],
    ["notARetention", "Days to keep", "soon", "Enter a number of days or downloads, or choose Forever."],
  ] as const)("shows what the engine's %s rule says, from its data", async (_rule, name, text, message) => {
    const session = await open("history-retention");
    await pick(session, name === "Days to keep" ? "Days…" : "Items…");

    await enter(session, name, text);

    expect(screen.getByText(message)).toBeTruthy();
    expect(asked()).toBeNull();
    expect(session.patch).not.toHaveBeenCalled();
    expect(await kept(session.engine)).toBe("forever");
    expect(field(name).value).toBe(text);
  });

  it("is shown for a value that would remove nothing too, when the engine refuses the change itself", async () => {
    const session = await open("history-retention");
    await pick(session, "Days…");
    vi.spyOn(session.engine, "historyCountExpired").mockResolvedValue({ count: 0 });

    await enter(session, "Days to keep", "0");

    expect(screen.getByText("Enter a number of days from 1 to 36,500.")).toBeTruthy();
    expect(await kept(session.engine)).toBe("forever");
  });
});

describe("the Keep history setting, fixed", () => {
  it("is disabled, with the variable named, when a variable fixes it", async () => {
    const { user } = await open("history-retention-variable");

    expect((trigger() as HTMLButtonElement).disabled).toBe(true);
    expect(field("Days to keep").disabled).toBe(true);
    expect(field("Days to keep").value).toBe("30");
    expect(screen.getByText("Set by the BITWIRE_HISTORY_RETENTION variable.")).toBeTruthy();
    await user.click(trigger());
    expect(screen.queryByRole("listbox")).toBeNull();
  });

  it("is disabled, with the policy's note, when the managed policy fixes it", async () => {
    const { patch } = await open("policy-locked");

    expect((trigger() as HTMLButtonElement).disabled).toBe(true);
    expect(field("Days to keep").disabled).toBe(true);
    expect(field("Days to keep").value).toBe("90");
    expect(screen.getAllByText("Set by your organization's policy.").length).toBeGreaterThan(0);
    expect(patch).not.toHaveBeenCalled();
  });
});

describe("Restore defaults in Downloads", () => {
  it("returns Keep history to Forever, asking nothing about the history", async () => {
    const session = await open("history-retention-stored");

    await session.user.click(screen.getByRole("button", { name: "Restore defaults" }));
    await session.user.click(screen.getByRole("button", { name: "Restore" }));
    await flush();

    expect(await kept(session.engine)).toBe("forever");
    expect(trigger().textContent).toContain("Forever");
    expect(screen.queryByRole("spinbutton")).toBeNull();
    expect(session.count).not.toHaveBeenCalled();
  });
});
