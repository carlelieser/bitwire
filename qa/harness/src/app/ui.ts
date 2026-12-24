import { setTimeout as delay } from "node:timers/promises";
import type { Hypervisor, KeyName } from "../hypervisor/hypervisor.ts";
import { chordFor } from "../hypervisor/keyboard.ts";
import { waitFor } from "../run/wait.ts";
import type { AppSession } from "./session.ts";

/** Pause between typed characters: a fast typist's pace, so the guest's input stack sees each key (ADR-0014). */
const KEY_GAP_MS = 60;

/** Presses a chord on the guest's real keyboard. */
/**
 * The innermost element under the scope whose text contains the words; with a role, the element with that role
 * (prefix) whose text contains them. WebdriverIO's `*=text` matches links only, so the app's buttons need this.
 */
export function withText(scope: WebdriverIO.Element, text: string, role?: string) {
  const literal = text.includes('"') ? `'${text}'` : `"${text}"`;
  const has = `contains(normalize-space(.), ${literal})`;
  return role ? scope.$(`.//*[starts-with(@role, "${role}")][${has}]`) : scope.$(`.//*[${has}][not(*[${has}])]`);
}

export async function press(hypervisor: Hypervisor, chord: KeyName[]): Promise<void> {
  await hypervisor.keys(chord);
  await delay(KEY_GAP_MS);
}

/** Types text on the guest's real keyboard into whatever has focus. */
export async function typeText(hypervisor: Hypervisor, text: string): Promise<void> {
  for (const character of text) await press(hypervisor, chordFor(character));
}

/** Focuses an element through WebDriver, selects its content, and types over it on the real keyboard. */
export async function typeInto(machine: { app: AppSession; hypervisor: Hypervisor }, selector: string, text: string) {
  const element = await machine.app.browser.$(selector);
  await element.click();
  await press(machine.hypervisor, ["ctrl", "a"]);
  await typeText(machine.hypervisor, text);
}

/** Waits until the window's text contains `text`; returns the whole text then. */
export function waitForText(app: AppSession, text: string, boundMs: number): Promise<string> {
  return waitFor(`window shows "${text}"`, boundMs, async () => {
    const body = await app.text();
    return body.includes(text) ? body : undefined;
  });
}

/** Waits until the window's text no longer contains `text`. */
export function waitForTextGone(app: AppSession, text: string, boundMs: number): Promise<true> {
  return waitFor(`window stops showing "${text}"`, boundMs, async () =>
    (await app.text()).includes(text) ? undefined : true,
  );
}

/** Text of the first element matching the selector, or undefined when there is none. */
export async function textOf(app: AppSession, selector: string): Promise<string | undefined> {
  const element = await app.browser.$(selector);
  return (await element.isExisting()) ? element.getText() : undefined;
}
