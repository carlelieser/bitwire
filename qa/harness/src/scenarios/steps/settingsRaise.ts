import { focusWindow } from "../../app/screens.ts";
import { settingsHandles } from "../../app/settings.ts";
import { press } from "../../app/ui.ts";
import type { ScenarioContext } from "../../run/context.ts";
import type { CheckSpec } from "../../run/recorder.ts";
import { waitFor } from "../../run/wait.ts";

/**
 * With Settings open, clicks the main window's title bar so it comes in front, presses Ctrl+, there, and records
 * whether Settings then has the keyboard focus. Leaves WebDriver on the Settings window.
 */
export async function checkRaise(context: ScenarioContext, check: CheckSpec): Promise<boolean> {
  const app = await context.launchedApp();
  const settings = (await settingsHandles(app))[0] ?? "";
  const main = (await app.browser.getWindowHandles()).find((handle) => handle !== settings) ?? "";
  await app.browser.switchToWindow(main);
  await focusWindow({ app, hypervisor: context.hypervisor }, 5_000);
  const behind = await context.evidence.step("step1-settings-behind");
  await press(context.hypervisor, ["ctrl", "comma"]);
  await app.browser.switchToWindow(settings);
  const hasFocus = await waitFor("Settings has keyboard focus", 5_000, async () => ((await app.browser.execute(() => document.hasFocus())) ? true : undefined)).catch(() => false);
  const shots = await context.evidence.step("step1-settings-raised", app);
  const count = (await settingsHandles(app)).length;
  const toolkit = (await context.guest.exec("dpkg-query -W -f='${Package} ${Version}\\n' 'libgtk-3-0*' 'libwebkit2gtk-4.1-0*' gnome-shell 2>/dev/null; echo session $XDG_SESSION_TYPE")).trim();
  context.record.verify(check, { isMet: hasFocus && count === 1, observed: `Settings has keyboard focus within 5 s of Ctrl+, in the main window: ${hasFocus ? "yes" : "no"}; settings windows: ${count}\nguest toolkit (A-114):\n${toolkit}`, evidence: [...behind, ...shots] });
  return hasFocus;
}
