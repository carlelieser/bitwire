import type { AppSession } from "../../app/session.ts";
import { settingsHandles } from "../../app/settings.ts";
import type { ScenarioContext } from "../../run/context.ts";

const INTROSPECT = "gdbus call --session --dest org.gnome.Shell --object-path /org/gnome/Shell/Introspect --method org.gnome.Shell.Introspect.GetWindows 2>&1 | head -c 3000";

/** Which of the app's two windows holds the keyboard focus, as each web view reports it. Leaves WebDriver where it was. */
async function focusByWindow(app: AppSession): Promise<string> {
  const current = await app.browser.getWindowHandle();
  const settings = (await settingsHandles(app))[0];
  const lines: string[] = [];
  for (const handle of await app.browser.getWindowHandles()) {
    await app.browser.switchToWindow(handle);
    const view = await app.browser.execute(() => `${document.hasFocus() ? "has focus" : "no focus"}, ${document.visibilityState}, active element ${document.activeElement?.tagName ?? "none"}`);
    lines.push(`${handle === settings ? "Settings" : "main"}: ${view}`);
  }
  await app.browser.switchToWindow(current);
  return lines.join("\n");
}

/**
 * What can be read of the windows from outside the app (A-114's questions): the focus each web view reports, and
 * GNOME Shell's own window list when the session lets a script read it. Evidence only, never a wait.
 */
export async function windowState(context: ScenarioContext, app: AppSession): Promise<string> {
  const shell = (await context.guest.exec(INTROSPECT).catch((error: Error) => `not readable: ${error.message}`)).trim();
  return `${await focusByWindow(app)}\nGNOME Shell window list: ${shell || "(empty)"}`;
}
