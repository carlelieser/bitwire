// What the fake engine allows of each setting that has choices or a range,
// as the engine checks it (ARCHITECTURE §12.4), and its refusal of a value
// outside that, with `data.allowed` as the engine sends it.

import type { AllowedValues } from "../engine/rpc.gen";
import { milliseconds } from "../settings/durations";
import { refused } from "./refusals";

const SECOND = 1_000;
const MINUTE = 60 * SECOND;
const HOUR = 60 * MINUTE;

const ALLOWED: Record<string, AllowedValues> = {
  "connections.per_job": { name: "wholeNumber", min: 1, max: 32 },
  "connections.per_host": { name: "wholeNumber", min: 1, max: 64 },
  "connections.global": { name: "wholeNumber", min: 1, max: 256 },
  "connections.min_segment": { name: "size", min: 256 * 1024, max: 16 * 1024 * 1024 },
  "connections.read_timeout": { name: "duration", min: 5 * SECOND, max: 10 * MINUTE },
  "connections.stall_after": { name: "duration", min: SECOND, max: 10 * MINUTE },
  "retry.max_attempts": { name: "wholeNumber", min: 0, max: 50 },
  "retry.base": { name: "duration", min: 100, max: HOUR },
  "retry.cap": { name: "duration", min: SECOND, max: 24 * HOUR },
  "retry.max_after": { name: "duration", min: SECOND, max: 24 * HOUR },
  "resume.on_remote_change": { name: "oneOf", values: ["restart", "fail", "trust"] },
  "storage.preallocate": { name: "oneOf", values: ["auto", "full", "none"] },
  "storage.conflict": { name: "oneOf", values: ["rename", "overwrite", "skip", "fail"] },
  "update.channel": { name: "oneOf", values: ["stable", "beta"] },
};

const BINARY: Record<string, number> = { B: 1, KiB: 1024, MiB: 1024 ** 2, GiB: 1024 ** 3 };

function bytes(text: string): number | undefined {
  const match = /^(\d+)(B|KiB|MiB|GiB)?$/.exec(text.trim());
  return match === null ? undefined : Number(match[1]) * (BINARY[match[2] ?? "B"] ?? 1);
}

/** The number a value stands for under `allowed`, or `undefined` when it is not of that kind. */
function amount(allowed: AllowedValues, value: unknown): number | undefined {
  if (allowed.name === "wholeNumber") {
    return Number.isInteger(value) ? (value as number) : undefined;
  }
  if (typeof value !== "string") {
    return undefined;
  }
  return allowed.name === "size" ? bytes(value) : milliseconds(value);
}

function isAllowed(allowed: AllowedValues, value: unknown): boolean {
  if (allowed.name === "oneOf") {
    return typeof value === "string" && allowed.values.includes(value);
  }
  const found = amount(allowed, value);
  return found !== undefined && found >= allowed.min && found <= allowed.max;
}

/** The largest unit that holds `count` whole, written as the engine writes it: "256KiB", "100ms". */
function compact(count: number, units: readonly (readonly [string, number])[]): string {
  const [unit, size] = units.find(([, size]) => count % size === 0) ?? ["", 1];
  return `${count / size}${unit}`;
}

const SIZE_UNITS = [["GiB", 1024 ** 3], ["MiB", 1024 ** 2], ["KiB", 1024], ["B", 1]] as const;
const TIME_UNITS = [["h", HOUR], ["m", MINUTE], ["s", SECOND], ["ms", 1]] as const;

/** The engine's reason, after the key. */
function reason(allowed: AllowedValues): string {
  switch (allowed.name) {
    case "oneOf":
      return `must be one of ${allowed.values.join(", ")}`;
    case "wholeNumber":
      return `must be a whole number from ${allowed.min} to ${allowed.max}`;
    case "size":
      return `must be a size from ${compact(allowed.min, SIZE_UNITS)} to ${compact(allowed.max, SIZE_UNITS)}`;
    case "duration":
      return `must be a duration from ${compact(allowed.min, TIME_UNITS)} to ${compact(allowed.max, TIME_UNITS)}`;
  }
}

/** Refuses a value of `key` outside what the setting allows, as the engine does. */
export function refuseIfNotAllowed(key: string, value: unknown): void {
  const allowed = ALLOWED[key];
  if (allowed !== undefined && !isAllowed(allowed, value)) {
    throw refused({ kind: "invalid_input", path: key, allowed }, `${key} ${reason(allowed)}`);
  }
}
