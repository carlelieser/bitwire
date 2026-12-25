import { describe, expect, it } from "vitest";

import { engineData } from "../engine/errors";
import type { CategorySetting } from "../engine/rpc.gen";
import { FakeEngine } from "./engine";
import { SCENARIOS } from "./scenario";

const NOW = 1_800_000_000;
const comics: CategorySetting = { id: "comics", name: "Comics", extensions: ["cbz"] };

function engine(): FakeEngine {
  return new FakeEngine(SCENARIOS.empty, NOW);
}

/** What the fake engine refused the patch with: the data the window reads and the message it does not. */
async function refusal(patch: Parameters<FakeEngine["settingsPatch"]>[0], from = engine()) {
  try {
    await from.settingsPatch(patch);
  } catch (error) {
    return { data: engineData(error), message: error instanceof Error ? error.message : "" };
  }
  return undefined;
}

describe("the fake engine's category lists", () => {
  it("keeps a person's category with its extensions as the engine does: without dots, in lower case, each once", async () => {
    const fake = engine();

    const view = await fake.settingsPatch({ "categories.user": [{ ...comics, name: "  Comics ", extensions: [".CBZ", "cbz", "CBR"] }] });

    expect(view["categories.user"]).toEqual([{ id: "comics", name: "Comics", extensions: ["cbz", "cbr"] }]);
  });

  it.each(["CON", "COM\u00b9", "CONOUT$.log", "MUSIC~1"])("refuses %j, which is not a folder's name, at its place in the list", async (name) => {
    const refused = await refusal({ "categories.user": [comics, { id: "device", name }] });

    expect(refused?.data).toMatchObject({ kind: "invalid_input", field: "categories.user", path: "categories.user[1].name" });
  });

  it("refuses an extension that is not one by its place, never quoting it", async () => {
    const refused = await refusal({ "categories.user": [{ ...comics, extensions: ["cbz", "S3NT 1NEL"] }] });

    expect(refused?.data).toMatchObject({ kind: "invalid_input", field: "categories.user", path: "categories.user[0].extensions" });
    expect(refused?.message).toBe("categories.user[0].extensions has entry 2, which is not a file extension");
  });

  it("refuses a name another category has, ignoring case, in its own list and across the two", async () => {
    const within = await refusal({ "categories.user": [comics, { id: "more", name: "COMICS" }] });
    const across = await refusal({ "categories.user": [{ id: "films", name: "video" }] });

    expect(within?.data).toMatchObject({ field: "categories.user", path: "categories.user[1].name" });
    expect(across?.data).toMatchObject({ field: "categories.user", path: "categories.user[0].name" });
  });

  it("refuses a built-in category renamed to a name the person's has, at the person's entry", async () => {
    const fake = engine();
    await fake.settingsPatch({ "categories.user": [comics] });
    const builtin = (await fake.settingsGet())["categories.builtin"].map((entry) => (entry.id === "audio" ? { ...entry, name: "Comics" } : entry));

    const refused = await refusal({ "categories.builtin": builtin }, fake);

    expect(refused?.data).toMatchObject({ field: "categories.user", path: "categories.user[0].name" });
  });

  it("refuses to reset the built-in list while a category of the person's has a default built-in name, and changes nothing", async () => {
    const fake = new FakeEngine(SCENARIOS["category-settings"], NOW);

    const refused = await fake.settingsReset({ keys: ["categories.builtin"] }).catch((error: unknown) => engineData(error));

    expect(refused).toMatchObject({ kind: "invalid_input", field: "categories.user", path: "categories.user[1].name" });
    expect((await fake.settingsGet())["categories.builtin"][2]?.name).toBe("Sounds");
  });

  it("resets both lists together, which leaves the person's list empty and so repeats no name", async () => {
    const fake = new FakeEngine(SCENARIOS["category-settings"], NOW);

    const view = await fake.settingsReset({ keys: ["categories.builtin", "categories.user"] });

    expect(view["categories.builtin"][2]?.name).toBe("Audio");
    expect(view["categories.user"]).toEqual([]);
  });

  it("refuses a folder that is not a full path, is missing, or is read-only", async () => {
    const relative = await refusal({ "categories.user": [{ ...comics, folder: "Media" }] });
    const missing = await refusal({ "categories.user": [{ ...comics, folder: "/Media/missing" }] });
    const readOnly = await refusal({ "categories.user": [{ ...comics, folder: "/Media/read-only" }] });

    for (const refused of [relative, missing, readOnly]) {
      expect(refused?.data).toMatchObject({ field: "categories.user", path: "categories.user[0].folder" });
    }
  });

  it("refuses a built-in id in the person's list, more than 64 of the person's, and a built-in list that leaves one out", async () => {
    const builtinId = await refusal({ "categories.user": [{ id: "audio", name: "Sound" }] });
    const many = await refusal({ "categories.user": Array.from({ length: 65 }, (_, count) => ({ id: `c${count}`, name: `Category ${count}` })) });
    const leftOut = await refusal({ "categories.builtin": (await engine().settingsGet())["categories.builtin"].slice(1) });

    expect(builtinId?.data).toMatchObject({ field: "categories.user", path: "categories.user[0].id" });
    expect(many?.data).toMatchObject({ field: "categories.user", path: "categories.user" });
    expect(leftOut?.data).toMatchObject({ field: "categories.builtin", path: "categories.builtin" });
  });

  it("refuses a change to a list the policy locks, with the locked layer", async () => {
    const fake = new FakeEngine(SCENARIOS["category-settings-locked"], NOW);

    const refused = await refusal({ "categories.user": [] }, fake);

    expect(refused?.data).toMatchObject({ kind: "invalid_input", locked: { key: "categories.user", layer: "policy" } });
  });
});
