import { waitForMainWindow } from "../app/screens.ts";
import { openSettings } from "../app/settings.ts";
import type { Scenario, ScenarioContext } from "../run/context.ts";
import type { CheckSpec } from "../run/recorder.ts";
import { addThroughDialog } from "./steps/dialogs.ts";
import { fixtureUrl } from "./steps/files.ts";
import { waitForState } from "./steps/jobs.ts";
import { checkRaise } from "./steps/settingsRaise.ts";

const RAISE = 'P-52 (QA-QB4), to be FEATURES §F-5.1 Settings, Window: "opening it while it is open brings it to the front with focus, by the system\'s activation request where focus is guarded (Wayland\'s `xdg-activation`), and asks for attention if even that is refused."';

const SET43: Record<string, CheckSpec> = {
  afterAdd: { id: "1.1", docRefs: [RAISE], expected: "after a download was added and finished in the main window with Settings open behind it, Ctrl+, in the main window gives Settings the keyboard focus within 5 s", severityIfFail: "S3" },
};

async function runSet43(context: ScenarioContext): Promise<boolean> {
  const app = await context.launchedApp();
  await waitForMainWindow(app, 30_000);
  const main = await openSettings({ app, hypervisor: context.hypervisor }, 10_000);
  await app.browser.switchToWindow(main);
  await addThroughDialog(context, [fixtureUrl("FX-SMALL")], "setup-add");
  await waitForState(context, "small.bin", "complete", 60_000);
  return checkRaise(context, SET43.afterAdd as CheckSpec);
}

export const SETTINGS_RAISE_SCENARIOS: Scenario[] = [
  { id: "QA-SET-43", title: "Settings comes forward after work in the main window", checks: Object.values(SET43), run: runSet43 },
];
