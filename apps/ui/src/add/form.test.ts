import { createRoot } from "solid-js";
import { describe, expect, it } from "vitest";

import { EngineApi } from "../engine/rpc.gen";
import { createAddForm } from "./form";

function openForm() {
  const api = new EngineApi({ call: () => Promise.reject(new Error("unexpected call")) });
  return createRoot(() => createAddForm(api, "", () => undefined));
}

describe("chooseFolder", () => {
  it("puts the picked folder in the field, starting from the current one", async () => {
    const form = openForm();
    form.setFolder("/Users/me/Downloads");
    const asked: string[] = [];

    await form.chooseFolder(async (current) => {
      asked.push(current);
      return "/Users/me/Movies";
    });

    expect(asked).toEqual(["/Users/me/Downloads"]);
    expect(form.folder()).toBe("/Users/me/Movies");
  });

  it("leaves the field unchanged when the pick is cancelled", async () => {
    const form = openForm();
    form.setFolder("/Users/me/Downloads");

    await form.chooseFolder(async () => null);

    expect(form.folder()).toBe("/Users/me/Downloads");
  });

  it("shows a failed pick under the folder and leaves the folder and the submit failure unchanged", async () => {
    const form = openForm();
    form.setFolder("/Users/me/Downloads");

    await form.chooseFolder(() => Promise.reject(new Error("dialog unavailable")));

    expect(form.folderFailure()).toBe("Bitwire couldn't open the folder picker: dialog unavailable");
    expect(form.folder()).toBe("/Users/me/Downloads");
    expect(form.failure()).toBeNull();
  });

  it("clears a picker failure once a later pick succeeds", async () => {
    const form = openForm();
    await form.chooseFolder(() => Promise.reject(new Error("dialog unavailable")));

    await form.chooseFolder(async () => "/Users/me/Movies");

    expect(form.folderFailure()).toBeUndefined();
    expect(form.folder()).toBe("/Users/me/Movies");
  });

  it("clears a picker failure when the user edits the folder", async () => {
    const form = openForm();
    await form.chooseFolder(() => Promise.reject(new Error("dialog unavailable")));

    form.setFolder("/Users/me/Movies");

    expect(form.folderFailure()).toBeUndefined();
  });
});

describe("append", () => {
  function probingForm(initial: string) {
    const probed: string[] = [];
    const api = new EngineApi({ call: (_method: string, params?: unknown) => (probed.push((params as { input: string }).input), new Promise(() => undefined)) });
    return { probed, form: createRoot(() => createAddForm(api, initial, () => undefined)) };
  }

  it("adds lines to the typed text, probing only the new ones", () => {
    const { form, probed } = probingForm("https://a.example/one.iso");

    form.append("https://a.example/two.iso\nhttps://a.example/one.iso");

    expect(form.entries().map((entry) => entry.input)).toEqual(["https://a.example/one.iso", "https://a.example/two.iso"]);
    expect(probed).toEqual(["https://a.example/one.iso", "https://a.example/two.iso"]);
  });

  it("starts the list when nothing was typed", () => {
    const { form } = probingForm("");

    form.append("https://a.example/one.iso");

    expect(form.text()).toBe("\nhttps://a.example/one.iso");
    expect(form.entries()).toHaveLength(1);
  });
});
