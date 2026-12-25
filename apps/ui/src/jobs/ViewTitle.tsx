import { Plus } from "lucide-solid";
import type { JSX } from "solid-js";

import { Button } from "../components";

/** The view's name and job count, the search field, and the Add button (FEATURES §5 "Job list"). */
export function ViewTitle(props: { name: string; count: string | undefined; onAdd: () => void; children: JSX.Element }) {
  return (
    <header class="job-list-title">
      <h1>{props.name}</h1>
      {props.count === undefined ? null : <span class="count numeric" title={props.count}>· {props.count}</span>}
      {props.children}
      <Button label="Add" hint="Add" onClick={() => props.onAdd()}>
        <Plus size={16} stroke-width={1.75} aria-hidden={true} />
        <span class="collapsible">Add</span>
      </Button>
    </header>
  );
}
