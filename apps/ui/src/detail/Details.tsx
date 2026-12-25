// The Overview tab's Details list (FEATURES §5 "Detail pane", Overview item 5).

import { type JSX, Show } from "solid-js";

import { useCategories } from "../categories/context";
import { keptNote } from "../category/kept";
import { FieldMessage } from "../components";
import type { JobView } from "../engine/rpc.gen";
import { formatAbsolute } from "../jobs/format";
import { copier } from "./copy";
import { resumable } from "./model";

export function Details(props: { job: JobView; queueName: string | undefined }) {
  return (
    <dl class="detail-list">
      <Show when={props.job.directory}>{(directory) => <Folder job={props.job} directory={directory()} />}</Show>
      <Item label="URL">
        {props.job.input} <CopyButton text={props.job.input} />
      </Item>
      <Show when={props.queueName}>{(name) => <Item label="Queue">{name()}</Item>}</Show>
      <Item label="Added">{formatAbsolute(props.job.createdAt)}</Item>
      <Show when={props.job.completedAt}>{(at) => <Item label="Completed">{formatAbsolute(at())}</Item>}</Show>
      <Show when={props.job.mime}>{(mime) => <Item label="Type">{mime()}</Item>}</Show>
      <Show when={resumable(props.job)}>{(answer) => <Item label="Resumable">{answer()}</Item>}</Show>
    </dl>
  );
}

/** The job's folder, and why it is there when category sorting left it out of its category's (P-40). */
function Folder(props: { job: JobView; directory: string }) {
  const categories = useCategories();
  return (
    <Item label="Folder">
      {props.directory}
      <Show when={props.job.folderKept}>{(kept) => <FieldMessage id={`folder-kept-${props.job.id}`} severity="info" text={keptNote(kept().category, categories().items)} />}</Show>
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
