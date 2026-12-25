// Small TSX files for the literal check's tests: each failing one holds one
// literal, with the text the check reports; each ignored one holds none.

/** Each file, and the one text the check finds in it. */
export const FAILING: Readonly<Record<string, { source: string; text: string }>> = {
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
  stringsPassedToCalls: 'export const A = (shell: Shell) => { shell.notifyAdded([], "2 links were not added."); return <p />; };',
  spacingChildren: 'export const A = (props: { a: string; b: string }) => <p>{props.a}{" "}{props.b}{"\u00a0"}</p>;',
  stringsElsewhere: 'export const A = () => { const kind = "running"; return <p data-kind={kind} />; };',
};
