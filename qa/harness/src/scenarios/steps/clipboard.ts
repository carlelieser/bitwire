import { focusWindow, waitForMainWindow } from "../../app/screens.ts";
import { press, typeText } from "../../app/ui.ts";
import type { ScenarioContext } from "../../run/context.ts";
import { waitFor } from "../../run/wait.ts";
import { machineOf } from "./dialogs.ts";

const SESSION_ENV =
  "WAYLAND_DISPLAY=wayland-0 XDG_RUNTIME_DIR=/run/user/1000 DBUS_SESSION_BUS_ADDRESS=unix:path=/run/user/1000/bus";

/**
 * Copies text the way a person does: types it into an empty file in the desktop's text editor, selects all and
 * copies with the real keyboard, then closes the editor and gives Bitwire's window the focus back.
 */
export async function copyThroughEditor(context: ScenarioContext, text: string): Promise<void> {
  const machine = await machineOf(context);
  await waitForMainWindow(machine.app, 30_000);
  const pid = (
    await context.guest.exec(`: > /tmp/qa-links.txt; ${SESSION_ENV} nohup gnome-text-editor --standalone /tmp/qa-links.txt >/dev/null 2>&1 & echo $!`)
  ).trim();
  await waitFor("the editor takes the focus from Bitwire", 15_000, () =>
    machine.app.browser.execute(() => (document.hasFocus() ? null : true)),
  );
  await typeText(context.hypervisor, text);
  await context.evidence.step("clipboard-editor");
  await press(context.hypervisor, ["ctrl", "a"]);
  await press(context.hypervisor, ["ctrl", "c"]);
  await context.guest.exec(`kill ${pid}`);
  await waitFor("the editor has exited", 10_000, async () =>
    (await context.guest.exec(`kill -0 ${pid} 2>/dev/null && echo up || echo gone`)).trim() === "gone" ? true : null,
  );
  await focusWindow(machine, 5_000);
}
