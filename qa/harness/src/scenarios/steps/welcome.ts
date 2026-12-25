import type { Machine } from "../../app/screens.ts";
import type { AppSession } from "../../app/session.ts";
import { press, typeText } from "../../app/ui.ts";
import { waitFor } from "../../run/wait.ts";

/** What the welcome flow shows now; `isShown` false when the window shows something else. */
export type FlowView = {
  isShown: boolean;
  title: string;
  progress: string;
  buttons: { label: string; isOff: boolean }[];
  folder: string;
  folderMessage: string;
  isSortingOn: boolean | null;
  focus: string;
  /** The alert about a refused save, with Try again; never the message under a field. */
  alert: string;
  /** Whether the main window's sidebar or job list has anything in it beside the flow. */
  hasWindowContent: boolean;
  text: string;
};

export const FOLDER_FIELD = '.welcome .setting-folder input[type="text"]';

/** Runs in the window. */
function readFlowInPage(): FlowView {
  const flow = document.querySelector<HTMLElement>(".welcome");
  // The app wraps values it puts into a sentence in invisible direction marks (U+2066 to U+2069, issue #419); they are dropped here.
  const text = (element: Element | null | undefined) => (element instanceof HTMLElement ? element.innerText.replace(/[\u2066-\u2069]/g, "").trim().replace(/\s+/g, " ") : "");
  const active = document.activeElement;
  const sorting = flow?.querySelector<HTMLInputElement>(".bw-switch-input");
  return {
    isShown: flow !== null,
    title: text(flow?.querySelector("#welcome-title")),
    progress: text(flow?.querySelector("#welcome-progress")),
    buttons: [...(flow?.querySelectorAll(".welcome-actions button, .welcome-refused button") ?? [])].map((button) => ({ label: text(button), isOff: (button as HTMLButtonElement).disabled || button.getAttribute("aria-disabled") === "true" })),
    folder: flow?.querySelector<HTMLInputElement>('.setting-folder input[type="text"]')?.value ?? "",
    folderMessage: text(flow?.querySelector('[id="storage.default_dir-message"]')),
    isSortingOn: sorting ? sorting.checked : null,
    alert: text(flow?.querySelector('.welcome-refused [role="alert"]')),
    focus: active === null || active === document.body ? "the page body" : `${active.tagName.toLowerCase()}${active.id ? `#${active.id}` : ""} "${active.getAttribute("aria-label") ?? text(active).slice(0, 60)}"`,
    hasWindowContent: document.querySelectorAll(".sidebar-item, .job-row").length > 0,
    text: text(flow ?? document.body).slice(0, 700),
  };
}

export const readFlow = (app: AppSession) => app.browser.execute(readFlowInPage) as Promise<FlowView>;

export const describeFlow = (flow: FlowView) =>
  flow.isShown
    ? `title: ${flow.title}; ${flow.progress}; buttons: ${flow.buttons.map((button) => `${button.label}${button.isOff ? " (off)" : ""}`).join(" / ")}${flow.folder ? `; folder field: ${flow.folder}` : ""}${flow.folderMessage ? `; under it: ${flow.folderMessage}` : ""}${flow.isSortingOn === null ? "" : `; sorting ${flow.isSortingOn ? "on" : "off"}`}${flow.alert ? `; alert: ${flow.alert}` : ""}; focus: ${flow.focus}; window content beside it: ${flow.hasWindowContent ? "yes" : "no"}`
    : `no welcome flow; the window says: ${flow.text.slice(0, 300)}`;

/** Waits for the flow's step titled `title`; resolves what it shows (also when it never came, for the check to say so). */
export function waitForStep(app: AppSession, title: string, boundMs: number): Promise<FlowView> {
  return waitFor(`the step "${title}"`, boundMs, async () => {
    const flow = await readFlow(app);
    return flow.isShown && flow.title === title ? flow : undefined;
  }).catch(() => readFlow(app));
}

/** Clicks one of the flow's buttons by its words. */
export const clickFlowButton = (app: AppSession, label: string) => app.browser.$(`//*[contains(concat(" ",normalize-space(@class)," ")," welcome ")]//button[normalize-space(.)="${label}"]`).click();

/** Types a folder over the step's field on the real keyboard and leaves the field with Tab, which commits it. */
export async function typeFolder(machine: Machine, folder: string): Promise<void> {
  await machine.app.browser.$(FOLDER_FIELD).click();
  await press(machine.hypervisor, ["ctrl", "a"]);
  await typeText(machine.hypervisor, folder);
  await press(machine.hypervisor, ["tab"]);
  await machine.app.browser.pause(500);
}

/** Waits until the flow is gone and the main window is connected; resolves whether that happened. */
export function flowEnded(app: AppSession, boundMs: number): Promise<boolean> {
  return waitFor("the flow gone and the main window connected", boundMs, () =>
    app.browser.execute(() => (document.querySelector(".welcome") === null && document.querySelector('.window[aria-busy="true"]') === null && document.body.innerText.includes("Connected ·") ? true : null)),
  ).then(() => true, () => false);
}

/** Runs in the window: the list's title, the search field, the selected sidebar item, and the empty state's words. */
function readLandingInPage() {
  const text = (element: Element | null | undefined) => (element instanceof HTMLElement ? element.innerText.trim().replace(/\s+/g, " ") : "");
  return {
    title: text(document.querySelector(".job-list-title h1")),
    search: document.querySelector<HTMLInputElement>(".search-input")?.value ?? "",
    current: text(document.querySelector('.sidebar-item[aria-current="page"] .sidebar-label, .sidebar-item[aria-current="true"] .sidebar-label, .sidebar-item[data-selected] .sidebar-label')),
    rows: [...document.querySelectorAll(".job-row")].map((row) => row.querySelector("[title]")?.getAttribute("title") ?? ""),
    selected: [...document.querySelectorAll('.job-row[aria-selected="true"]')].map((row) => row.querySelector("[title]")?.getAttribute("title") ?? ""),
    empty: text(document.querySelector(".empty-state")).slice(0, 160),
    hasDialog: document.querySelector('[role="dialog"], [role="alertdialog"]') !== null,
  };
}

export type Landing = ReturnType<typeof readLandingInPage>;
export const readLanding = (app: AppSession) => app.browser.execute(readLandingInPage) as Promise<Landing>;
export const describeLanding = (landing: Landing) =>
  `view title: ${landing.title || "(none)"}; sidebar item current: ${landing.current || "(not read)"}; search: "${landing.search}"; rows: ${landing.rows.join(", ") || "none"}; selected: ${landing.selected.join(", ") || "none"}; empty state: ${landing.empty || "(none)"}; a dialog open: ${landing.hasDialog ? "yes" : "no"}`;
