// A Settings number whose change a newer one replaced (P-161): the field keeps
// what was typed with an information message, Enter sends the typed value,
// Esc takes the value in force, and leaving the field sends nothing.

import { screen } from "@solidjs/testing-library";
import { describe, expect, it, vi } from "vitest";

import { EngineError } from "../engine/errors";
import { flush, openSection } from "../testing/settingsSection";

const MESSAGE = "connections.per_job-message";
const superseded = () => new EngineError({ code: 1502, message: "replaced by a newer change", data: { kind: "superseded" } });

async function replaced() {
  const session = await openSection("connections");
  const patch = vi.spyOn(session.engine, "settingsPatch");
  const field = () => screen.getByRole("spinbutton", { name: "Per download" }) as HTMLInputElement;
  patch.mockRejectedValueOnce(superseded());
  await session.user.click(field());
  await session.user.keyboard("{ArrowUp}{Enter}");
  await flush();
  return { ...session, patch, field, shown: () => document.getElementById(MESSAGE) };
}

describe("a number a newer change replaced", () => {
  it("keeps what was typed with an information message naming the value in force", async () => {
    const { field, shown } = await replaced();

    expect({ severity: shown()?.dataset.severity, text: shown()?.textContent, value: field().value }).toEqual({
      severity: "info",
      text: "This setting was changed elsewhere to 12 while you were editing. Press Enter to save yours instead.",
      value: "13",
    });
  });

  it("names the value another client set while this one was being edited", async () => {
    const session = await openSection("connections");
    const field = () => screen.getByRole("spinbutton", { name: "Per download" }) as HTMLInputElement;
    await session.user.click(field());
    await session.user.keyboard("{ArrowUp}");
    await session.engine.settingsPatch({ "connections.per_job": 20 });
    await flush();
    vi.spyOn(session.engine, "settingsPatch").mockRejectedValueOnce(superseded());
    await session.user.keyboard("{Enter}");
    await flush();

    expect(field().value).toBe("13");
    expect(document.getElementById(MESSAGE)?.textContent).toBe("This setting was changed elsewhere to 20 while you were editing. Press Enter to save yours instead.");
  });

  it("sends the typed value on Enter", async () => {
    const { user, patch, shown } = await replaced();

    await user.keyboard("{Enter}");
    await flush();

    expect(patch).toHaveBeenCalledTimes(2);
    expect(patch).toHaveBeenLastCalledWith({ "connections.per_job": 13 });
    expect(shown()).toBeNull();
  });

  it("sends nothing on leaving the field", async () => {
    const { user, patch, field } = await replaced();

    await user.tab();
    await flush();

    expect(patch).toHaveBeenCalledTimes(1);
    expect(field().value).toBe("13");
  });

  it("takes the value in force on Esc", async () => {
    const { user, patch, field, shown } = await replaced();

    await user.keyboard("{Escape}");
    await user.tab();
    await flush();

    expect(field().value).toBe("12");
    expect(shown()).toBeNull();
    expect(patch).toHaveBeenCalledTimes(1);
  });
});
