import { Tabs as Primitive } from "@kobalte/core/tabs";
import { For, type JSX } from "solid-js";

import { plain, type Words } from "../i18n";
import { Prose } from "./Prose";

export interface TabsProps<Value extends string> {
  /** The tab list's name, spoken as plain text. */
  label: Words;
  value: Value;
  onChange: (value: Value) => void;
  /** Each tab's label is drawn with any value in it in a direction run of its own. */
  tabs: { value: Value; label: Words; content: () => JSX.Element }[];
}

/** Arrow keys move between tabs; only the selected tab's content exists. */
export function Tabs<Value extends string>(props: TabsProps<Value>) {
  return (
    <Primitive class="bw-tabs" value={props.value} onChange={(value) => props.onChange(value as Value)}>
      <Primitive.List class="bw-tab-list" aria-label={plain(props.label)}>
        <For each={props.tabs}>
          {(tab) => (
            <Primitive.Trigger class="bw-tab" value={tab.value}>
              <Prose text={tab.label} />
            </Primitive.Trigger>
          )}
        </For>
      </Primitive.List>
      <For each={props.tabs}>
        {(tab) => (
          <Primitive.Content class="bw-tab-content" value={tab.value}>
            {tab.content()}
          </Primitive.Content>
        )}
      </For>
    </Primitive>
  );
}
