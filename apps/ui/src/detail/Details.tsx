// The Overview tab's Details list (FEATURES §5 "Detail pane", Overview item 5).

import { type JSX, Show } from "solid-js";

import { useCategories } from "../categories/context";
import { keptNote } from "../category/kept";
import { categoryName } from "../category/match";
import { FieldMessage } from "../components";
import { message } from "../i18n";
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
      <Item label={message("detail-url")}>
        {job().input} <CopyButton text={job().input} />
      </Item>
      <Show when={props.queueName}>{(name) => <Item label={message("detail-queue")}>{name()}</Item>}</Show>
      <Item label={message("detail-category")}>{categoryName(job().category, categories().items)}</Item>
      <Item label={message("detail-added")}>{formatAbsolute(job().createdAt)}</Item>
      <Show when={job().completedAt}>{(at) => <Item label={message("detail-completed")}>{formatAbsolute(at())}</Item>}</Show>
      <Show when={job().mime}>{(mime) => <Item label={message("detail-type")}>{mime()}</Item>}</Show>
      <Show when={resumable(job())}>{(answer) => <Item label={message("detail-resumable")}>{answer()}</Item>}</Show>
    </dl>
  );
}

/** The job's folder, and why it is there when category sorting left it out of its category's (P-40). */
function Folder(props: { row: Row; onReveal: () => void }) {
  const categories = useCategories();
  const job = () => props.row.job;
  const canReveal = () => job().directory !== undefined && openableIds([props.row]).length > 0;
  const offId = () => `folder-reveal-off-${job().id}`;
  return (
    <Item label={message("detail-folder")}>
      {job().directory ?? "—"}{" "}
      <button type="button" class="bw-link-button" aria-disabled={canReveal() ? undefined : true} aria-describedby={canReveal() ? undefined : offId()} title={canReveal() ? undefined : message("detail-reveal-off")} onClick={() => canReveal() && props.onReveal()}>
        {message("detail-reveal")}
      </button>
      <Show when={!canReveal()}>
        <span id={offId()} hidden>
          {message("detail-reveal-off")}
        </span>
      </Show>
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
      {message("detail-copy")}
    </button>
  );
}
