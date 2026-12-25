// The Overview tab's Details list (FEATURES §5 "Detail pane", Overview item 5).

import { type JSX, Show } from "solid-js";

import { useCategories } from "../categories/context";
import { keptNote } from "../category/kept";
import { categoryName } from "../category/match";
import { FieldMessage } from "../components";
import { openableIds } from "../jobs/actions";
import { formatAbsolute } from "../jobs/format";
import type { Row } from "../jobs/table";
import { copier } from "./copy";
import { resumable } from "./model";

export interface DetailsProps {
  row: Row;
  queueName: string | undefined;
  /** Shows the job's file in the file manager. */
  onReveal: () => void;
}

export function Details(props: DetailsProps) {
  const job = () => props.row.job;
  const categories = useCategories();
  return (
    <dl class="detail-list">
      <Folder row={props.row} onReveal={props.onReveal} />
      <Item label="URL">
        {job().input} <CopyButton text={job().input} />
      </Item>
      <Show when={props.queueName}>{(name) => <Item label="Queue">{name()}</Item>}</Show>
      <Item label="Category">{categoryName(job().category, categories().items)}</Item>
      <Item label="Added">{formatAbsolute(job().createdAt)}</Item>
      <Show when={job().completedAt}>{(at) => <Item label="Completed">{formatAbsolute(at())}</Item>}</Show>
      <Show when={job().mime}>{(mime) => <Item label="Type">{mime()}</Item>}</Show>
      <Show when={resumable(job())}>{(answer) => <Item label="Resumable">{answer()}</Item>}</Show>
    </dl>
  );
}

/** The job's folder, and why it is there when category sorting left it out of its category's (P-40). */
function Folder(props: { row: Row; onReveal: () => void }) {
  const categories = useCategories();
  const job = () => props.row.job;
  const canReveal = () => job().directory !== undefined && openableIds([props.row]).length > 0;
  return (
    <Item label="Folder">
      {job().directory ?? "—"}{" "}
      <button type="button" class="bw-link-button" disabled={!canReveal()} onClick={() => props.onReveal()}>
        Reveal
      </button>
      <Show when={job().folderKept}>{(kept) => <FieldMessage id={`folder-kept-${job().id}`} severity="info" text={keptNote(kept().category, categories().items)} />}</Show>
    </Item>
  );
}

function Item(props: { label: string; children: JSX.Element }) {
  return (
    <>
      <dt>{props.label}</dt>
      <dd>{props.children}</dd>
    </>
  );
}

const copyText = copier();

function CopyButton(props: { text: string }) {
  return (
    <button type="button" class="bw-link-button" onClick={() => void copyText(props.text, "URL")}>
      Copy
    </button>
  );
}
