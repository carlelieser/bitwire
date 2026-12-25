// The add dialog's Advanced section (FEATURES §5 Add dialog, Advanced), filled as a person does, and what a job's
// secrets leave behind on the guest.

import { addDialogText, type Machine } from "../../app/screens.ts";
import type { AppSession } from "../../app/session.ts";
import { typeText } from "../../app/ui.ts";
import type { RequestRecord } from "../../fixtures/server.ts";
import type { ScenarioContext } from "../../run/context.ts";
import { waitFor } from "../../run/wait.ts";

/** Runs in the window: the id of the open dialog's field named by this visible label or accessible name. */
function fieldIdInWindow(name: string): string {
  const scope = document.querySelector('[role="alertdialog"], [role="dialog"]') ?? document;
  const label = [...scope.querySelectorAll("label")].find((candidate) => candidate.textContent?.trim() === name);
  const named = scope.querySelector<HTMLElement>(`input[aria-label="${CSS.escape(name)}"]`);
  const id = label?.htmlFor || named?.id || "";
  if (!id && named) named.id = `qa-${name.replace(/\W+/g, "-")}`;
  return id || named?.id || "";
}

/** Clicks the field with this label and types the text on the real keyboard. */
export async function typeIntoLabeled(machine: Machine, label: string, text: string): Promise<void> {
  const id = await machine.app.browser.execute(fieldIdInWindow, label);
  if (!id) throw new Error(`no field labelled ${label}`);
  await machine.app.browser.$(`[id="${id}"]`).click();
  await typeText(machine.hypervisor, text);
}

/** Opens the dialog's Advanced disclosure when it is closed. */
export async function openAdvanced(app: AppSession): Promise<void> {
  const button = await app.browser.$('//*[@role="alertdialog" or @role="dialog"]//button[@aria-expanded][normalize-space(.)="Advanced"]');
  if ((await button.getAttribute("aria-expanded")) !== "true") await button.click();
}

/** Clicks the button with these exact words in the open dialog. */
export async function clickDialogButton(app: AppSession, words: string): Promise<void> {
  await app.browser.$(`//*[@role="alertdialog" or @role="dialog"]//button[normalize-space(.)="${words}"]`).click();
}

/** Ticks the dialog's checkbox with this label by clicking its words once; whether it reads ticked after. */
export async function tickLabeled(machine: Machine, label: string): Promise<boolean> {
  const root = await machine.app.browser.$(`//*[@role="alertdialog" or @role="dialog"]//*[contains(@class,"bw-checkbox ") or @class="bw-checkbox"][.//*[normalize-space(.)="${label}"]]`);
  await root.scrollIntoView({ block: "center" });
  await root.$(".bw-checkbox-label").click();
  return (await root.getAttribute("data-checked")) !== null;
}

/** Clicks the button with these words in the open dialog when it is there; whether it was. */
export async function clickDialogButtonIfShown(app: AppSession, words: string): Promise<boolean> {
  const button = await app.browser.$(`//*[@role="alertdialog" or @role="dialog"]//button[normalize-space(.)="${words}"]`);
  if (!(await button.isExisting())) return false;
  await button.scrollIntoView({ block: "center" });
  await button.click();
  return true;
}

/** Whether the add dialog's single row is checked, and what the dialog says. */
export function rowState(app: AppSession): Promise<{ isChecked: boolean; isSignInShown: boolean }> {
  return app.browser.execute(() => {
    const box = document.querySelector<HTMLInputElement>('input[type="checkbox"][aria-label^="Add "]');
    return { isChecked: box?.checked ?? false, isSignInShown: [...document.querySelectorAll("label")].some((label) => label.textContent?.trim() === "User name") };
  });
}

/** Waits until the add dialog's text satisfies the test; returns the text either way. */
export async function dialogTextWhen(app: AppSession, test: (text: string) => boolean, boundMs = 10_000): Promise<string> {
  return waitFor("the add dialog", boundMs, async () => {
    const text = await addDialogText(app);
    return test(text) ? text : undefined;
  }).catch(() => addDialogText(app));
}

/** Every place on the guest that holds the text in plain form: the data folder (database included) and the app's output. */
export async function plainTraces(context: ScenarioContext, secrets: string[]): Promise<string> {
  const pattern = secrets.map((secret) => secret.replace(/[^\w-]/g, ".")).join("|");
  const command = `grep -r -a -l -E '${pattern}' ~/.local/share ~/.config ~/.cache /tmp/bitwire* /tmp/qa-app.stderr 2>/dev/null; journalctl --user -o cat --no-pager 2>/dev/null | grep -a -q -E '${pattern}' && echo "the user journal"; true`;
  return (await context.guest.exec(command)).trim();
}

/** One line per request: method, status, and the named headers. */
export function describeHeaders(records: readonly RequestRecord[], names: string[]): string {
  return records.map((record) => `${record.method} ${record.status} conn ${record.connection} ${names.map((name) => `${name}=${JSON.stringify(record.headers[name] ?? null)}`).join(" ")}`).join("\n") || "(no requests)";
}
