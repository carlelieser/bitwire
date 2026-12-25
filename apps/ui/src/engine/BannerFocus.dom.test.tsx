// Where the focus goes when the connection banner goes (DESIGN, "Focus"; P-142).

import { render, screen } from "@solidjs/testing-library";
import { createSignal, Show } from "solid-js";
import { describe, expect, it, vi } from "vitest";

import { SCENARIOS } from "../preview/scenario";
import { useBrowserFocus } from "../testing/browserFocus";
import { mountMainWindow, redrawn } from "../testing/mainWindow";
import { person, settleReads } from "../testing/user";
import type { Connection } from "./connection";
import { ConnectionBanner } from "./ConnectionBanner";

useBrowserFocus();

const CONNECTED = { kind: "connected", info: { engine: "test", apiVersion: 1, dataDir: "/data", methods: [] } } as unknown as Connection;
const STOPPED: Connection = { kind: "stopped" };

const restartButton = () => screen.getByRole("button", { name: "Restart engine" });
const elsewhere = () => screen.getByRole("textbox", { name: "Elsewhere" });
const row = () => document.getElementById("row");
const isOnPage = () => document.activeElement === document.body || document.activeElement === null;

/** From the element before the banner, Shift+Tab reaches Restart engine, and Enter presses it. */
async function pressRestartFromKeyboard(): Promise<void> {
  await person().tab({ shift: true });
  expect(document.activeElement).toBe(restartButton());
  await person().keyboard("{Enter}");
  await settleReads();
}

/** A window whose engine comes back when Restart engine is pressed. */
function openWindow() {
  const [connection, setConnection] = createSignal<Connection>(CONNECTED);
  const [hasRow, setHasRow] = createSignal(true);
  const [isRowDisabled, setIsRowDisabled] = createSignal(false);
  render(() => (
    <main id="main" tabindex="-1">
      <ConnectionBanner connection={connection()} onRestart={() => setConnection(CONNECTED)} mainRegion={() => document.getElementById("main")} />
      <Show when={hasRow()}>
        <button type="button" id="row" disabled={isRowDisabled()}>
          A row
        </button>
      </Show>
      <input aria-label="Elsewhere" />
    </main>
  ));
  return { stop: () => setConnection(STOPPED), restore: () => setConnection(CONNECTED), removeRow: () => setHasRow(false), disableRow: () => setIsRowDisabled(true) };
}

describe("focus when the connection banner goes", () => {
  it("returns to the element that had it before the banner appeared", async () => {
    const window = openWindow();
    row()?.focus();
    window.stop();

    await pressRestartFromKeyboard();

    expect(document.activeElement).toBe(row());
  });

  it("returns to the last element the person tabbed to outside the banner, the one before Restart (P-145)", async () => {
    const window = openWindow();
    elsewhere().focus();
    window.stop();

    await person().tab({ shift: true });
    expect(document.activeElement).toBe(row());
    await pressRestartFromKeyboard();

    expect(document.activeElement).toBe(row());
  });

  it("returns to the element the person clicked while the banner showed (P-145)", async () => {
    const window = openWindow();
    row()?.focus();
    window.stop();
    await person().click(elsewhere());

    restartButton().focus();
    await person().keyboard("{Enter}");
    await settleReads();

    expect(document.activeElement).toBe(elsewhere());
  });

  it("goes to the window's main region when the element before is gone", async () => {
    const window = openWindow();
    row()?.focus();
    window.stop();
    await person().tab({ shift: true });
    window.removeRow();

    await person().keyboard("{Enter}");
    await settleReads();

    expect(document.activeElement).toBe(document.getElementById("main"));
  });

  it("goes to the window's main region when the element before can't take focus", async () => {
    const window = openWindow();
    row()?.focus();
    window.stop();
    await person().tab({ shift: true });
    window.disableRow();

    await person().keyboard("{Enter}");
    await settleReads();

    expect(document.activeElement).toBe(document.getElementById("main"));
  });

  it("does not move the focus when the banner goes while it is elsewhere", async () => {
    const window = openWindow();
    row()?.focus();
    window.stop();
    elsewhere().focus();

    window.restore();
    await settleReads();

    expect(document.activeElement).toBe(elsewhere());
  });

  it("is never on the page when nothing had the focus before the banner", async () => {
    const window = openWindow();
    window.stop();
    restartButton().focus();

    await person().keyboard("{Enter}");
    await settleReads();

    expect(isOnPage()).toBe(false);
  });
});

/** The main window whose engine goes away before its list is read; the list is read only when `drawList` is called, so Restart engine brings the engine back with no list drawn yet. */
async function openWithListToRead() {
  let release = () => {};
  const gate = new Promise<void>((resolve) => (release = resolve));
  const { showView } = await mountMainWindow({ ...SCENARIOS.all, connection: { kind: "drops", afterMs: 3_000 } }, (engine) => {
    const read = engine.jobList;
    engine.jobList = async (params) => (await gate, read(params));
  });
  expect(document.querySelector(".job-grid")).toBeNull();
  await vi.advanceTimersByTimeAsync(3_100);
  return {
    showView,
    restart: async () => {
      restartButton().focus();
      await person().keyboard("{Enter}");
      await settleReads();
    },
    drawList: async () => {
      release();
      await settleReads();
      await redrawn();
    },
  };
}

describe("focus when the banner goes in the real windows", () => {
  it("goes back to the list it was on in the main window, which the reconnect does not build again (#441)", async () => {
    await mountMainWindow({ ...SCENARIOS.all, connection: { kind: "drops", afterMs: 3_000 } });
    const list = document.querySelector(".job-grid") as HTMLElement;
    list.focus();
    await vi.advanceTimersByTimeAsync(3_100);
    restartButton().focus();

    await person().keyboard("{Enter}");
    await settleReads();

    expect(screen.queryByRole("button", { name: "Restart engine" })).toBeNull();
    expect(document.activeElement).toBe(list);
  });

  it("moves once to the list when it draws after a restart, if the focus is still on the main region (P-145)", async () => {
    const window = await openWithListToRead();
    await window.restart();
    expect(document.activeElement).toBe(document.querySelector("main.content"));

    await window.drawList();

    const list = document.querySelector(".job-grid");
    expect(list).not.toBeNull();
    expect(document.activeElement).toBe(list);
    screen.getByRole("searchbox").focus();
    await redrawn();
    expect(document.activeElement).toBe(screen.getByRole("searchbox"));
  });

  it("never moves the focus when the list draws again later (P-158)", async () => {
    const window = await openWithListToRead();
    await window.restart();
    await window.drawList();
    expect(document.activeElement).toBe(document.querySelector(".job-grid"));
    const content = document.querySelector("main.content") as HTMLElement;
    window.showView("category:audio");
    await redrawn();
    expect(document.querySelector(".job-grid")).toBeNull();
    content.focus();

    window.showView("all");
    await redrawn();

    expect(document.querySelector(".job-grid")).not.toBeNull();
    expect(document.activeElement).toBe(content);
  });

  it("leaves the focus where the person put it before the list drew (P-145)", async () => {
    const window = await openWithListToRead();
    await window.restart();
    const search = screen.getByRole("searchbox");
    search.focus();

    await window.drawList();

    expect(document.querySelector(".job-grid")).not.toBeNull();
    expect(document.activeElement).toBe(search);
  });

  it("goes to the current step's heading in the welcome flow when the element before can't take focus", async () => {
    await mountMainWindow({ ...SCENARIOS.welcome, connection: { kind: "drops", afterMs: 3_000 } });
    const skip = screen.getByRole("button", { name: "Skip setup" }) as HTMLButtonElement;
    skip.focus();
    await vi.advanceTimersByTimeAsync(3_100);
    restartButton().focus();
    skip.disabled = true;

    await person().keyboard("{Enter}");
    await settleReads();

    const heading = screen.getByRole("heading", { level: 1 });
    expect(document.activeElement).toBe(heading);
    expect(heading.getAttribute("tabindex")).toBe("-1");
  });
});
