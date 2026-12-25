// The page at /preview.html with no window chosen: every scenario, each with
// links to the windows.

import { For } from "solid-js";

import { type PreviewQuery, previewHref } from "./query";
import { SCENARIO_NAMES, SCENARIOS } from "./scenario";

export function Launcher(props: { query: PreviewQuery }) {
  return (
    <main style={{ padding: "24px", "max-width": "720px" }}>
      <h1>Bitwire preview (fake engine)</h1>
      <p>Pick a scenario and a window. Add &amp;theme=dark, &amp;density=compact, &amp;view=state:waiting, &amp;add=1, or a test locale (&amp;locale=en-XA, &amp;locale=ar-XB) to the address.</p>
      <ul>
        <For each={SCENARIO_NAMES}>
          {(name) => (
            <li>
              <strong>{name}</strong>: {SCENARIOS[name].description}{" "}
              <a href={previewHref({ ...props.query, scenario: name }, "main")}>main</a> · <a href={previewHref({ ...props.query, scenario: name }, "settings")}>settings</a> · <a href={previewHref({ ...props.query, scenario: name }, "add")}>add window</a> · <a href={previewHref({ ...props.query, scenario: name }, "limit")}>speed limit window</a>
            </li>
          )}
        </For>
      </ul>
    </main>
  );
}
