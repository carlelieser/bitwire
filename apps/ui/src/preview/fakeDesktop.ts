// The parts of the fake shell that stand for what the real shell does on its
// own: the clipboard monitor and the OS notifications. The words follow the
// shell's (`apps/desktop/src/notify/wording.rs`); which links count is
// simpler than the shell's, which the shell's own tests cover.

import type { EngineNotification } from "../engine/transport";
import type { JobStateEvent } from "../engine/rpc.gen";
import type { ClipboardAccess, CopiedLink, NotificationPermission } from "../notify/types";
import type { Shell } from "../shell";

export interface DesktopPlan {
  /** `unreadable` when asking the system fails. */
  clipboardAccess: ClipboardAccess | "unreadable";
  permission: NotificationPermission | "unreadable";
}

/** A notification in the fake notification center. */
export interface FakeNotification {
  id: string;
  title: string;
  body: string;
  actions: string[];
  /** What its activation does. */
  onActivated: (action: string) => void;
}

export type DesktopShell = Pick<
  Shell,
  "clipboardAccess" | "onClipboardOffer" | "onClipboardFailed" | "onNotificationRefused" | "notifyAdded" | "onNotices" | "notificationPermission" | "openNotificationSettings" | "onShowJobs"
>;

export interface DesktopDeps {
  plan: DesktopPlan;
  record: (call: string) => void;
  /** Brings the window forward and gives it text to add, as activating a clipboard notification does. */
  addInWindow: (text: string) => void;
}

export interface FakeDesktop {
  shell: DesktopShell;
  /** Copies as another app does: a toast while the window is attended, a notification otherwise. */
  copy: (text: string) => void;
  /** Whether the person counts as looking at the window. */
  setAttended: (isAttended: boolean) => void;
  /** The notification center, newest last. */
  shown: FakeNotification[];
  /** Activates a notification, or one of its buttons; `default` is the notification itself. */
  activate: (id: string, action: string) => void;
  /** The monitor can't read the clipboard. */
  failClipboard: (cause: string) => void;
  /** Hears what the engine tells the shell, as the shell's job notifications do. */
  hearEngine: (notification: EngineNotification) => void;
}

/** The last path segment, unescaped as the shell does; as it is when its escapes are broken. */
function filenameOf(url: URL): string {
  const segment = url.pathname.split("/").pop() ?? "";
  try {
    return decodeURIComponent(segment);
  } catch {
    return segment;
  }
}

function linksIn(text: string): CopiedLink[] {
  const urls = text.split(/\r?\n/).map((line) => URL.parse(line.trim()));
  return urls.flatMap((url) => (url === null ? [] : [{ url: url.href, filename: filenameOf(url), host: url.host }]));
}

function listeners<T>() {
  const set = new Set<(value: T) => void>();
  return { on: (listener: (value: T) => void) => (set.add(listener), () => void set.delete(listener)), send: (value: T) => set.forEach((listener) => listener(value)) };
}

function asked<T extends string>(value: T | "unreadable"): Promise<T> {
  return value === "unreadable" ? Promise.reject(new Error("The system did not answer.")) : Promise.resolve(value);
}

/** The fake notification center: what it shows, and the refusals it reports. */
function createCenter(deps: DesktopDeps) {
  const shown: FakeNotification[] = [];
  const refusals = listeners<string>();
  const post = (notification: Omit<FakeNotification, "id">) => {
    if (deps.plan.permission === "denied") {
      refusals.send("Notifications are turned off for Bitwire in System Settings.");
      return;
    }
    shown.push({ ...notification, id: `bitwire-${shown.length + 1}` });
    deps.record(`notify ${notification.title}`);
  };
  return { shown, refusals, post };
}

/** The notification the shell posts for a job that finished or failed, before what activating it does. */
function jobNotification(notification: EngineNotification): Omit<FakeNotification, "id" | "onActivated"> | undefined {
  const { view: job, previous, current } = (notification.params ?? {}) as Partial<JobStateEvent>;
  const isChange = notification.method === "job.state" && job !== undefined && current !== previous;
  if (!isChange) {
    return undefined;
  }
  if (current === "complete") {
    return { title: `${job.name} finished`, body: "", actions: ["Open", "Reveal"] };
  }
  return current === "failed" ? { title: `${job.name} failed`, body: "Failed", actions: ["Show"] } : undefined;
}

function copiedNotification(links: CopiedLink[]): Omit<FakeNotification, "id" | "onActivated"> {
  const title = links.length === 1 ? `Download ${links[0]?.filename}?` : `Download ${links.length} links?`;
  return { title, body: [...new Set(links.map((link) => link.host))].join(", "), actions: ["Download"] };
}

export function createFakeDesktop(deps: DesktopDeps): FakeDesktop {
  const center = createCenter(deps);
  const [offers, failures, showJobs, notices] = [listeners<CopiedLink[]>(), listeners<string>(), listeners<string[]>(), listeners<string[]>()];
  let isAttended = true;
  const show = (ids: string[]) => () => showJobs.send(ids);
  const added = (jobs: { id: string; name: string }[]) => ({ title: jobs.length === 1 ? `Added ${jobs[0]?.name}` : `Added ${jobs.length} downloads`, body: "", actions: ["Show"] });
  /** What was not added reaches the person whatever the switches say: as a notification, else as a toast when the window is shown. */
  const notifyNotAdded = (notice: string) => {
    if (deps.plan.permission === "denied") {
      notices.send([notice]);
      return;
    }
    center.post({ title: notice, body: "", actions: [], onActivated: show([]) });
  };
  const shell: DesktopShell = {
    clipboardAccess: () => asked(deps.plan.clipboardAccess),
    onClipboardOffer: offers.on,
    onClipboardFailed: failures.on,
    onNotificationRefused: center.refusals.on,
    notifyAdded: (jobs, notice) => {
      if (jobs.length > 0) {
        center.post({ ...added(jobs), onActivated: show(jobs.map((job) => job.id)) });
      }
      if (notice !== undefined) {
        notifyNotAdded(notice);
      }
    },
    onNotices: notices.on,
    notificationPermission: () => asked(deps.plan.permission),
    openNotificationSettings: async () => deps.record("openNotificationSettings"),
    onShowJobs: showJobs.on,
  };
  const notifyCopied = (links: CopiedLink[]) => center.post({ ...copiedNotification(links), onActivated: () => deps.addInWindow(links.map((link) => link.url).join("\n")) });
  return {
    shell,
    shown: center.shown,
    copy: (text) => {
      const links = linksIn(text);
      if (links.length > 0) {
        (isAttended ? offers.send : notifyCopied)(links);
      }
    },
    setAttended: (next) => void (isAttended = next),
    activate: (id, action) => center.shown.find((notification) => notification.id === id)?.onActivated(action),
    failClipboard: failures.send,
    hearEngine: (notification) => {
      const content = isAttended ? undefined : jobNotification(notification);
      const { view: job } = (notification.params ?? {}) as Partial<JobStateEvent>;
      if (content !== undefined && job !== undefined) {
        center.post({ ...content, onActivated: show([job.id]) });
      }
    },
  };
}
