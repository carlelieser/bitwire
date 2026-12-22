import { render, screen } from "@solidjs/testing-library";
import { describe, expect, it } from "vitest";

import { person, settle } from "../testing/user";
import type { QueueView } from "../engine/rpc.gen";
import { QueueSheet } from "./QueueSheet";

const QUEUE: QueueView = { id: "q1", name: "Work", isDefault: false, isPaused: false, maxActive: 2 };
const FIELDS = ["Name", "Downloads at once", "Folder", "Choose…", "Cancel", "Save"];

function open() {
  const user = person();
  render(() => <QueueSheet queue={QUEUE} queues={[QUEUE]} save={() => Promise.reject(new Error("unused"))} chooseFolder={() => Promise.resolve(null)} onClose={() => undefined} />);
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
