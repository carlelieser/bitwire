import { waitFor } from "../run/wait.ts";
import type { AppSession } from "./session.ts";

/** The status bar's speed limit control and its popover, as the window shows them (FEATURES §F-5.1 Status bar). */
export type LimitControl = { text: string; isDisabled: boolean; isOpen: boolean };
export type LimitChoice = { label: string; isChecked: boolean; isFocused: boolean };
export type CustomField = { amount: string; unit: string; message: string; isInvalid: boolean };

const TRIGGER = "button.bw-popover-trigger";
const POPOVER = '.bw-popover[aria-label="Speed limit"]';
export const CUSTOM_AMOUNT = "#status-limit-amount";

/** The control's words, whether it can be used, and whether its popover is open. */
export function readLimitControl(app: AppSession): Promise<LimitControl> {
  return app.browser.execute(
    (trigger: string, popover: string) => {
      const button = [...document.querySelectorAll<HTMLButtonElement>(trigger)].find((element) => element.innerText.startsWith("Speed limit:"));
      const isDisabled = button === undefined || button.disabled || button.getAttribute("aria-disabled") === "true";
      return { text: button?.innerText.trim() ?? "", isDisabled, isOpen: document.querySelector(popover) !== null };
    },
    TRIGGER,
    POPOVER,
  );
}

/** Waits up to the bound for the control to read `text`; returns what it read last and when. */
export async function waitForLimitText(app: AppSession, text: string, boundMs: number): Promise<{ shown: string; afterMs: number }> {
  const started = Date.now();
  let shown = "";
  const read = async () => {
    shown = (await readLimitControl(app)).text;
    return shown === text ? true : undefined;
  };
  await waitFor(`the status bar reads ${text}`, boundMs, read).catch(() => undefined);
  return { shown, afterMs: Date.now() - started };
}

/** Opens the popover with a click on the control and waits for it. */
export async function openLimitPopover(app: AppSession): Promise<void> {
  const trigger = await app.browser.$(`//button[contains(@class,"bw-popover-trigger")][starts-with(normalize-space(.),"Speed limit:")]`);
  await trigger.click();
  await waitFor("the speed limit popover", 2_000, async () => ((await readLimitControl(app)).isOpen ? true : undefined));
}

/** The popover's choices in order, with the checked one and the one that has focus. */
export function readLimitChoices(app: AppSession): Promise<LimitChoice[]> {
  return app.browser.execute((popover: string) => {
    const radios = [...document.querySelectorAll<HTMLElement>(`${popover} [role="radio"]`)];
    return radios.map((radio) => ({ label: radio.innerText.trim(), isChecked: radio.getAttribute("aria-checked") === "true", isFocused: radio === document.activeElement }));
  }, POPOVER);
}

/** Clicks the popover's choice with that label. */
export async function chooseLimit(app: AppSession, label: string): Promise<void> {
  const choice = await app.browser.$(`//*[contains(@class,"bw-popover")][@aria-label="Speed limit"]//*[@role="radio"][normalize-space(.)="${label}"]`);
  await choice.click();
}

/** The popover's Custom field: what it holds, its unit, and the message under it. */
export function readCustomField(app: AppSession): Promise<CustomField> {
  return app.browser.execute(
    (popover: string, amount: string) => {
      const input = document.querySelector<HTMLInputElement>(`${popover} ${amount}`);
      const unit = document.querySelector<HTMLElement>(`${popover} .bw-select`)?.innerText.trim() ?? "";
      const message = document.querySelector<HTMLElement>(`${popover} #limit-message`)?.innerText.trim() ?? "";
      return { amount: input?.value ?? "", unit, message, isInvalid: input?.getAttribute("aria-invalid") === "true" };
    },
    POPOVER,
    CUSTOM_AMOUNT,
  );
}
