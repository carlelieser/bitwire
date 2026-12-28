import { ListFilter } from "lucide-solid";
import { createSignal } from "solid-js";

import { Button, Popover } from "../components";
import type { CategoryItem } from "../categories/list";
import { message } from "../i18n";
import { CategoryField, DateField, QueueField, SizeField, StateField } from "./FilterFields";
import { isUnfiltered, type JobFilters, type ResolvedFilters } from "./filters";
import "./filter.css";

export interface FilterPopoverProps {
  filters: JobFilters;
  resolved: ResolvedFilters;
  queues: ReadonlyMap<string, string>;
  categories: readonly CategoryItem[];
  /** The sidebar view is itself one state, which a state filter cannot narrow. */
  isStateView: boolean;
  /** The sidebar view is itself one category, which a category filter cannot narrow. */
  isCategoryView: boolean;
  onChange: (filters: JobFilters) => void;
  onClear: () => void;
}

export function filterLabel(count: number): string {
  return count === 0 ? message("jobs-filter") : message("jobs-filter-count", { count });
}

export function FilterPopover(props: FilterPopoverProps) {
  const [isOpen, setOpen] = createSignal(false);
  let panel: HTMLDivElement | undefined;
  /** Clear disables itself once the fields are empty, which would leave the focus nowhere. */
  const clear = () => {
    props.onClear();
    panel?.querySelector<HTMLElement>("input:not(:disabled), button:not(:disabled)")?.focus();

  };
  const fields = () => ({ filters: props.filters, onChange: props.onChange });
  return (
    <Popover
      label={message("jobs-filter-downloads")}
      isOpen={isOpen()}
      onOpenChange={setOpen}
      placement="bottom-end"
      triggerClass={props.resolved.count === 0 ? "bw-button filter-button" : "bw-button filter-button filter-active"}
      triggerName={filterLabel(props.resolved.count)}
      trigger={
        <>
          <ListFilter size={16} stroke-width={1.75} aria-hidden={true} />
          <span class="collapsible">{message("jobs-filter")}{props.resolved.count === 0 ? null : " · "}</span>
          {props.resolved.count === 0 ? null : <span class="filter-count numeric">{props.resolved.count}</span>}
        </>
      }
    >
      <div class="filter-panel" ref={panel}>
        {props.isStateView ? null : <StateField {...fields()} />}
        {props.queues.size > 0 ? <QueueField {...fields()} queues={props.queues} /> : null}
        {props.isCategoryView ? null : <CategoryField {...fields()} categories={props.categories} />}
        <DateField {...fields()} problems={props.resolved.problems} />
        <SizeField {...fields()} problems={props.resolved.problems} />
        <div class="filter-footer">
          <Button disabled={isUnfiltered(props.filters)} onClick={clear}>
            {message("jobs-filter-clear")}
          </Button>
        </div>
      </div>
    </Popover>
  );
}
