import { ChevronDown, ChevronRight } from "lucide-solid";
import { createUniqueId, type JSX, Show } from "solid-js";

export interface DisclosureProps {
  title: string;
  isOpen: boolean;
  onToggle: (isOpen: boolean) => void;
  children: JSX.Element;
}

/** A section a form keeps closed until asked for; its fields stay in the tab order only while it is open. */
export function Disclosure(props: DisclosureProps) {
  const id = createUniqueId();
  return (
    <section class="bw-disclosure">
      <button type="button" class="bw-disclosure-trigger" aria-expanded={props.isOpen} aria-controls={id} onClick={() => props.onToggle(!props.isOpen)}>
        <Show when={props.isOpen} fallback={<ChevronRight size={16} stroke-width={1.75} aria-hidden={true} />}>
          <ChevronDown size={16} stroke-width={1.75} aria-hidden={true} />
        </Show>
        {props.title}
      </button>
      <div id={id} class="bw-disclosure-body" hidden={!props.isOpen}>
        <Show when={props.isOpen}>{props.children}</Show>
      </div>
    </section>
  );
}
