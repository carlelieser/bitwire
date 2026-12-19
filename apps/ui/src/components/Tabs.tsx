import { Tabs as Primitive } from "@kobalte/core/tabs";
import { For, type JSX } from "solid-js";

export interface TabsProps<Value extends string> {
  label: string;
  value: Value;
  onChange: (value: Value) => void;
  tabs: { value: Value; label: string; content: () => JSX.Element }[];
}

/** Arrow keys move between tabs; only the selected tab's content exists. */
export function Tabs<Value extends string>(props: TabsProps<Value>) {
  return (
    <Primitive class="bw-tabs" value={props.value} onChange={(value) => props.onChange(value as Value)}>
      <Primitive.List class="bw-tab-list" aria-label={props.label}>
        <For each={props.tabs}>
          {(tab) => (
            <Primitive.Trigger class="bw-tab" value={tab.value}>
              {tab.label}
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
