// One failure per thing the window reads; a later successful read of the same thing clears it.

import { type Accessor, createSignal } from "solid-js";

import { endSentence, reasonOf } from "./errors";

export type LoadKind = "downloads" | "queues" | "categories" | "history" | "counts";

export interface LoadReport {
  failed: (error: unknown) => void;
  recovered: () => void;
}

interface Wording {
  what: string;
  endsWithStop: boolean;
}

// Key order is the order the banner shows them when several fail at once.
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
