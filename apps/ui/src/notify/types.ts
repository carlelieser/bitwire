// What the UI asks the shell to show as an OS notification (FEATURES §5
// "Feedback components", "Settings → Notifications").

/** What the shell does by itself when a notification or one of its buttons is activated. */
export type Effect =
  | { kind: "showJobs"; ids: string[] }
  | { kind: "openJob"; id: string }
  | { kind: "revealJob"; id: string }
  /** Tells the main window, with the notification's id and the button's id (`default` for the notification itself). */
  | { kind: "report" };

export interface NotificationAction {
  id: string;
  label: string;
  effect: Effect;
}

export interface NotificationContent {
  title: string;
  body: string;
  /** Buttons, in order; the system may show fewer. */
  actions: NotificationAction[];
  /** Activating the notification itself. */
  effect: Effect;
}

export interface OsNotification extends NotificationContent {
  id: string;
}

export interface NotificationActivation {
  id: string;
  /** The button's id, or `default`. */
  action: string;
}

/** What the system lets Bitwire do: `unknown` until the person was asked. */
export type NotificationPermission = "granted" | "denied" | "unknown";

/** The events that can notify, each with its own switch (FEATURES §5 "Settings"). */
export type NotificationKind = "finished" | "failed" | "added" | "clipboard";

export interface NotificationShell {
  /** Shows a notification; rejects with the reason when the system won't. */
  notify(notification: OsNotification): Promise<void>;
  onNotificationActivated(listener: (activation: NotificationActivation) => void): () => void;
  notificationPermission(): Promise<NotificationPermission>;
  /** Opens the system's notification settings; rejects with the reason when it can't. */
  openNotificationSettings(): Promise<void>;
}
