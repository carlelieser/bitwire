import { X } from "lucide-solid";
import { createSignal, For } from "solid-js";

import { tagKeyAction, wordsIn } from "./tags";

export interface TagListProps {
  /** The accessible name of the list and its field. */
  label: string;
  values: readonly string[];
  disabled?: boolean;
  describedBy?: string;
  isInvalid?: boolean;
  /** The values after adding or removing one; the list shows `values` until they change. */
  onChange: (values: string[]) => void;
}

/** Short words kept as a list: Enter or a comma adds what was typed, a button or Backspace on an empty field removes. */
export function TagList(props: TagListProps) {
  const [text, setText] = createSignal("");
  const add = () => {
    const words = wordsIn(text());
    setText("");
    if (words.length > 0) {
      props.onChange([...props.values, ...words]);
    }
  };
  const remove = (index: number) => props.onChange(props.values.filter((_, position) => position !== index));
  const onKeyDown = (event: KeyboardEvent) => {
    const action = tagKeyAction(event.key, text(), props.values.length);
    if (action === "add") {
      event.preventDefault();
      add();
    } else if (action === "removeLast") {
      remove(props.values.length - 1);
    }
  };
  return (
    <div class="bw-tags" role="group" aria-label={props.label}>
      <ul class="bw-tag-list">
        <For each={props.values}>
          {(value, index) => (
            <li class="bw-tag">
              <span class="numeric">{value}</span>
              <button type="button" class="bw-tag-remove" aria-label={`Remove ${value}`} disabled={props.disabled} onClick={() => remove(index())}>
                <X size={12} stroke-width={1.75} aria-hidden={true} />
              </button>
            </li>
          )}
        </For>
      </ul>
      <input
        class="bw-input bw-tag-input"
        type="text"
        spellcheck={false}
        autocapitalize="off"
        placeholder="Add an extension"
        aria-label={`Add to ${props.label}`}
        aria-invalid={props.isInvalid}
        aria-describedby={props.describedBy}
        disabled={props.disabled}
        value={text()}
        onInput={(event) => setText(event.currentTarget.value)}
        onBlur={add}
        onKeyDown={onKeyDown}
      />
    </div>
  );
}
