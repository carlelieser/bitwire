import { waitForMainWindow } from "../app/screens.ts";
import type { Scenario, ScenarioContext } from "../run/context.ts";
import type { CheckSpec } from "../run/recorder.ts";
import { waitFor } from "../run/wait.ts";
import { openFilesWindow, SESSION } from "./steps/launcher.ts";
import { raiseField, raiseLines } from "./steps/raiseLog.ts";

const RULE = "A-114 (ARCHITECTURE §10.1, #251): an activation token is opaque, 1 to 1,024 bytes of UTF-8 with no control characters, so a space and \"é\" are accepted; a refused one logs `token=rejected`, and `token=false` only when none was given; a variable set but empty means none given";

interface Case { check: CheckSpec; label: string; printf: string; want: string }

function spec(id: string, label: string, want: string): CheckSpec {
  return { id, docRefs: [RULE], expected: `with Files in front, Bitwire is started again from a shell with XDG_ACTIVATION_TOKEN set to a made-up value holding ${label}: the running app writes a window.raise line with token=${want}`, severityIfFail: "S3" };
}

/** Made-up values, written as printf formats so no odd byte passes through the harness's own shell quoting. */
const CASES: Case[] = [
  { check: spec("1.1", "a tab (0x09)", "rejected"), label: "a tab", printf: "qa\\tmade-up", want: "rejected" },
  { check: spec("1.2", "a space and \"é\"", "true"), label: "a space and é", printf: "qa made-up \\303\\251", want: "true" },
  { check: spec("1.3", "nothing (the variable set and empty)", "false"), label: "empty", printf: "", want: "false" },
];

/** Starts Bitwire again with each made-up token and reads the line the running app writes. */
async function runApp20(context: ScenarioContext): Promise<boolean> {
  const app = await context.launchedApp();
  await waitForMainWindow(app, 30_000);
  await openFilesWindow(context);
  await waitFor("the main window loses the keyboard focus", 20_000, async () => ((await app.browser.execute(() => document.hasFocus())) ? undefined : true));
  let isAllMet = true;
  for (const item of CASES) {
    const before = (await raiseLines(context)).length;
    await context.guest.exec(`${SESSION} XDG_ACTIVATION_TOKEN="$(printf '${item.printf}')" timeout 20 /home/qa/app/bitwire-desktop >/dev/null 2>&1 || true`);
    const line = await waitFor("a new window.raise line", 10_000, async () => (await raiseLines(context)).slice(before).join(" / ") || undefined).catch(() => "(no line within 10 s)");
    const isMet = raiseField(line, "token") === item.want;
    isAllMet &&= isMet;
    context.record.verify(item.check, { isMet, observed: `token given: ${item.label} (made up by the harness, not issued by GNOME)\n${line}`, evidence: await context.evidence.step(item.check.id) });
    await new Promise((resolve) => setTimeout(resolve, 5_000));
  }
  return isAllMet;
}

export const TOKEN_SHAPE_SCENARIOS: Scenario[] = [
  { id: "QA-APP-20", title: "A handed-over token's shape: a control character is refused, a space and é are not", checks: CASES.map((item) => item.check), run: runApp20 },
];
