// The section's two rows: the built-in categories with **Restore built-in
// categories**, and the person's with **Add category…**.

import { Button } from "../../components";
import type { Problem } from "../../engine/errors";
import type { EngineSettingsStore } from "../engine";
import { Row } from "../Row";
import { CategoryList } from "./CategoryList";
import { canAddCategory } from "./model";
import type { ListKey } from "./problems";
import { MAX_USER_CATEGORIES } from "./rules";
import type { SectionState } from "./sectionState";

interface RowsProps {
  label: string;
  engine: EngineSettingsStore;
  state: SectionState;
}

function Items(props: RowsProps & { kind: ListKey }) {
  const { editor } = props.state;
  const rowProblems = () => editor.problems().filter((problem) => problem.id !== props.state.editing()?.item?.id);
  return <CategoryList label={props.label} items={props.state.itemsOf(props.kind)} problems={rowProblems()} isEditable={editor.isEditable(props.kind)} isLocked={editor.isLocked(props.kind)} counting={props.state.counting()} onEdit={(item) => props.state.openSheet({ item, isReadOnly: editor.isLocked(props.kind) })} onRemove={(item) => void props.state.askRemove(item)} />;
}

/** What the engine refused about the list as a whole: a change it may or may not have made is typed so, and a row words it by its label. */
function wholeProblem(state: SectionState, list: ListKey): Problem | undefined {
  const found = state.editor.problems().find((problem) => problem.list === list && problem.id === undefined);
  return found?.isUnknown === true ? { text: found.text, isUnknown: true, canRetry: true } : found?.text;
}

export function BuiltinRow(props: RowsProps) {
  return (
    <Row label={props.label} messageId="categories.builtin-message" problem={wholeProblem(props.state, "builtin")} fixedBy={props.engine.fixedBy("categories.builtin")}>
      <div class="category-rows">
        <Items {...props} kind="builtin" />
        <div>
          <Button disabled={!props.state.editor.isEditable("builtin")} onClick={() => props.state.setRestoring(true)}>
            Restore built-in categories
          </Button>
        </div>
      </div>
    </Row>
  );
}

export function UserRow(props: RowsProps) {
  const { editor } = props.state;
  const limitNote = () => (canAddCategory(props.state.itemsOf("user").length) ? undefined : `There can be at most ${MAX_USER_CATEGORIES}.`);
  const note = () => [limitNote(), props.engine.fixedBy("categories.user")].filter((text) => text !== undefined).join(" ") || undefined;
  return (
    <Row label={props.label} messageId="categories.user-message" problem={wholeProblem(props.state, "user")} note={note()}>
      <div class="category-rows">
        <Items {...props} kind="user" />
        <div>
          <Button disabled={!editor.isEditable("user") || limitNote() !== undefined} onClick={() => props.state.openSheet({})}>
            Add category…
          </Button>
        </div>
      </div>
    </Row>
  );
}
