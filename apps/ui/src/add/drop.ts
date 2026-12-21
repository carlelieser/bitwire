// Links, text, and lists of links dropped on a window (F-1.3).

import { createSignal, onCleanup } from "solid-js";

import { toasts } from "../components/toasts";
import { isTextField } from "./triggers";

/** A file this big is not a list of links. */
const LIST_LIMIT = 1024 * 1024;
const LIST_NAME = /\.(txt|text|list|urls)$/i;

export interface DroppedFile {
  name: string;
  type: string;
  size: number;
  text: () => Promise<string>;
}

/** What a drop carried. */
export interface DropSource {
  files: readonly DroppedFile[];
  /** `text/uri-list`: one address per line, `#` lines are comments. */
  uriList: string;
  text: string;
}

export interface Dropped {
  /** Entries for the add dialog, one per line. */
  text: string;
  /** Files that are not lists of links; the engine's adapters take them by path, which a web view can't give. */
  unreadable: string[];
}

function isList(file: DroppedFile): boolean {
  return (file.type === "text/plain" || LIST_NAME.test(file.name)) && file.size <= LIST_LIMIT;
}

export async function readDrop(source: DropSource): Promise<Dropped> {
  const addresses = source.uriList.split(/\r?\n/).filter((line) => line.trim() !== "" && !line.startsWith("#"));
  const lists = source.files.filter(isList);
  const texts = await Promise.all(lists.map((file) => file.text()));
  return {
    text: [...addresses, source.text, ...texts].filter((part) => part.trim() !== "").join("\n"),
    unreadable: source.files.filter((file) => !isList(file)).map((file) => file.name),
  };
}

function fromTransfer(transfer: DataTransfer): DropSource {
  return {
    files: [...transfer.files],
    uriList: transfer.getData("text/uri-list"),
    text: transfer.getData("text/plain"),
  };
}

/** Whether the drag carries something to add. */
export function isAddable(types: readonly string[]): boolean {
  return types.some((type) => ["Files", "text/uri-list", "text/plain"].includes(type));
}

/** The message for files that can't be added; `undefined` when there are none. */
export function unreadableMessage(names: readonly string[]): string | undefined {
  if (names.length === 0) {
    return undefined;
  }
  const what = names.length === 1 ? names[0] : `${names.length} files`;
  return `Bitwire can't add ${what}. Drop links, or a text file of links.`;
}

/** Hands what is dropped on the window to `receive`; says whether a drag is over it. */
export function createDropTarget(receive: (text: string) => void): () => boolean {
  const [isOver, setOver] = createSignal(false);
  let depth = 0;
  const accepts = (event: DragEvent) => !isTextField(event.target) && isAddable(event.dataTransfer?.types ?? []);
  const enter = (event: DragEvent) => {
    if (accepts(event)) {
      depth += 1;
      setOver(true);
    }
  };
  const over = (event: DragEvent) => {
    if (accepts(event)) {
      event.preventDefault();
      if (event.dataTransfer) {
        event.dataTransfer.dropEffect = "copy";
      }
    }
  };
  const leave = (event: DragEvent) => {
    if (accepts(event)) {
      depth = Math.max(0, depth - 1);
      setOver(depth > 0);
    }
  };
  const drop = (event: DragEvent) => {
    depth = 0;
    setOver(false);
    if (event.dataTransfer === null || !accepts(event)) {
      return;
    }
    event.preventDefault();
    void readDrop(fromTransfer(event.dataTransfer)).then((dropped) => {
      const message = unreadableMessage(dropped.unreadable);
      if (message !== undefined) {
        toasts.show({ message });
      }
      if (dropped.text !== "") {
        receive(dropped.text);
      }
    });
  };
  const listeners = { dragenter: enter, dragover: over, dragleave: leave, drop } as const;
  Object.entries(listeners).forEach(([name, listener]) => document.addEventListener(name, listener as EventListener));
  onCleanup(() => Object.entries(listeners).forEach(([name, listener]) => document.removeEventListener(name, listener as EventListener)));
  return isOver;
}
