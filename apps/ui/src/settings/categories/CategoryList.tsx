import { For, Show } from "solid-js";

import type { CategoryItem } from "../../categories/list";
import { Button, FieldMessage } from "../../components";
import { message } from "../../i18n";
import { extensionsSummary, folderSummary } from "./model";
import type { Problem } from "./problems";

export interface CategoryListProps {
  label: string;
  items: readonly CategoryItem[];
  /** What the engine refused about a category the open sheet is not about. */
  problems: readonly Problem[];
  isEditable: boolean;
  /** A variable, a flag, or the policy fixes the list: its categories open to be read, not changed. */
  isLocked: boolean;
  /** The category whose downloads are being counted for its removal; no category can be removed meanwhile. */
  counting?: string | undefined;
  onEdit: (item: CategoryItem) => void;
  onRemove: (item: CategoryItem) => void;
}

export function CategoryList(props: CategoryListProps) {
  return (
    <Show when={props.items.length > 0} fallback={<p class="settings-empty">{message("settings-categories-none")}</p>}>
      <ul class="category-list" aria-label={props.label}>
        <For each={props.items}>{(item) => <CategoryRow {...props} item={item} />}</For>
      </ul>
    </Show>
  );
}

function CategoryRow(props: CategoryListProps & { item: CategoryItem }) {
  const isCounting = () => props.counting === props.item.id;
  const problem = () => props.problems.find((found) => found.id === props.item.id)?.text;
  return (
    <li class="category-item" aria-busy={isCounting() ? true : undefined}>
      <div class="category-summary">
        <span class="category-name">{props.item.name}</span>
        <span class="category-detail">{extensionsSummary(props.item.extensions)}</span>
        <span class="category-detail">{folderSummary(props.item)}</span>
      </div>
      <Button disabled={!props.isEditable && !props.isLocked} label={message(props.isLocked ? "settings-categories-view" : "settings-categories-edit", { name: props.item.name })} onClick={() => props.onEdit(props.item)}>
        {props.isLocked ? message("settings-categories-view-dots") : message("settings-categories-edit-dots")}
      </Button>
      <Show when={!props.item.isBuiltin}>
        <Button disabled={!props.isEditable || props.counting !== undefined} label={message("settings-categories-remove", { name: props.item.name })} onClick={() => props.onRemove(props.item)}>
          {isCounting() ? message("settings-categories-counting") : message("settings-categories-remove-button")}
        </Button>
      </Show>
      <Show when={problem()}>{(text) => <FieldMessage id={`category-${props.item.id}-message`} severity="danger" text={text()} />}</Show>
    </li>
  );
}
