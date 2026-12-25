import { waitFor } from "../run/wait.ts";
import { waitForMainWindow } from "./screens.ts";
import type { AppSession } from "./session.ts";

/** What a window shows once it has decided: the welcome flow, the main window, or another screen (Start failed). */
export type FirstScreen = "flow" | "window" | "other";

/** How long a start may take to show which screen it is; a slow first paint is not "no flow". */
const DECIDE_BOUND_MS = 30_000;
const MAIN_WINDOW_BOUND_MS = 30_000;
const SKIP_SETUP = "Skip setup";

/** Which screen the window shows now; `undefined` while it shows the empty skeleton or nothing yet. */
function readFirstScreen(app: AppSession): Promise<FirstScreen | undefined> {
  return app.browser.execute(() => {
    if (document.querySelector(".welcome")) return "flow";
    if (document.querySelector(".start-failed")) return "other";
    const isSkeleton = document.querySelector('.window[aria-busy="true"]') !== null;
    return !isSkeleton && document.body.innerText.includes("Connected ·") ? "window" : undefined;
  }) as Promise<FirstScreen | undefined>;
}

/** Waits until the window shows which screen it is; a window that shows none of them in the bound is `other`. */
export function firstScreen(app: AppSession, boundMs = DECIDE_BOUND_MS): Promise<FirstScreen> {
  return waitFor("the window's first screen", boundMs, () => readFirstScreen(app)).catch(() => "other" as const);
}

/**
 * Leaves the welcome flow by **Skip setup**, when the window shows the flow (FEATURES F-5.1, #387): a scenario that
 * is not about the flow starts from the main window, as it did before the flow was built. Resolves whether it skipped;
 * a start that shows no flow goes straight on. Throws when the main window does not come after the click.
 */
export async function skipWelcome(app: AppSession): Promise<boolean> {
  if ((await firstScreen(app)) !== "flow") return false;
  await app.browser.$(`button=${SKIP_SETUP}`).click();
  await waitFor("the flow gone", MAIN_WINDOW_BOUND_MS, async () => ((await readFirstScreen(app)) === "window" ? true : undefined))
    .then(() => waitForMainWindow(app, MAIN_WINDOW_BOUND_MS))
    .catch(async () => {
      const shown = (await app.text().catch(() => "(the window did not answer)")).replaceAll("\n", " ").slice(0, 300);
      throw new Error(`the welcome flow showed at launch and ${SKIP_SETUP} was clicked, but the main window did not come within ${MAIN_WINDOW_BOUND_MS / 1000} s; the window says: ${shown}`);
    });
  return true;
}
