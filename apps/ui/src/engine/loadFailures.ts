// One failure per thing the window reads; a later successful read of the same thing clears it.

import { type Accessor, createSignal } from "solid-js";

import { message } from "../i18n";
import { endSentence, reasonOf } from "./errors";

export type LoadKind = "downloads" | "queues" | "categories" | "history" | "counts";

export interface LoadReport {
  failed: (error: unknown) => void;
  recovered: () => void;
}

const LOAD_IDS: Readonly<Record<LoadKind, string>> = {
  downloads: "engine-load-failed-downloads",
  queues: "engine-load-failed-queues",
  categories: "engine-load-failed-categories",
  history: "engine-load-failed-history",
  counts: "engine-load-failed-counts",
};

// Key order is the order the banner shows them when several fail at once.
const KINDS = Object.keys(LOAD_IDS) as LoadKind[];

function messageOf(kind: LoadKind, error: unknown): string {
  const reason = reasonOf(error);
  return message(LOAD_IDS[kind], { reason: kind === "counts" ? endSentence(reason) : reason });
}

export interface LoadFailures {
  report: (kind: LoadKind) => LoadReport;
  message: Accessor<string | null>;
}

export function createLoadFailures(): LoadFailures {
  const [messages, setMessages] = createSignal<Partial<Record<LoadKind, string>>>({});
  const report = (kind: LoadKind): LoadReport => ({
    failed: (error) => setMessages((held) => ({ ...held, [kind]: messageOf(kind, error) })),
    recovered: () => setMessages((held) => (held[kind] === undefined ? held : { ...held, [kind]: undefined })),
  });
  const message = () => {
    const held = messages();
    const failing = KINDS.find((kind) => held[kind] !== undefined);
    return failing === undefined ? null : (held[failing] ?? null);
  };
  return { report, message };
}
