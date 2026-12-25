import { For, Show } from "solid-js";

import { Sentence, type Words } from "../i18n";

/** Text of the page: a sentence shows each value in its own direction run through an isolating element, never through marks in the text (P-80, P-125). */
export function Prose(props: { text: Words }) {
  return (
    <Show when={props.text instanceof Sentence ? props.text : undefined} fallback={props.text as string}>
      {(sentence) => <For each={sentence().parts}>{(part) => (part.isValue ? <bdi>{part.text}</bdi> : part.text)}</For>}
    </Show>
  );
}
