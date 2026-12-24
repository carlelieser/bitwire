import { APP_STDERR } from "../../app/session.ts";
import type { ScenarioContext } from "../../run/context.ts";

const RAISE_LINE = "bitwire: debug window.raise";

/** The shell's `window.raise` lines so far, oldest first (ARCHITECTURE §10.1). */
export async function raiseLines(context: ScenarioContext): Promise<string[]> {
  const text = await context.guest.exec(`cat ${APP_STDERR} 2>/dev/null || true`);
  return text.split("\n").filter((line) => line.includes(RAISE_LINE));
}

/** One field of a `window.raise` line, as written (`token=true` gives `true`); undefined when the line has none. */
export function raiseField(line: string, name: string): string | undefined {
  return new RegExp(`(?:^|\\s)${name}=(\\S+)`).exec(line)?.[1];
}
