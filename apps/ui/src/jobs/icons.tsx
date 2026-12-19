// One icon per meaning (DESIGN §2 "Iconography").

import {
  ArrowDownToLine,
  Check,
  CircleAlert,
  Clock,
  Disc,
  File,
  FileArchive,
  FileAudio,
  FileCode,
  FileImage,
  FileText,
  FileVideo,
  Hourglass,
  Pause,
} from "lucide-solid";
import type { JSX } from "solid-js";
import { Dynamic } from "solid-js/web";

import type { ViewState } from "./format";

type Icon = (props: { size?: number; "stroke-width"?: number; "aria-hidden"?: boolean }) => JSX.Element;

const STATE_ICONS: Record<ViewState, Icon> = {
  downloading: ArrowDownToLine,
  queued: Clock,
  waiting: Hourglass,
  paused: Pause,
  completed: Check,
  failed: CircleAlert,
};

const FILE_KINDS: [Icon, readonly string[]][] = [
  [FileArchive, ["zip", "7z", "rar", "tar", "gz", "xz", "bz2", "zst", "tgz"]],
  [FileVideo, ["mp4", "mkv", "mov", "avi", "webm", "m4v"]],
  [FileAudio, ["mp3", "flac", "wav", "ogg", "m4a", "aac", "opus"]],
  [FileImage, ["png", "jpg", "jpeg", "gif", "webp", "svg", "heic", "avif"]],
  [FileText, ["txt", "pdf", "md", "doc", "docx", "rtf", "epub"]],
  [FileCode, ["json", "xml", "html", "js", "ts", "py", "rs", "sh"]],
  [Disc, ["iso", "img", "dmg", "vhd", "vmdk"]],
];

function fileIcon(extension: string): Icon {
  const bare = extension.replace(/^\./, "").toLowerCase();
  return FILE_KINDS.find(([, extensions]) => extensions.includes(bare))?.[0] ?? File;
}

export function StateIcon(props: { state: ViewState }) {
  return <Dynamic component={STATE_ICONS[props.state]} size={16} stroke-width={1.75} aria-hidden={true} />;
}

export function FileIcon(props: { extension: string; size?: number }) {
  return <Dynamic component={fileIcon(props.extension)} size={props.size ?? 16} stroke-width={1.75} aria-hidden={true} />;
}
