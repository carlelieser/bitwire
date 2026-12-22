// The Categories section (FEATURES §5 "Settings"): the built-in categories,
// which can be edited but not removed, and the person's own, which can be
// added, edited, and removed.

import { createSignal, Show } from "solid-js";

import type { CategoryItem } from "../../categories/list";
import { Button, ConfirmDialog } from "../../components";
import type { EngineApi } from "../../engine/rpc.gen";
import { downloads } from "../actions";
import type { Section } from "../catalog";
import type { EngineSettingsStore } from "../engine";
import { Row } from "../Row";
import { CategoryList } from "./CategoryList";
import { CategorySheet } from "./CategorySheet";
import { countInCategory, createCategoryEditor } from "./editor";
import { canAddCategory } from "./model";
import type { ListKey } from "./problems";
import { MAX_USER_CATEGORIES } from "./rules";

export interface CategoriesProps {
  engine: EngineSettingsStore;
  api: EngineApi;
  section: Section;
  chooseFolder: (current: string) => Promise<string | null>;
}

/** What a sheet is open for: a category, or a new one. */
interface Editing {
  item?: CategoryItem | undefined;
}

interface Removing {
  item: CategoryItem;
  count: number;
}

export function CategoriesRows(props: CategoriesProps) {
  const editor = createCategoryEditor(props.engine);
  const [editing, setEditing] = createSignal<Editing>();
  const [removing, setRemoving] = createSignal<Removing>();
  const [isRestoring, setRestoring] = createSignal(false);
  const itemsOf = (list: ListKey) => editor.items().filter((item) => item.isBuiltin === (list === "builtin"));
  const wholeProblem = (list: ListKey) => editor.problems().find((problem) => problem.list === list && problem.id === undefined)?.text;
  const rowProblems = () => editor.problems().filter((problem) => problem.id !== editing()?.item?.id);
  const closeSheet = () => {
    setEditing(undefined);
    editor.clearProblems();
  };
  const askRemove = async (item: CategoryItem) => {
    try {
      setRemoving({ item, count: await countInCategory(props.api, item.id) });
    } catch (error) {
      editor.fail("user", item.id, error);
    }
  };
  const list = (kind: ListKey, label: string) => (
    <CategoryList label={label} items={itemsOf(kind)} problems={rowProblems()} isEditable={editor.isEditable(kind)} onEdit={(item) => setEditing({ item })} onRemove={(item) => void askRemove(item)} />
  );
  return (
    <>
      <Show when={props.section.settings.builtin}>
        {(label) => (
          <Row label={label()} messageId="categories.builtin-message" problem={wholeProblem("builtin")} fixedBy={props.engine.fixedBy("categories.builtin")}>
            <div class="category-rows">
              {list("builtin", label())}
              <div>
                <Button disabled={!editor.isEditable("builtin")} onClick={() => setRestoring(true)}>
                  Restore built-in categories
                </Button>
              </div>
            </div>
          </Row>
        )}
      </Show>
      <Show when={props.section.settings.user}>
        {(label) => (
          <Row label={label()} messageId="categories.user-message" problem={wholeProblem("user")} note={canAddCategory(itemsOf("user").length) ? undefined : `There can be at most ${MAX_USER_CATEGORIES}.`} fixedBy={props.engine.fixedBy("categories.user")}>
            <div class="category-rows">
              {list("user", label())}
              <div>
                <Button disabled={!editor.isEditable("user") || !canAddCategory(itemsOf("user").length)} onClick={() => setEditing({})}>
                  Add category…
                </Button>
              </div>
            </div>
          </Row>
        )}
      </Show>
      <Show when={editing()} keyed>
        {(target) => <CategorySheet item={target.item} items={editor.items()} downloadFolder={editor.downloadFolder()} problems={editor.problems()} save={editor.save} onEdit={editor.clearProblems} chooseFolder={props.chooseFolder} onClose={closeSheet} />}
      </Show>
      <Show when={removing()} keyed>
        {(target) => (
          <ConfirmDialog
            title={`Remove ${target.item.name}?`}
            body={removalBody(target)}
            keep="Keep"
            confirm="Remove"
            onClose={() => setRemoving(undefined)}
            onConfirm={() => void editor.remove(target.item.id)}
          />
        )}
      </Show>
      <Show when={isRestoring()}>
        <ConfirmDialog
          title="Restore the built-in categories?"
          body="Their names, extensions, and folders go back to Bitwire's. Your own categories stay."
          keep="Keep"
          confirm="Restore"
          onClose={() => setRestoring(false)}
          onConfirm={() => void editor.restoreBuiltin()}
        />
      </Show>
    </>
  );
}

function removalBody(target: Removing): string {
  if (target.count === 0) {
    return "No downloads are in it.";
  }
  const rule = target.count === 1 ? "its name gives it" : "their names give them";
  return `${downloads(target.count)} in it will go to the category ${rule}.`;
}
