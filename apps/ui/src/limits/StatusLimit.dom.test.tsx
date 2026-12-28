import { render, screen } from "@solidjs/testing-library";
import { describe, expect, it } from "vitest";

import { toasts } from "../components";
import { EngineError } from "../engine/errors";
import { plain } from "../i18n";
import { person, settle } from "../testing/user";
import type { SpeedLimit } from "./speedLimit";
import { StatusLimit } from "./StatusLimit";

const MB = 1_000_000;

function setup(set: SpeedLimit["set"] = () => Promise.resolve()) {
  const asked: (number | null)[] = [];
  const limit: SpeedLimit = {
    current: () => 5 * MB,
    presets: () => [MB, 5 * MB, 10 * MB],
    set: (rate) => (asked.push(rate), set(rate)),
  };
  const user = person();
  render(() => <StatusLimit limit={limit} isDimmed={false} />);
  return { user, asked, trigger: screen.getByRole("button", { name: "Speed limit: 5 MB/s" }) };
}

const focusedLabel = () => document.activeElement?.textContent ?? "";

async function open(user: ReturnType<typeof person>, trigger: HTMLElement) {
  trigger.focus();
  await user.keyboard("{Enter}");
  settle();
}

describe("status bar speed limit popover", () => {
  it("opens from the keyboard and moves between the choices with the arrow keys", async () => {
    const { user, trigger } = setup();
    await open(user, trigger);
    const radios = screen.getAllByRole("radio");
    radios[0]?.focus();

    const seen: string[] = [focusedLabel()];
    for (const key of ["{ArrowDown}", "{ArrowDown}", "{ArrowDown}", "{ArrowDown}", "{ArrowUp}"]) {
      await user.keyboard(key);
      seen.push(focusedLabel());
    }

    expect(radios.map((radio) => radio.getAttribute("aria-checked"))).toEqual(["false", "false", "true", "false"]);
    expect(seen).toEqual(["Unlimited", "1 MB/s", "5 MB/s", "10 MB/s", "Unlimited", "10 MB/s"]);
  });

  it("applies the focused choice with Enter, closes, and gives focus back", async () => {
    const { user, asked, trigger } = setup();
    await open(user, trigger);
    screen.getByRole("radio", { name: "10 MB/s" }).focus();

    await user.keyboard("{Enter}");
    settle();

    expect(asked).toEqual([10 * MB]);
    expect(screen.queryByRole("radio")).toBeNull();
    expect(document.activeElement).toBe(trigger);
  });

  it("closes on Esc without asking for anything, and gives focus back", async () => {
    const { user, asked, trigger } = setup();
    await open(user, trigger);
    screen.getByRole("radio", { name: "1 MB/s" }).focus();

    await user.keyboard("{Escape}");
    settle();

    expect([asked, screen.queryByRole("radio")]).toEqual([[], null]);
    expect(document.activeElement).toBe(trigger);
  });

  it("sets the custom value with Enter in its field", async () => {
    const { user, asked, trigger } = setup();
    await open(user, trigger);

    const field = screen.getByRole("textbox", { name: "Custom" });
    await user.clear(field);
    await user.type(field, "7.5{Enter}");
    settle();

    expect(asked).toEqual([7_500_000]);
    expect(screen.queryByRole("radio")).toBeNull();
  });

  it("words a popover choice the policy refuses from its layer, in a toast, and stays open", async () => {
    const locked = new EngineError({ code: 1104, message: "engine text", data: { kind: "invalid_input", locked: { key: "limits.download", layer: "policy" } } });
    const { user, trigger } = setup(() => Promise.reject(locked));
    await open(user, trigger);

    await user.click(screen.getByRole("radio", { name: "10 MB/s" }));
    settle();

    expect(toasts.items.map((toast) => plain(toast.message))).toEqual(["Bitwire couldn't set the speed limit: Set by your organization's policy."]);
    expect(screen.getAllByRole("radio")).toHaveLength(4);
  });

  it("shows a refusal of the custom value under its field, worded from the rule, and stays open", async () => {
    const outOfRange = new EngineError({
      code: 1104,
      message: "the engine's own text",
      data: { kind: "invalid_input", field: "download", rule: { name: "outOfRange", min: 1_000, max: 100_000_000_000 } },
    });
    const { user, trigger } = setup(() => Promise.reject(outOfRange));
    await open(user, trigger);
    const field = screen.getByRole("textbox", { name: "Custom" });

    await user.clear(field);
    await user.type(field, "500{Enter}");
    settle();

    const message = screen.getByText("Enter a speed from 1 KB/s to 100 GB/s.");
    expect(field.getAttribute("aria-invalid")).toBe("true");
    expect(field.getAttribute("aria-describedby")).toBe(message.id);
    expect(screen.getAllByRole("radio")).toHaveLength(4);
  });
});
