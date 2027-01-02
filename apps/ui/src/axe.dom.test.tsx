import { render } from "@solidjs/testing-library";
import { describe, it, vi } from "vitest";

import { AddWindow } from "./add/AddWindow";
import { ConfirmDialog } from "./components/ConfirmDialog";
import { Sheet } from "./components/Sheet";
import { LimitWindow } from "./limits/LimitWindow";
import { FakeEngine } from "./preview/engine";
import { SCENARIOS } from "./preview/scenario";
import { createFakeShell } from "./preview/shell";
import { FakeTransport } from "./preview/transport";
import { SettingsWindow } from "./settings/SettingsWindow";
import { createClientSettingsFor } from "./settings/apply";
import { expectNoAxeViolations } from "./testing/axe";
import { mountMainWindow } from "./testing/mainWindow";
import { settleReads } from "./testing/user";

const CHANNEL = { postMessage: () => undefined, addEventListener: () => undefined, removeEventListener: () => undefined };

/** jsdom has no layout, so nothing resizes. */
class StillObserver {
  observe(): void {}
  unobserve(): void {}
  disconnect(): void {}
}

function fakeShell(addText = "") {
  const scenario = SCENARIOS["request-options"];
  return createFakeShell({ desktop: scenario.desktop, leftOver: null, channel: CHANNEL, addText, updateResult: scenario.updateResult, openSettings: () => undefined }, []).shell;
}

async function mountAddWindow() {
  const engine = new FakeEngine(SCENARIOS["request-options"], 1_800_000_000);
  const transport = new FakeTransport(engine, SCENARIOS["request-options"].connection);
  render(() => <AddWindow transport={transport} shell={fakeShell("https://files.example/new.iso")} />);
  await settleReads();
}

async function mountLimitWindow() {
  vi.stubGlobal("ResizeObserver", StillObserver);
  const scenario = SCENARIOS["limit-custom"];
  const transport = new FakeTransport(new FakeEngine(scenario, 1_800_000_000), scenario.connection);
  render(() => <LimitWindow transport={transport} shell={fakeShell()} />);
  await settleReads();
}

async function mountSettingsWindow() {
  vi.stubGlobal("ResizeObserver", StillObserver);
  localStorage.clear();
  const scenario = { ...SCENARIOS.all, connection: { kind: "up" } as const };
  const transport = new FakeTransport(new FakeEngine(scenario, 1_800_000_000), scenario.connection);
  const shell = fakeShell();
  const client = createClientSettingsFor(shell);
  render(() => <SettingsWindow transport={transport} shell={shell} client={client} />);
  await settleReads();
}

describe("axe checks over the windows", () => {
  it("passes on the main window with downloads", async () => {
    await mountMainWindow();
    await expectNoAxeViolations();
  });

  it("passes on the main window with no downloads", async () => {
    await mountMainWindow(SCENARIOS.empty);
    await expectNoAxeViolations();
  });

  it("passes on the welcome flow", async () => {
    await mountMainWindow(SCENARIOS.welcome);
    await expectNoAxeViolations();
  });

  it("passes on the start-failed screen", async () => {
    await mountMainWindow(SCENARIOS["start-failed"]);
    await expectNoAxeViolations();
  });

  it("passes on the main window with integrity and category views", async () => {
    await mountMainWindow(SCENARIOS.integrity);
    await expectNoAxeViolations();
  });

  it("passes on the add window", async () => {
    await mountAddWindow();
    await expectNoAxeViolations();
  });

  it("passes on the custom speed-limit window", async () => {
    await mountLimitWindow();
    await expectNoAxeViolations();
  });

  it("passes on the settings window", async () => {
    await mountSettingsWindow();
    await expectNoAxeViolations();
  });
});

describe("axe checks over dialogs", () => {
  it("passes on a sheet", async () => {
    render(() => (
      <Sheet title="Example" isOpen={true} onClose={() => undefined} footer={<button type="button">Cancel</button>}>
        <p>Sheet body.</p>
      </Sheet>
    ));
    await expectNoAxeViolations();
  });

  it("passes on a confirmation dialog", async () => {
    render(() => <ConfirmDialog title="Remove Fonts?" body="Two downloads." keep="Keep" confirm="Remove" onClose={() => undefined} onConfirm={() => undefined} />);
    await expectNoAxeViolations();
  });

  it("passes on a confirmation dialog with a required check", async () => {
    render(() => (
      <ConfirmDialog
        title="Remove Fonts?"
        body="Two downloads."
        keep="Keep"
        confirm="Remove"
        checks={[{ id: "understand", label: "I understand", isOn: false }]}
        requires="understand"
        onClose={() => undefined}
        onConfirm={() => undefined}
      />
    ));
    await expectNoAxeViolations();
  });
});
