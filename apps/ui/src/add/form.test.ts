import { createRoot } from "solid-js";
import { describe, expect, it } from "vitest";

import { EngineApi } from "../engine/rpc.gen";
import { createAddForm } from "./form";

function openForm() {
  const api = new EngineApi({ call: () => Promise.reject(new Error("unexpected call")) });
  return createRoot(() => createAddForm(api, "", { findJob: () => undefined }));
}

/** Rows stay checked while their probe is out, so a probe that never answers leaves them ready to add. */
function formWith(...inputs: string[]) {
  const api = new EngineApi({ call: () => new Promise(() => undefined) });
  return createRoot(() => createAddForm(api, inputs.join("\n"), { findJob: () => undefined }));
}

describe("checksum", () => {
  const URL_A = "https://a.example/a.iso";
  const URL_B = "https://a.example/b.iso";

  it("blocks adding while a row to add has a checksum nothing recognizes", () => {
    const form = formWith(URL_A);

    form.setChecksum(URL_A, "abc");
    expect(form.canSubmit()).toBe(false);

    form.setChecksum(URL_A, "a".repeat(64));
    expect(form.canSubmit()).toBe(true);
  });

  it("does not hold back the others for a bad checksum on a row left out", () => {
    const form = formWith(URL_A, URL_B);

    form.setChecksum(URL_B, "abc");
    expect(form.canSubmit()).toBe(false);

    form.toggle(URL_B);
    expect(form.canSubmit()).toBe(true);
  });

  it("keeps each row's name and checksum apart", () => {
    const form = formWith(URL_A, URL_B);

    form.setName(URL_A, "one.iso");
    form.setChecksum(URL_B, "a".repeat(32));

    expect(form.entries().map((entry) => [entry.name, entry.checksum])).toEqual([["one.iso", undefined], [undefined, "a".repeat(32)]]);
  });

  it("looks at the only row, and at a chosen row among several", () => {
    expect(formWith(URL_A).selected()?.input).toBe(URL_A);

    const form = formWith(URL_A, URL_B);
    expect(form.selected()).toBeUndefined();

    form.select(URL_B);
    expect(form.selected()?.input).toBe(URL_B);
  });
});

describe("published checksum", () => {
  const URL_A = "https://a.example/a.iso";
  const PUBLISHED = { checksum: `sha256:${"c".repeat(64)}`, url: "https://a.example/a.iso.sha256" };

  it("fills the field with the checksum the probe found, and with nothing when there is none", async () => {
    const api = new EngineApi({ call: () => Promise.resolve({ hasRanges: true, publishedChecksum: PUBLISHED }) });
    const form = createRoot(() => createAddForm(api, URL_A, { findJob: () => undefined }));
    const bare = formWith(URL_A);
    await Promise.resolve();

    form.usePublished(URL_A);
    bare.usePublished(URL_A);

    expect(form.entries()[0]?.checksum).toBe(PUBLISHED.checksum);
    expect(bare.entries()[0]?.checksum).toBeUndefined();
  });
});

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
    return { probed, form: createRoot(() => createAddForm(api, initial, { findJob: () => undefined })) };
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
