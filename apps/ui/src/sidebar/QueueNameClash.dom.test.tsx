import { render, screen } from "@solidjs/testing-library";
import { describe, expect, it } from "vitest";

import type { QueueView } from "../engine/rpc.gen";
import { person, settle } from "../testing/user";
import { QueueSheet } from "./QueueSheet";

const queue = (id: string, name: string): QueueView => ({ id, name, isDefault: id === "d", isPaused: false, maxActive: 2 });
const DEFAULT = queue("d", "Default");
const NIGHTLY = queue("n", "Nightly");

function open(queues: readonly QueueView[], editing?: QueueView) {
  const user = person();
  render(() => <QueueSheet queue={editing} queues={queues} save={() => Promise.reject(new Error("unused"))} chooseFolder={() => Promise.resolve(null)} onClose={() => undefined} />);
  settle();
  return user;
}

const saveButton = () => screen.getByRole("button", { name: "Save" }) as HTMLButtonElement;
const refusal = () => screen.getByRole("alert");

describe("queue sheet: a name another queue has", () => {
  it("names the existing queue as the sidebar shows it when a new queue's name differs only by case, and leaves Save off", async () => {
    const user = open([DEFAULT]);
    await user.type(screen.getByLabelText("Name"), "default");

    expect(refusal().textContent).toBe("A queue named Default already exists.");
    expect(saveButton().disabled).toBe(true);
  });

  it("names the existing queue when a rename differs only by case", async () => {
    const user = open([DEFAULT, NIGHTLY, queue("w", "Work")], queue("w", "Work"));
    await user.clear(screen.getByLabelText("Name"));
    await user.type(screen.getByLabelText("Name"), "NIGHTLY");

    expect(refusal().textContent).toBe("A queue named Nightly already exists.");
    expect(saveButton().disabled).toBe(true);
  });

  it("says the same words for an exact-case clash", async () => {
    const user = open([DEFAULT]);
    await user.type(screen.getByLabelText("Name"), "Default");

    expect(refusal().textContent).toBe("A queue named Default already exists.");
  });

  it("sets the existing name's direction marks in their own run, as other names are", async () => {
    const hostile = "\u202Eevil\u202C queue";
    const user = open([queue("h", hostile)]);
    await user.type(screen.getByLabelText("Name"), "\u202Eevil\u202C QUEUE");

    const run = refusal().querySelector("bdi");
    expect(run?.textContent).toBe(hostile);
  });
});
