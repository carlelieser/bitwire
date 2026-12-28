import { X } from "lucide-solid";
import { createSignal, For } from "solid-js";

import { isComposingKey } from "./composition";
import { tagKeyAction, wordsIn } from "./tags";
import { message } from "../i18n";

export interface TagListProps {
  label: string;
  placeholder: string;
  values: readonly string[];
  disabled?: boolean;
  describedBy?: string;
  isInvalid?: boolean;
  /** The list shows `values` until they change. */
  onChange: (values: string[]) => void;
}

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
      aria-label={message("components-add-to", { label: props.label })}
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
      <button type="button" class="bw-tag-remove" aria-label={message("components-remove", { value: props.value })} disabled={props.disabled} onClick={() => props.onRemove()}>
        <X size={12} stroke-width={1.75} aria-hidden={true} />
      </button>
    </li>
  );
}
