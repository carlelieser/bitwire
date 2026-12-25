// Small `.ts` and `.tsx` files for the literal check's tests: each failing one
// holds one literal, with the text the check reports; each ignored one holds none.

export interface Failing {
  source: string;
  /** The one text the check finds in it. */
  text: string;
  /** The kind of file the source is; `tsx` when not given. */
  ext?: "ts";
}

/** Each file, and the one text the check finds in it. */
export const FAILING: Readonly<Record<string, Failing>> = {
  jsxText: { source: "export const A = () => <p>Downloads</p>;", text: "Downloads" },
  jsxTextBesideValue: { source: "export const A = (props: { name: string }) => <p>\n  Saved as {props.name}\n</p>;", text: "Saved as" },
  title: { source: 'export const A = () => <button title="Pause all" />;', text: "Pause all" },
  ariaLabel: { source: 'export const A = () => <button aria-label="Close" />;', text: "Close" },
  ariaDescription: { source: 'export const A = () => <div aria-description="Shows the queue" />;', text: "Shows the queue" },
  placeholder: { source: 'export const A = () => <input placeholder="Search downloads" />;', text: "Search downloads" },
  alt: { source: 'export const A = () => <img alt="Bitwire" src="/icon.png" />;', text: "Bitwire" },
  label: { source: 'export const A = () => <Row label="Speed limit" />;', text: "Speed limit" },
  attributeInBraces: { source: 'export const A = () => <button title={"Pause all"} />;', text: "Pause all" },
  templateAttribute: { source: "export const A = () => <button aria-label={`Close the sheet`} />;", text: "Close the sheet" },
  keep: { source: 'export const A = () => <Confirm keep="Keep files" />;', text: "Keep files" },
  confirm: { source: 'export const A = () => <Confirm confirm="Clear" />;', text: "Clear" },
  body: { source: 'export const A = () => <Confirm body="The files stay on disk." />;', text: "The files stay on disk." },
  legend: { source: 'export const A = () => <Group legend="Connections" />;', text: "Connections" },
  hint: { source: 'export const A = () => <Field hint="Between 1 and 32" />;', text: "Between 1 and 32" },
  description: { source: 'export const A = () => <Row description="Opens at login" />;', text: "Opens at login" },
  message: { source: 'export const A = () => <Empty message="Nothing here yet" />;', text: "Nothing here yet" },
  conditionalAttribute: { source: 'export const A = (props: { on: boolean; name: string }) => <button title={props.on ? "Pause" : props.name} />;', text: "Pause" },
  expressionChild: { source: 'export const A = () => <p>{"Paused"}</p>;', text: "Paused" },
  templateChild: { source: "export const A = () => <p>{`Nothing to show`}</p>;", text: "Nothing to show" },
  fragmentChild: { source: 'export const A = () => <>{"Queued"}</>;', text: "Queued" },
  conditionalChild: { source: 'export const A = (props: { on: boolean; name: string }) => <p>{props.on ? props.name : "Restart engine"}</p>;', text: "Restart engine" },
  nestedConditionalChild: { source: 'export const A = (props: { a: boolean; b: boolean; name: string }) => <p>{props.a ? props.name : props.b ? ("Resume") : props.name}</p>;', text: "Resume" },
  andChild: { source: 'export const A = (props: { on: boolean }) => <p>{props.on && "Running"}</p>;', text: "Running" },
  orChild: { source: 'export const A = (props: { name: string }) => <p>{props.name || "Untitled"}</p>;', text: "Untitled" },
  nullishChild: { source: 'export const A = (props: { name?: string }) => <p>{props.name ?? "Untitled"}</p>;', text: "Untitled" },
  leftOfChoice: { source: 'export const A = (props: { name: string }) => <p>{"Untitled" || props.name}</p>;', text: "Untitled" },
  constantInTsx: { source: 'const STATUS = "Paused";\nexport const A = () => <p>{STATUS}</p>;', text: "Paused" },
  helperReturnInTsx: { source: 'function status() {\n  return "Waiting to start";\n}\nexport const A = () => <p>{status()}</p>;', text: "Waiting to start" },
  ternaryInTsx: { source: 'export const A = (props: { on: boolean; name: string }) => {\n  const note = props.on ? "Resume all" : props.name;\n  return <p>{note}</p>;\n};', text: "Resume all" },
  constantInTs: { source: 'export const STATUS = "Paused";', text: "Paused", ext: "ts" },
  helperReturnInTs: { source: 'export function status(): string {\n  return "Waiting to start";\n}', text: "Waiting to start", ext: "ts" },
  ternaryInTs: { source: 'export const note = (on: boolean, name: string): string => (on ? "Resume all" : name);', text: "Resume all", ext: "ts" },
  templateInTs: { source: "export const note = (count: number): string => `Saved ${count} files to disk`;", text: "Saved {} files to disk", ext: "ts" },
  templateInTsx: { source: "export const A = (props: { name: string }) => <p>{`Opening ${props.name} now`}</p>;", text: "Opening {} now" },
  templateInPosition: { source: "export const row = (count: number) => ({ label: `${count} items` });", text: "{} items", ext: "ts" },
  objectLabel: { source: 'export const row = { label: "speed" };', text: "speed", ext: "ts" },
  objectText: { source: 'export const row = { text: "speed" };', text: "speed", ext: "ts" },
  objectDefaultName: { source: 'export const row = { defaultName: "unnamed" };', text: "unnamed", ext: "ts" },
  objectSummary: { source: 'export const row = { summary: "overview" };', text: "overview", ext: "ts" },
  objectEmptyText: { source: 'export const row = { emptyText: "nothing" };', text: "nothing", ext: "ts" },
  objectSubmitLabel: { source: 'export const row = { submitLabel: "save" };', text: "save", ext: "ts" },
  textProp: { source: 'export const A = () => <Row text="speed" />;', text: "speed" },
  defaultNameProp: { source: 'export const A = () => <Row defaultName="unnamed" />;', text: "unnamed" },
  summaryProp: { source: 'export const A = () => <Row summary="overview" />;', text: "overview" },
  emptyTextProp: { source: 'export const A = () => <Row emptyText="nothing" />;', text: "nothing" },
  submitLabelProp: { source: 'export const A = () => <Row submitLabel="save" />;', text: "save" },
  labelInActions: { source: 'export const toast = { message: someMessage, actions: [{ label: "undo" }] };', text: "undo", ext: "ts" },
  labelInAction: { source: 'export const toast = { action: { label: "undo" } };', text: "undo", ext: "ts" },
  labelInAlternatives: { source: 'export const refusal = { alternatives: [{ id: "a", label: "retry" }] };', text: "retry", ext: "ts" },
  labelInChecks: { source: 'export const form = { checks: [{ id: "a", label: "enabled" }] };', text: "enabled", ext: "ts" },
  notifyAddedNotice: { source: 'export function a(shell: Shell): void {\n  shell.notifyAdded([], "skipped");\n}', text: "skipped", ext: "ts" },
  sentenceWithUrl: { source: 'export const a = "Read the docs at https://example.com/docs";', text: "Read the docs at https://example.com/docs", ext: "ts" },
  arrayOfKeyNames: { source: 'export const NAV = ["Escape"];', text: "Escape", ext: "ts" },
  stringInFunctionInLog: { source: 'export function a(items: string[]): void {\n  console.warn(items.map(() => "Something went wrong"));\n}', text: "Something went wrong", ext: "ts" },
  toastArgument: { source: 'export function a(deps: Deps): void {\n  deps.toast("nothing");\n}', text: "nothing", ext: "ts" },
};

/** Files that hold a compared string, which is left alone, and strings beside it that are found. */
export const FAILING_BESIDE_COMPARED: Readonly<Record<string, { source: string; texts: string[] }>> = {
  comparedThenShown: { source: 'export const a = (x: string): string => (x === "Paused" ? "Paused" : "Running");', texts: ["Paused", "Running"] },
  caseThenShown: { source: 'export function a(x: string): string {\n  switch (x) {\n    case "Paused":\n      return "Paused";\n    default:\n      return "idle";\n  }\n}', texts: ["Paused"] },
};

/** Files with nothing the check reports. */
export const IGNORED: Readonly<Record<string, string>> = {
  classNames: 'export const A = () => <p class="start-failed" classList={{ busy: true }} />;',
  keysAndIds: 'export const A = () => <li id="queue-list" data-testid="row" key="first" for="name" />;',
  links: 'export const A = () => <a href="https://example.com/docs" title="https://example.com/docs">https://example.com/docs</a>;',
  css: 'export const A = () => <p style={{ "text-align": "start", color: "var(--ink)" }} />;',
  otherAttributes: 'export const A = () => <input type="text" name="query" autocomplete="off" role="status" />;',
  punctuationAndNumbers: "export const A = (props: { a: string }) => <p>{props.a} · — 42% …</p>;",
  catalogueMessages: 'export const A = () => <p title={message("engine-restart")}>{message("engine-reveal")}</p>;',
  valuesAsChildren: "export const A = (props: { name: string; on: boolean }) => <p>{props.name}{props.on ? <b>{props.name}</b> : null}{props.on && <i />}</p>;",
  chosenClassNames: 'export const A = (props: { on: boolean }) => <p class={props.on ? "busy" : "idle"} data-state={props.on && "on"} />;',
  comparisonsInChildren: 'export const A = (props: { kind: string }) => <p>{props.kind === "running" ? message("jobs-running") : null}</p>;',
  stringsPassedToOtherCalls: 'export const A = (shell: Shell) => { shell.copy("running"); return <p />; };',
  enumLikeKeys: 'export const KIND = { Paused: 1, "Not started": 2, [`Waiting`]: 3 };\nexport const first = KIND["Not started"];',
  importSpecifiers: 'import { Show } from "solid-js";\nimport a from "some module";\nexport * from "other module";\nexport { Show as Visible };',
  typeLiterals: 'export type Kind = "Paused" | "Not started";',
  classNamesWithWords: 'export const A = () => <p className="Busy now" class="Busy now" />;',
  testIds: 'export const A = () => <p data-testid="Row one" />;',
  urls: 'export const a = "https://example.com/docs";\nexport const b = "/open/docs";',
  strictEquals: 'export const a = (key: string): boolean => key === "Enter";',
  strictNotEquals: 'export const a = (key: string): boolean => key !== "Enter";',
  looseEquals: 'export const a = (key: string): boolean => key == "Enter";',
  looseNotEquals: 'export const a = (key: string): boolean => key != "Enter";',
  comparedOnTheLeft: 'export const a = (key: string): boolean => "Escape" === key;',
  caseLabels: 'export function a(key: string): number {\n  switch (key) {\n    case "Escape":\n      return 1;\n    default:\n      return 0;\n  }\n}',
  enumMembers: 'export enum Kind { "Not started" = 1 }',
  classProperties: 'export class A { "Not started" = 1; }',
  declaredModules: 'declare module "some module" { export const a: number; }',
  importAttributes: 'import data from "./data.json" with { type: "some json" };\nexport { data };',
  loadedModules: 'export const a = require("some module");\nexport const b = import("other module");',
  templateWithoutWordInPosition: "export const row = (count: number) => ({ label: `${count} x` });",
  cssInJs: 'export const A = () => <p style={{ transition: "opacity 200ms ease out", color: "Red" }} />;',
  loggingCalls: 'export function a(why: string): void {\n  console.warn("Something went wrong here");\n  console.error(`The engine ${why} failed`);\n}',
  templatesWithoutWords: 'export const a = (count: number): string => `${count}%`;\nexport const b = (count: number): string => `${count} x`;',
  spacingChildren: 'export const A = (props: { a: string; b: string }) => <p>{props.a}{" "}{props.b}{"\u00a0"}</p>;',
  stringsElsewhere: 'export const A = () => { const kind = "running"; return <p data-kind={kind} />; };',
};
