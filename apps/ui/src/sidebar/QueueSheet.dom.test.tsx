import { render, screen } from "@solidjs/testing-library";
import { describe, expect, it } from "vitest";

import { EngineError } from "../engine/errors";
import type { ErrorData, QueueView } from "../engine/rpc.gen";
import { describedBy } from "../testing/described";
import { person, settle } from "../testing/user";
import type { QueueDraft } from "./queueForm";
import { QueueSheet } from "./QueueSheet";

const QUEUE: QueueView = { id: "q1", name: "Work", isDefault: false, isPaused: false, maxActive: 2 };
const FIELDS = ["Name", "Downloads at once", "Folder", "Choose…", "Speed limit", "Cancel", "Save"];

function open(save: (queue: QueueView | undefined, draft: QueueDraft) => Promise<QueueView> = () => Promise.reject(new Error("unused"))) {
  const user = person();
  render(() => <QueueSheet queue={QUEUE} queues={[QUEUE]} save={save} chooseFolder={() => Promise.resolve(null)} onClose={() => undefined} />);
  // The sheet moves focus to its marked field on the next task.
  settle();
  return user;
}

const focusedName = () => {
  const element = document.activeElement;
  return element?.getAttribute("aria-label") || element?.textContent || document.querySelector(`label[for="${element?.id}"]`)?.textContent || "";
};

describe("queue sheet focus order", () => {
  it("opens on the name field", () => {
    open();
    expect(screen.getByLabelText("Name")).toBe(document.activeElement);
  });

  it("moves through the fields in order with Tab, then wraps to the first", async () => {
    const user = open();
    const visited: string[] = [focusedName()];
    for (let press = 0; press < FIELDS.length; press += 1) {
      await user.tab();
      visited.push(focusedName());
    }
    expect(visited).toEqual([...FIELDS, "Name"]);
  });

  it("moves backwards with Shift+Tab, wrapping to the last", async () => {
    const user = open();
    await user.tab({ shift: true });
    expect(focusedName()).toBe("Save");
  });
});

const OUT_OF_RANGE = { name: "outOfRange", min: 1_000, max: 100_000_000_000 } as const;
const saveButton = () => screen.getByRole("button", { name: "Save" });

function refuse(data: ErrorData, message = "the engine's own words") {
  return () => Promise.reject(new EngineError({ code: 1104, message, data }));
}

async function switchOn(user: ReturnType<typeof person>) {
  for (let stop = 0; stop < 4; stop += 1) {
    await user.tab();
  }
  expect(document.activeElement).toBe(screen.getByRole("switch", { name: "Speed limit" }));
  await user.keyboard(" ");
}

describe("queue sheet speed limit", () => {
  it("starts off with the number and unit out of the tab order, and 'No limit' under the field", () => {
    open();
    expect((screen.getByRole("switch", { name: "Speed limit" }) as HTMLInputElement).checked).toBe(false);
    expect((screen.getByLabelText("Speed limit, amount") as HTMLInputElement).disabled).toBe(true);
    expect(screen.getByText("No limit")).toBeTruthy();
  });

  it("is switched on by keyboard, which adds the number and unit to the tab order", async () => {
    const user = open();
    await switchOn(user);

    expect((screen.getByRole("switch", { name: "Speed limit" }) as HTMLInputElement).checked).toBe(true);
    expect((screen.getByLabelText("Speed limit, amount") as HTMLInputElement).value).toBe("1");
    await user.tab();
    expect(document.activeElement).toBe(screen.getByLabelText("Speed limit, amount"));
    await user.tab();
    expect(document.activeElement).toBe(screen.getByLabelText("Speed limit, unit"));
  });

  it("is switched off again by keyboard", async () => {
    const user = open();
    await switchOn(user);
    await user.keyboard(" ");

    expect((screen.getByRole("switch", { name: "Speed limit" }) as HTMLInputElement).checked).toBe(false);
    expect((screen.getByLabelText("Speed limit, amount") as HTMLInputElement).disabled).toBe(true);
  });

  it("saves the number and unit typed, in bytes per second", async () => {
    const saved: QueueDraft[] = [];
    const user = open((_queue, draft) => (saved.push(draft), Promise.resolve(QUEUE)));
    await switchOn(user);
    await user.tab();
    await user.keyboard("{Control>}a{/Control}500");
    await user.tab();
    await user.keyboard("{Enter}");
    await user.keyboard("{ArrowUp}{Enter}");
    await user.click(saveButton());

    expect(saved[0]?.limit).toEqual({ isOn: true, amount: "500", unit: "KB" });
  });

  it("holds Save back, and says why under the field, while the number is not a speed", async () => {
    const user = open();
    await switchOn(user);
    await user.tab();
    await user.keyboard("{Control>}a{/Control}abc");

    expect(screen.getByText("Enter a speed such as 5 or 500k.")).toBeTruthy();
    expect(screen.getByLabelText("Speed limit, amount").getAttribute("aria-invalid")).toBe("true");
    expect((saveButton() as HTMLButtonElement).disabled).toBe(true);
  });

  it("holds Save back for a number out of range", async () => {
    const user = open();
    await switchOn(user);
    await user.tab();
    await user.keyboard("{Control>}a{/Control}100001");

    expect(screen.getByText("Enter a speed from 1 KB/s to 100 GB/s.")).toBeTruthy();
    expect((saveButton() as HTMLButtonElement).disabled).toBe(true);
  });

  it("shows the refusal of the limit under the field, in the window's words", async () => {
    const user = open(refuse({ kind: "invalid_input", field: "downloadLimit", rule: OUT_OF_RANGE }));
    await switchOn(user);
    await user.click(saveButton());

    expect(screen.getByText("Enter a speed from 1 KB/s to 100 GB/s.")).toBeTruthy();
    expect(screen.queryByText(/the engine's own words/)).toBeNull();
    expect(screen.getByRole("alert").id).toBe("queue-limit-message");
    expect(screen.getByRole("group", { name: "Speed limit" }).getAttribute("aria-describedby")).toBe("queue-limit-message");
    expect(screen.getByLabelText("Speed limit, amount").getAttribute("aria-invalid")).toBe("true");
  });

  it("clears the refusal when the limit changes", async () => {
    const user = open(refuse({ kind: "invalid_input", field: "downloadLimit", rule: { name: "notARate" } }));
    await switchOn(user);
    await user.click(saveButton());
    expect(screen.getByText("Enter a speed such as 5 or 500k.")).toBeTruthy();

    await user.click(screen.getByRole("switch", { name: "Speed limit" }));
    expect(screen.queryByText("Enter a speed such as 5 or 500k.")).toBeNull();
  });

  it("shows a refused limit that is not the queue's in the sheet's alert, in the window's words", async () => {
    const user = open(refuse({ kind: "invalid_input", field: "limits.download", rule: OUT_OF_RANGE }));
    await switchOn(user);
    await user.click(saveButton());

    expect(screen.getByRole("alert").textContent).toContain("Enter a speed from 1 KB/s to 100 GB/s.");
    expect(screen.getByLabelText("Speed limit, amount").getAttribute("aria-invalid")).toBe("false");
  });
});

describe("queue sheet folder picker giving a folder whose path isn't valid text (#617, P-146)", () => {
  const SAID = "This folder's name, or the name of a folder above it, has characters Bitwire can't read. Choose another folder, or rename it.";

  it("says so under the Folder field, keeps the folder typed before, and keeps the sheet open until the field changes", async () => {
    const user = person();
    const closed: true[] = [];
    render(() => <QueueSheet queue={QUEUE} queues={[QUEUE]} save={() => Promise.resolve(QUEUE)} chooseFolder={async () => ({ kind: "not_unicode" })} onClose={() => closed.push(true)} />);
    settle();
    const folder = screen.getByLabelText("Folder") as HTMLInputElement;
    await user.type(folder, "/Users/ada/Work");

    await user.click(screen.getByRole("button", { name: "Choose…" }));
    settle();

    expect(describedBy(folder)).toContain(SAID);
    expect(folder.getAttribute("aria-invalid")).toBe("true");
    expect(folder.value).toBe("/Users/ada/Work");
    expect(closed).toEqual([]);

    await user.type(folder, "/x");
    expect(screen.queryByText(SAID)).toBeNull();
  });
});
