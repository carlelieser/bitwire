// Choices of fields whose `optionsFrom` names an option source (PLUGINS §7.2,
// FEATURES §5 "Plugins"). A field is asked when it is first shown, and again
// a moment after the settings it was asked with change; an answer to an
// older question is dropped. A failure waits for **Retry**.

import type { Scheduler } from "../engine/scheduler";
import { FIELD_BOUNDS } from "./decodeFields";
import type { PluginGateway } from "./gateway";
import { pluginReason } from "./pluginText";
import type { Choice } from "./schema";
import { shownText } from "./text";
import type { OptionRow, OptionSurface } from "./wire";

/** How long settings must hold still before a source is asked again. */
export const OPTIONS_DELAY_MS = 300;

export type OptionsState = { kind: "loading" } | { kind: "loaded"; choices: Choice[] } | { kind: "failed"; reason: string };

export interface OptionsDeps {
  gateway: Pick<PluginGateway, "options">;
  scheduler: Scheduler;
  pluginId: string;
  /** Where the fields are (PLUGINS §6 `options-request`). */
  surface: OptionSurface;
  /** The add-dialog row a row's own section is about; none elsewhere. */
  row?: OptionRow;
  /** A field's choices changed. */
  onChange: (fieldId: string, state: OptionsState) => void;
}

interface Asked {
  /** The settings the last question carried, as JSON. */
  key: string;
  ticket: number;
  cancel?: () => void;
}

/** The choices a source answered: at most the bound, each label shown as text. */
export function choicesFrom(raw: unknown): Choice[] {
  const list = Array.isArray(raw) ? raw.slice(0, FIELD_BOUNDS.choices) : [];
  return list.flatMap((entry: unknown) => {
    const value: unknown = typeof entry === "object" && entry !== null ? Reflect.get(entry, "value") : undefined;
    const label: unknown = typeof entry === "object" && entry !== null ? Reflect.get(entry, "label") : undefined;
    return typeof value === "string" && typeof label === "string" ? [{ value, label: shownText(label, "label") }] : [];
  });
}

export class OptionsLoader {
  private readonly asked = new Map<string, Asked>();
  private settings: Record<string, unknown> = {};
  private isStopped = false;
  private tickets = 0;

  constructor(private readonly deps: OptionsDeps) {}

  /** The source fields shown now, and the form's values they are asked with. */
  show(fieldIds: readonly string[], settings: Record<string, unknown>): void {
    this.settings = settings;
    const key = JSON.stringify(settings);
    for (const [id, asked] of this.asked) {
      if (!fieldIds.includes(id) && asked.cancel !== undefined) {
        asked.cancel();
        this.asked.delete(id);
      }
    }
    for (const id of fieldIds) {
      const asked = this.asked.get(id);
      if (asked === undefined) {
        this.ask(id);
      } else if (asked.key !== key) {
        this.later(id, asked);
      }
    }
  }

  /** Asks again now, after a failure. */
  retry(fieldId: string): void {
    this.asked.get(fieldId)?.cancel?.();
    this.ask(fieldId);
  }

  /** Drops every answer still to come; the form is gone. */
  stop(): void {
    this.isStopped = true;
    this.asked.forEach((asked) => asked.cancel?.());
  }

  private later(id: string, asked: Asked): void {
    asked.cancel?.();
    asked.key = JSON.stringify(this.settings);
    asked.ticket = ++this.tickets;
    asked.cancel = this.deps.scheduler.after(OPTIONS_DELAY_MS, () => this.ask(id));
  }

  private ask(id: string): void {
    const ticket = ++this.tickets;
    const settings = this.settings;
    this.asked.set(id, { key: JSON.stringify(settings), ticket });
    this.deps.onChange(id, { kind: "loading" });
    const isCurrent = () => !this.isStopped && this.asked.get(id)?.ticket === ticket;
    const where = { surface: this.deps.surface, ...(this.deps.row === undefined ? {} : { row: this.deps.row }) };
    this.deps.gateway.options({ id: this.deps.pluginId, fieldId: id, ...where, settings }).then(
      (answer) => isCurrent() && this.deps.onChange(id, { kind: "loaded", choices: choicesFrom(answer.choices) }),
      (error: unknown) => isCurrent() && this.deps.onChange(id, { kind: "failed", reason: pluginReason(error) }),
    );
  }
}
