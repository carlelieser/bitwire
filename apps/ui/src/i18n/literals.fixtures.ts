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
  shellNotice: { source: 'export const A = (shell: Shell) => shell.notifyAdded([], "2 links were not added.");', text: "2 links were not added." },
  shellNoticeTemplate: { source: "export const A = (props: { shell: Shell }) => props.shell.notifyAdded([], `Nothing was added`);", text: "Nothing was added" },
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
  shellNoticeFromCatalogue: 'export const A = (shell: Shell) => shell.notifyAdded([], message("add-none-added"));',
  stringsElsewhere: 'export const A = () => { const kind = "running"; return <p data-kind={kind} />; };',
};
