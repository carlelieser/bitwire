// A plugin's folder field when the picker gives a path that isn't valid
// text: said under the field, the typed value kept (#617, P-146).

import { screen } from "@solidjs/testing-library";
import { expect, it } from "vitest";

import { described, open } from "../testing/pluginFormSheet";
import { person, settleReads } from "../testing/user";

const SAID = "This folder's name, or the name of a folder above it, has characters Bitwire can't read. Choose another folder, or rename it.";
const FORM = { title: "Connect", submit: "Connect", fields: [{ id: "folder", type: "path", label: "Folder" }] };

it("says so under the field, keeps the folder typed before, and clears the words when the person types again", async () => {
  open(FORM, "ntfy", async () => ({ kind: "not_unicode" }));
  const user = person();
  const folder = screen.getByRole("textbox", { name: "Folder" }) as HTMLInputElement;
  await user.type(folder, "/Users/ada/Films");

  await user.click(screen.getByRole("button", { name: "Choose a folder for Folder" }));
  await settleReads();

  expect(described(folder)).toContain(SAID);
  expect(folder.getAttribute("aria-invalid")).toBe("true");
  expect(folder.value).toBe("/Users/ada/Films");

  await user.type(folder, "/x");
  expect(screen.queryByText(SAID)).toBeNull();
});
