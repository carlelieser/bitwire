import { Plus } from "lucide-solid";
import type { JSX } from "solid-js";

import { Button } from "../components";
import { message } from "../i18n";

export function ViewTitle(props: { name: string; count: string | undefined; onAdd: () => void; children: JSX.Element }) {
  return (
    <header class="job-list-title">
      <h1>{props.name}</h1>
      {props.count === undefined ? null : <span class="count numeric" title={props.count}>· {props.count}</span>}
      {props.children}
      <Button label={message("jobs-add")} hint={message("jobs-add")} onClick={() => props.onAdd()}>
        <Plus size={16} stroke-width={1.75} aria-hidden={true} />
        <span class="collapsible">{message("jobs-add")}</span>
      </Button>
    </header>
  );
}
