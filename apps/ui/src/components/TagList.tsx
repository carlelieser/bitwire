import { X } from "lucide-solid";
import { createSignal, For } from "solid-js";

import { isComposingKey } from "./composition";
import { tagKeyAction, wordsIn } from "./tags";

export interface TagListProps {
  /** The accessible name of the list and its field. */
  label: string;
  /** What the empty field suggests typing. */
  placeholder: string;
  values: readonly string[];
  disabled?: boolean;
  describedBy?: string;
  isInvalid?: boolean;
  /** The values after adding or removing one; the list shows `values` until they change. */
  onChange: (values: string[]) => void;
}

/** Short words kept as a list: Enter or a comma adds what was typed, a button or Backspace on an empty field removes. */
export function TagList(props: TagListProps) {
  const add = (words: string[]) => props.onChange([...props.values, ...words]);
  const remove = (index: number) => props.onChange(props.values.filter((_, position) => position !== index));
  return (
    <div class="bw-tags" role="group" aria-label={props.label}>
      <ul class="bw-tag-list">
        <For each={props.values}>{(value, index) => <Tag value={value} disabled={props.disabled} onRemove={() => remove(index())} />}</For>
      </ul>
      <TagInput {...props} onAdd={add} onRemoveLast={() => remove(props.values.length - 1)} />
    </div>
  );
}

type TagInputProps = Omit<TagListProps, "onChange"> & { onAdd: (words: string[]) => void; onRemoveLast: () => void };

/** The field new tags are typed into; it adds what was typed when it loses the focus too. */
function TagInput(props: TagInputProps) {
  const [text, setText] = createSignal("");
  const add = () => {
    const words = wordsIn(text());
    setText("");
    if (words.length > 0) {
      props.onAdd(words);
    }
  };
  const onKeyDown = (event: KeyboardEvent) => {
    if (isComposingKey(event)) {
      return;
    }
    const action = tagKeyAction(event.key, text(), props.values.length);
    if (action === "add") {
      event.preventDefault();
      add();
    } else if (action === "removeLast") {
      props.onRemoveLast();
    }
  };
  return (
    <input
      class="bw-input bw-tag-input"
      type="text"
      spellcheck={false}
      autocapitalize="off"
      placeholder={props.placeholder}
      aria-label={`Add to ${props.label}`}
      aria-invalid={props.isInvalid}
      aria-describedby={props.describedBy}
      disabled={props.disabled}
      value={text()}
      onInput={(event) => setText(event.currentTarget.value)}
      onBlur={add}
      onKeyDown={onKeyDown}
    />
  );
}

function Tag(props: { value: string; disabled?: boolean; onRemove: () => void }) {
  return (
    <li class="bw-tag">
      <span class="numeric">{props.value}</span>
      <button type="button" class="bw-tag-remove" aria-label={`Remove ${props.value}`} disabled={props.disabled} onClick={() => props.onRemove()}>
        <X size={12} stroke-width={1.75} aria-hidden={true} />
      </button>
    </li>
  );
}
