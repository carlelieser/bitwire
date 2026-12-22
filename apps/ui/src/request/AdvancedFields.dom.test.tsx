import { render, screen, within } from "@solidjs/testing-library";
import { createSignal } from "solid-js";
import { describe, expect, it } from "vitest";

import { person, settle } from "../testing/user";
import { AdvancedFields } from "./AdvancedFields";
import { draftOf, type RequestDraft, savedOf } from "./model";

const SAVED = savedOf(undefined, { headerNames: ["Authorization", "X-Api-Key"], cookies: { count: 1, names: ["session"] } });

function open() {
  const user = person();
  const [draft, setDraft] = createSignal<RequestDraft>(draftOf(SAVED));
  render(() => <AdvancedFields draft={draft()} saved={SAVED} refusals={{}} onChange={(change) => setDraft({ ...draft(), ...change })} onEdit={() => undefined} />);
  return { user, draft };
}

const group = (label: string) => screen.getByRole("group", { name: label });
const button = (label: string, name: string) => within(group(label)).getByRole("button", { name });

describe("saved headers and cookies", () => {
  it("shows names and counts, never a value, with Replace… and Remove", () => {
    open();

    expect(screen.getByText("2 headers saved: Authorization, X-Api-Key. Values are not shown.")).toBeTruthy();
    expect(screen.getByText("1 cookie saved: session. Its value is not shown.")).toBeTruthy();
    expect(button("Headers", "Replace…")).toBeTruthy();
    expect(button("Cookies", "Remove")).toBeTruthy();
  });

  it("Replace… opens empty fields and moves focus into them, and Keep saved gives focus back to Replace…", async () => {
    const { user, draft } = open();
    button("Headers", "Replace…").focus();

    await user.keyboard("{Enter}");
    settle();
    expect(draft().headers.kind).toBe("set");
    expect(document.activeElement).toBe(within(group("Headers")).getByLabelText("Header 1 name"));

    button("Headers", "Keep saved").focus();
    await user.keyboard("{Enter}");
    settle();
    expect(draft().headers.kind).toBe("keep");
    expect(document.activeElement).toBe(button("Headers", "Replace…"));
  });

  it("Remove says what will happen and moves focus to Keep, which undoes it", async () => {
    const { user, draft } = open();
    button("Cookies", "Remove").focus();

    await user.keyboard("{Enter}");
    settle();
    expect(draft().cookies.kind).toBe("clear");
    expect(screen.getByText("Cookies will be removed when you save.")).toBeTruthy();
    expect(document.activeElement).toBe(button("Cookies", "Keep"));

    await user.keyboard("{Enter}");
    settle();
    expect(draft().cookies.kind).toBe("keep");
    expect(document.activeElement).toBe(button("Cookies", "Replace…"));
  });
});
