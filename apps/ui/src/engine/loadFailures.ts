// The banners of the main window about a failed load: one failure for each
// thing the window reads, set when a read of it fails and cleared when a later
// read of the same thing answers (FEATURES F-5.1 "Counts").

import { type Accessor, createSignal } from "solid-js";

import { endSentence, reasonOf } from "./errors";

export type LoadKind = "downloads" | "queues" | "categories" | "history" | "counts";

/** What a source of reads tells the window: a read failed, and a later one answered. */
export interface LoadReport {
  failed: (error: unknown) => void;
  recovered: () => void;
}

interface Wording {
  what: string;
  endsWithStop: boolean;
}

/** In the order the banner shows them when several fail at once. */
const WORDINGS: Record<LoadKind, Wording> = {
  downloads: { what: "downloads", endsWithStop: false },
  queues: { what: "queues", endsWithStop: false },
  categories: { what: "categories", endsWithStop: false },
  history: { what: "download history", endsWithStop: false },
  counts: { what: "download counts", endsWithStop: true },
};

const KINDS = Object.keys(WORDINGS) as LoadKind[];

function messageOf(kind: LoadKind, error: unknown): string {
  const { what, endsWithStop } = WORDINGS[kind];
  const reason = reasonOf(error);
  return `Bitwire couldn't load your ${what}: ${endsWithStop ? endSentence(reason) : reason}`;
}

export interface LoadFailures {
  /** The report for the reads of `kind`. */
  report: (kind: LoadKind) => LoadReport;
  /** The message to show, or `null` when no load is failing. */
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
